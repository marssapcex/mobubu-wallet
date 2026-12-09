#!/usr/bin/env node
// Run the layer-H verifier inside wasm32 and diff every output byte against the native build.
//
// Why this file exists: `docs/ZIP2005-TESTS.md` listed "anything wasm" as untested — the crate
// was *compiled* to `wasm32-unknown-unknown` and the artifact was never executed. Compiling is
// not testing. The specific risk is real and not hypothetical: `usize` is 32 bits there, and
// the check compares a `u64` leaf index against `1 << DEPTH`, which is exactly the sort of
// expression that works on x86_64 and truncates somewhere else.
//
// It also pulls double duty as a second implementation of the wire format. The witness bytes
// fed to wasm are built *here*, in JavaScript, from the JSON that `zip2005 fixture` wrote — not
// lifted out of the Rust encoder. If the layout in `src/encoding.rs` were described wrongly,
// the wasm module would decode different bytes and every digest below would disagree.
//
// Usage:
//   node circuit/tools/wasm_parity.mjs \
//     --wasm circuit/target/wasm32-unknown-unknown/release/hcmtrail_circuit.wasm \
//     --bin  circuit/target/release/zip2005 \
//     --vectors circuit/tests/zip2005_vectors.json \
//     [--rounds 2000] [--json]
//
// Exit code 0 means every comparison matched; 1 means at least one did not; 2 means the harness
// itself could not run (missing file, wasm import, ABI mismatch) — a harness that reports a
// broken setup as a passing test is worse than no harness.

import { readFileSync, mkdtempSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const DIGEST = 64;
const DEPTH = 32;
const PI_LEN = 128;
const W_HEADER = 274;
const PATH_ELEM = DIGEST + 1;
const W_LEN = W_HEADER + DEPTH * PATH_ELEM;
const OUT_LEN = 256;
const ABI_VERSION = 1;

function parseArgs(argv) {
  const out = { rounds: 2000, json: false };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === '--json') out.json = true;
    else if (a.startsWith('--')) out[a.slice(2)] = argv[++i];
    else throw new Error(`unexpected argument ${a}`);
  }
  for (const k of ['wasm', 'bin', 'vectors']) {
    if (!out[k]) throw new Error(`missing --${k}`);
  }
  out.rounds = Number(out.rounds);
  if (!Number.isInteger(out.rounds) || out.rounds < 1) throw new Error('--rounds must be a positive integer');
  return out;
}

class HarnessError extends Error {}

const hex = (s, len) => {
  if (typeof s !== 'string' || s.length !== len * 2 || !/^[0-9a-f]+$/.test(s)) {
    throw new HarnessError(`bad hex field: expected ${len} bytes of lowercase hex, got ${JSON.stringify(s)}`);
  }
  return Uint8Array.from(Buffer.from(s, 'hex'));
};

// The wire format from src/encoding.rs, written out again on purpose.
function encodePublicInputs(pi) {
  const b = new Uint8Array(PI_LEN);
  b.set(hex(pi.anchor, DIGEST), 0);
  b.set(hex(pi.rk, 32), DIGEST);
  b.set(hex(pi.nf, 32), DIGEST + 32);
  return b;
}

function encodeWitness(w) {
  if (!Array.isArray(w.path) || w.path.length !== DEPTH) {
    throw new HarnessError(`path must have ${DEPTH} elements, got ${w.path && w.path.length}`);
  }
  const b = new Uint8Array(W_LEN);
  b[0] = 1; // WIRE_VERSION
  b.set(hex(w.rseed, 32), 1);
  b.set(hex(w.g_d, 32), 33);
  b.set(hex(w.pk_d, 32), 65);
  new DataView(b.buffer).setBigUint64(97, BigInt(w.v), true);
  b.set(hex(w.rho, 32), 105);
  b.set(hex(w.psi, 32), 137);
  b.set(hex(w.rcm, DIGEST), 169);
  b.set(hex(w.cm, 32), 233);
  new DataView(b.buffer).setBigUint64(265, BigInt(w.index), true);
  b[273] = DEPTH;
  let off = W_HEADER;
  for (const el of w.path) {
    b.set(hex(el.sibling, DIGEST), off);
    b[off + DIGEST] = el.right ? 1 : 0;
    off += PATH_ELEM;
  }
  return b;
}

const toHex = (u8) => Buffer.from(u8).toString('hex');

async function loadModule(path) {
  const bytes = readFileSync(path);
  const mod = await WebAssembly.compile(bytes);
  const imports = WebAssembly.Module.imports(mod);
  if (imports.length !== 0) {
    throw new HarnessError(
      `wasm module has imports (${imports.map((i) => `${i.module}.${i.name}`).join(', ')}); ` +
        'it is not freestanding and the parity claim would depend on host stubs',
    );
  }
  const inst = await WebAssembly.instantiate(mod, {});
  const { exports } = inst;
  for (const name of ['memory', 'zip2005_alloc', 'zip2005_free', 'zip2005_check', 'zip2005_vectors', 'zip2005_abi_version']) {
    if (!(name in exports)) throw new HarnessError(`wasm module does not export ${name}`);
  }
  const version = exports.zip2005_abi_version();
  if (version !== ABI_VERSION) {
    throw new HarnessError(`wasm ABI version ${version}, harness expects ${ABI_VERSION}`);
  }
  console.error(`wasm: ${bytes.length} bytes, imports 0, abi v${version}, exports ${Object.keys(exports).length}`);
  return exports;
}

/** Copy `bytes` into wasm memory, run `fn`, copy `outLen` bytes back out, free. */
function inWasm(exports, chunks, outLen, fn) {
  const ptrs = chunks.map((c) => {
    const p = exports.zip2005_alloc(c.length);
    if (p === 0) throw new HarnessError(`zip2005_alloc(${c.length}) returned null`);
    new Uint8Array(exports.memory.buffer, p, c.length).set(c);
    return p;
  });
  const outPtr = exports.zip2005_alloc(outLen);
  if (outPtr === 0) throw new HarnessError('zip2005_alloc(out) returned null');
  // Allocating may have grown memory, so take a fresh view for the result.
  new Uint8Array(exports.memory.buffer, outPtr, outLen).fill(0);
  const code = fn(...ptrs, outPtr);
  const result = new Uint8Array(exports.memory.buffer, outPtr, outLen).slice();
  for (let i = 0; i < ptrs.length; i += 1) exports.zip2005_free(ptrs[i], chunks[i].length);
  exports.zip2005_free(outPtr, outLen);
  return { code, result };
}

const results = [];
function expect(label, actual, expected) {
  const ok = actual === expected;
  results.push({ label, ok, actual, expected });
  return ok;
}

function nativeJson(bin, args) {
  const stdout = execFileSync(bin, args, { encoding: 'utf8', maxBuffer: 1 << 24 });
  return JSON.parse(stdout);
}

function timeIt(rounds, fn) {
  // One warm-up call keeps the first-call overhead out of the average; `performance.now` is
  // millisecond-resolution, so the whole loop is timed and divided.
  fn();
  const t0 = process.hrtime.bigint();
  for (let i = 0; i < rounds; i += 1) fn();
  const nanos = Number(process.hrtime.bigint() - t0);
  return { totalNs: nanos, meanUs: nanos / rounds / 1000 };
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const exports = await loadModule(args.wasm);

  // ---- 1. fixture: same JSON on both sides, bytes encoded here ------------------------------
  const dir = mkdtempSync(join(tmpdir(), 'zip2005-wasm-'));
  nativeJson(args.bin, ['fixture', dir]);
  const claim = JSON.parse(readFileSync(join(dir, 'claim.json'), 'utf8'));
  const witness = JSON.parse(readFileSync(join(dir, 'witness.json'), 'utf8'));

  const piBytes = encodePublicInputs(claim);
  const wBytes = encodeWitness(witness);
  expect('witness length', wBytes.length, W_LEN);

  const nativeCheck = nativeJson(args.bin, ['check', join(dir, 'claim.json'), join(dir, 'witness.json')]);
  expect('native fixture verifies', nativeCheck.verified, true);

  const run = inWasm(exports, [piBytes, wBytes], OUT_LEN, (pi, w, out) =>
    exports.zip2005_check(pi, w, out),
  );
  expect('wasm return code', run.code, 0);
  const [stmt, commit, leaf, rcm] = [
    toHex(run.result.subarray(0, 64)),
    toHex(run.result.subarray(64, 128)),
    toHex(run.result.subarray(128, 192)),
    toHex(run.result.subarray(192, 256)),
  ];
  expect('statement_digest matches native', stmt, nativeCheck.statement_digest);
  expect('witness_commitment matches native', commit, nativeCheck.witness_commitment);
  expect('leaf_data matches native', leaf, nativeCheck.leaf_data);
  expect('rcm matches native', rcm, nativeCheck.rcm);

  // The JS encoder is a second implementation, so it is also a second opinion on the
  // public-input bytes: `statement` prints the canonical encoding and it must be mine.
  const nativeStatement = nativeJson(args.bin, ['statement', join(dir, 'claim.json')]);
  expect('public_inputs_hex matches native', toHex(piBytes), nativeStatement.public_inputs_hex);

  // ---- 2. negatives: a rejected claim must be rejected in wasm too -------------------------
  const flip = (bytes, at, bit) => {
    const copy = bytes.slice();
    copy[at] ^= 1 << bit;
    return copy;
  };
  const negatives = [
    ['flipped rho bit', flip(wBytes, 105, 0)],
    ['flipped anchor bit', flip(wBytes, 0, 0)], // 0 offset handled below
    ['flipped rcm bit', flip(wBytes, 169, 7)],
    ['flipped index bit', flip(wBytes, 265, 0)],
    ['flipped direction bit', flip(wBytes, W_HEADER + DIGEST, 0)],
  ];
  for (const [label, mutated] of negatives) {
    let code;
    if (label === 'flipped anchor bit') {
      const badPi = flip(piBytes, 0, 3);
      code = inWasm(exports, [badPi, wBytes], OUT_LEN, (pi, w, out) => exports.zip2005_check(pi, w, out)).code;
    } else {
      code = inWasm(exports, [piBytes, mutated], OUT_LEN, (pi, w, out) =>
        exports.zip2005_check(pi, w, out),
      ).code;
    }
    expect(`${label} rejected`, code, 1);
  }
  // A malformed encoding must be distinguishable from a false claim (-1 vs 1).
  const badVersion = wBytes.slice();
  badVersion[0] = 2;
  const badCode = inWasm(exports, [piBytes, badVersion], OUT_LEN, (pi, w, out) =>
    exports.zip2005_check(pi, w, out),
  ).code;
  expect('bad wire version is -1, not a rejection', badCode, -1);

  // ---- 3. the Python generator's vectors, verified inside wasm ------------------------------
  const vectorsText = readFileSync(args.vectors);
  const nativeVectors = nativeJson(args.bin, ['vectors', args.vectors]);
  const wasmVectors = inWasm(exports, [new Uint8Array(vectorsText)], DIGEST, (json, out) =>
    exports.zip2005_vectors(json, vectorsText.length, out),
  );
  expect('vectors: same number of comparisons', wasmVectors.code, nativeVectors.checks);
  expect('vectors: same root', toHex(wasmVectors.result), nativeVectors.root);

  // ---- 4. timing ----------------------------------------------------------------------------
  // Two numbers, because they answer different questions. `buffered` is what a caller who
  // copies bytes in and out every time actually pays; `steady` excludes the allocator and the
  // copy, so it isolates the verifier itself. Quoting only the second would flatter the result.
  const wasmTiming = timeIt(args.rounds, () =>
    inWasm(exports, [piBytes, wBytes], OUT_LEN, (pi, w, out) => exports.zip2005_check(pi, w, out)),
  );
  const piPtr = exports.zip2005_alloc(PI_LEN);
  const wPtr = exports.zip2005_alloc(W_LEN);
  const outPtr = exports.zip2005_alloc(OUT_LEN);
  new Uint8Array(exports.memory.buffer, piPtr, PI_LEN).set(piBytes);
  new Uint8Array(exports.memory.buffer, wPtr, W_LEN).set(wBytes);
  const steadyCode = exports.zip2005_check(piPtr, wPtr, outPtr);
  expect('preallocated call verifies', steadyCode, 0);
  const steadyTiming = timeIt(args.rounds, () => exports.zip2005_check(piPtr, wPtr, outPtr));

  const failures = results.filter((r) => !r.ok);
  const summary = {
    wasm_bytes: readFileSync(args.wasm).length,
    comparisons: results.length,
    failures: failures.length,
    rounds: args.rounds,
    wasm_check_mean_us_buffered: Number(wasmTiming.meanUs.toFixed(3)),
    wasm_check_mean_us_steady: Number(steadyTiming.meanUs.toFixed(3)),
    statement_digest: stmt,
    witness_commitment: commit,
    tree_root: nativeVectors.root,
  };

  if (args.json) {
    console.log(JSON.stringify(summary, null, 2));
  } else {
    for (const r of results) {
      console.log(`${r.ok ? 'ok  ' : 'FAIL'} ${r.label}`);
      if (!r.ok) console.log(`       actual   ${r.actual}\n       expected ${r.expected}`);
    }
    console.log('');
    console.log(
      `${summary.comparisons - summary.failures}/${summary.comparisons} comparisons matched · ` +
        `wasm ${summary.wasm_bytes} B · check ${summary.wasm_check_mean_us_buffered} µs/call buffered, ` +
        `${summary.wasm_check_mean_us_steady} µs/call steady-state · ${summary.rounds} rounds`,
    );
  }
  return failures.length === 0 ? 0 : 1;
}

main()
  .then((code) => process.exit(code))
  .catch((error) => {
    console.error(`wasm_parity: ${error instanceof HarnessError ? error.message : error.stack}`);
    process.exit(2);
  });
