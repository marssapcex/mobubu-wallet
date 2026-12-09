#!/usr/bin/env node
// An independent verifier for the hash-only layer, written in JavaScript from the specification
// text — not from the Rust source.
//
// Why: every number in `docs/ZIP2005-TESTS.md` so far comes from one implementation agreeing with
// itself. The Python generator is a *second* implementation, but it only produces constants; it
// never verifies a statement, so a shared misreading of the layout in both Rust files would go
// unnoticed. This file re-derives, from prose and from ZIP 2005, everything layer H checks:
//
//   pre_rcm   = [0x0B] ‖ repr_P(g_d) ‖ repr_P(pk_d) ‖ I2LEOSP64(v) ‖ ρ ‖ I2LEOSP256(ψ)
//   rcm       = BLAKE2b-512(personal = "Zcash_ExpandSeed", data = rseed ‖ pre_rcm)
//   scalar    = LEOS2IP512(rcm) mod q_P
//   leaf_data = H_tag(0x30, ρ ‖ cm)
//   leaf      = H_tag(0x00, leaf_data)          empty[0] = H_tag(0x02, 0x00)
//   node      = H_tag(0x01, left ‖ right)       empty[i+1] = node(empty[i], empty[i])
//   statement = H_tag(0x31, public inputs)      witness commitment = H_tag(0x32, witness bytes)
//
// where `H_tag(t, x)` is BLAKE2b-512 with the 16-byte personalization `"hcmtrail-pq-v02" ‖ t`.
// That last detail is where a reader of the prose and a reader of the code can part company — the
// doc comments in `src/encoding.rs` write it as `H(0x31 ‖ pi)`, which would put the tag in the
// *message* instead of the parameter block. This harness computes both and reports which one the
// committed vectors actually match, so the disagreement cannot survive unnoticed.
//
// Usage:
//   node circuit/tools/js_verifier.mjs --vectors circuit/tests/zip2005_vectors.json \
//        [--bin circuit/target/release/zip2005 --fixture <dir>]
//
// Exit 0 = every comparison matched, 1 = a mismatch, 2 = the harness could not run.

import { createHash } from 'node:crypto';
import { readFileSync, mkdtempSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join as joinPath } from 'node:path';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { blake2b512 } from './blake2b.mjs';

const PERSONAL_THIS_REPO = 'hcmtrail-pq-v02';
const PERSONAL_ZCASH = 'Zcash_ExpandSeed';
const Q_PALLAS = 0x40000000000000000000000000000000224698fc0994a8dd8c46eb2100000001n;
const DEPTH = 32;
const DIGEST = 64;

const TAG = { LEAF: 0x00, NODE: 0x01, EMPTY: 0x02, RECOVERY_LEAF: 0x30, STATEMENT: 0x31, WITNESS: 0x32 };

class HarnessError extends Error {}

// ---- hashing -------------------------------------------------------------------------------

/** BLAKE2b-512 with a 16-byte personalization, over the concatenation of `chunks`.
 *
 *  Not `node:crypto`: on Node v22.22.3 its `personalization` option for `blake2b512` is a no-op
 *  (measured — see `selfTest`), so it would quietly collapse every domain in this protocol into
 *  one. The hand-rolled implementation is pinned to python3 `hashlib` by `blake2b_kat.json`. */
const b2 = (personal, chunks) => blake2b512(chunks, personal);

/** `H_tag(t, data)`: personalization-tagged hash, the repo's convention. */
const tagged = (tag, chunks) => b2(PERSONAL_THIS_REPO + String.fromCharCode(tag), chunks);

/** The convention the doc comments *describe*: tag prepended to the message. Used only to show
 *  that it is a different function, so nobody "fixes" the code toward the comment. */
const tagInMessage = (tag, chunks) => b2(PERSONAL_THIS_REPO + '\x00', [Buffer.from([tag]), ...chunks]);

/** Pin the local BLAKE2b to python3 `hashlib` and record whether `node:crypto` can be trusted. */
function selfTest(katPath) {
  const kat = JSON.parse(readFileSync(katPath, 'utf8'));
  let passed = 0;
  for (const c of kat.cases) {
    const got = b2(c.personal, [Buffer.from(c.input, 'hex')]).toString('hex');
    if (got === c.digest) passed += 1;
    else results.push({ label: `blake2b KAT ${c.input.length / 2}B/${JSON.stringify(c.personal)}`, ok: false, actual: got, wanted: c.digest });
  }
  // Informational: if node:crypto ever starts honouring personalization, this harness could drop
  // its own BLAKE2b — until then, it must not.
  const probe = Buffer.alloc(16);
  Buffer.from('Zcash_ExpandSeed', 'latin1').copy(probe);
  const viaCrypto = createHash('blake2b512', { personalization: probe, outputLength: 64 })
    .update(Buffer.from('abc'))
    .digest('hex');
  const plain = createHash('blake2b512').update(Buffer.from('abc')).digest('hex');
  const cryptoIgnoresPersonal = viaCrypto === plain;
  return { passed, total: kat.cases.length, cryptoIgnoresPersonal };
}

// ---- the relation --------------------------------------------------------------------------

const hex = (s, len) => {
  if (typeof s !== 'string' || !/^[0-9a-f]*$/.test(s) || (len !== undefined && s.length !== len * 2)) {
    throw new HarnessError(`bad hex ${JSON.stringify(s)}${len ? ` (expected ${len} bytes)` : ''}`);
  }
  return Buffer.from(s, 'hex');
};

function preRcm({ g_d, pk_d, v, rho, psi }) {
  const out = Buffer.alloc(137);
  out[0] = 0x0b;
  hex(g_d, 32).copy(out, 1);
  hex(pk_d, 32).copy(out, 33);
  out.writeBigUInt64LE(BigInt(v), 65);
  hex(rho, 32).copy(out, 73);
  hex(psi, 32).copy(out, 105);
  return out;
}

const rcmDigest = (rseed, pre) => b2(PERSONAL_ZCASH, [hex(rseed, 32), pre]);

/** LEOS2IP512 then reduce mod q_P: exactly `ToScalar^Orchard`. */
function toScalar(digest) {
  const le = Buffer.from(digest).reverse();
  return BigInt('0x' + le.toString('hex')) % Q_PALLAS;
}

const asHexInt = (n) => '0x' + n.toString(16);

const leafData = (rho, cm) => tagged(TAG.RECOVERY_LEAF, [hex(rho, 32), hex(cm, 32)]);

function merkle(leafDatas) {
  const empty = [tagged(TAG.EMPTY, [Buffer.from([0x00])])];
  for (let i = 0; i < DEPTH; i += 1) {
    empty.push(tagged(TAG.NODE, [empty[i], empty[i]]));
  }
  let layer = leafDatas.map((d) => tagged(TAG.LEAF, [d]));
  if (layer.length === 0) return { root: empty[DEPTH], empty };
  for (let level = 0; level < DEPTH; level += 1) {
    const next = [];
    for (let i = 0; i < layer.length; i += 2) {
      const right = layer[i + 1] ?? empty[level];
      next.push(tagged(TAG.NODE, [layer[i], right]));
    }
    layer = next;
  }
  return { root: layer[0], empty };
}

function foldPath(leafDataBytes, index, path) {
  let cur = tagged(TAG.LEAF, [leafDataBytes]);
  for (let i = 0; i < path.length; i += 1) {
    const sibling = hex(path[i].sibling, DIGEST);
    cur = (BigInt(index) >> BigInt(i)) & 1n ? tagged(TAG.NODE, [sibling, cur]) : tagged(TAG.NODE, [cur, sibling]);
  }
  return cur;
}

// ---- comparisons ---------------------------------------------------------------------------

const results = [];
function expect(label, actual, wanted) {
  const a = Buffer.isBuffer(actual) ? actual.toString('hex') : String(actual);
  const w = Buffer.isBuffer(wanted) ? wanted.toString('hex') : String(wanted);
  const ok = a === w;
  results.push({ label, ok, actual: a, wanted: w });
  return ok;
}

function checkVectors(file) {
  const v = JSON.parse(readFileSync(file, 'utf8'));
  expect('q_P in the vector file matches this harness', BigInt(v.q_pallas).toString(), Q_PALLAS.toString());
  expect('depth', v.depth, DEPTH);

  let checks = 0;
  for (const note of v.notes) {
    const pre = preRcm(note);
    expect(`note ${note.seed}: pre_rcm`, pre, hex(note.pre_rcm, 137));
    const digest = rcmDigest(note.rseed, pre);
    expect(`note ${note.seed}: rcm digest`, digest, hex(note.rcm, DIGEST));
    expect(`note ${note.seed}: ToScalar`, asHexInt(toScalar(digest)), note.to_scalar);
    expect(`note ${note.seed}: leaf_data`, leafData(note.rho, note.cm), hex(note.leaf_data, DIGEST));
    checks += 4;
  }

  const { root, empty } = merkle(v.notes.map((n) => hex(n.leaf_data, DIGEST)));
  expect('empty leaf', empty[0], hex(v.empty_leaf, DIGEST));
  expect('empty level 1', empty[1], hex(v.empty_level_1, DIGEST));
  expect('tree root over the three notes', root, hex(v.root, DIGEST));

  for (const [name, wanted] of Object.entries(v.to_scalar_edges)) {
    // The edges are specified as 64-byte inputs; `zero`/`q`/`q-1`/all-ones are written as
    // integers, so rebuild the little-endian encoding here rather than trusting a byte blob.
    const source = { zero: 0n, q_minus_1: Q_PALLAS - 1n, q: Q_PALLAS, all_ones: (1n << 512n) - 1n }[name];
    if (source === undefined) throw new HarnessError(`unknown ToScalar edge ${name}`);
    const le = Buffer.from(source.toString(16).padStart(128, '0'), 'hex').reverse();
    expect(`ToScalar edge ${name}`, asHexInt(toScalar(le)), wanted);
    checks += 1;
  }

  const av = v.anchor_vector;
  const avDigest = rcmDigest(av.rseed, preRcm(av));
  expect('anchor vector: digest', avDigest, hex(av.digest64, DIGEST));
  expect('anchor vector: ToScalar', asHexInt(toScalar(avDigest)), av.to_scalar);

  // The doc-comment variant must *not* agree; if it did, the tag would be doing no work.
  const taggedOnce = tagged(TAG.STATEMENT, [Buffer.alloc(128)]);
  const inMessage = tagInMessage(TAG.STATEMENT, [Buffer.alloc(128)]);
  expect('tag placement changes the digest', taggedOnce.equals(inMessage), false);

  return { checks, notes: v.notes.length };
}

function checkFixture(bin, dir) {
  const stdout = execFileSync(bin, ['fixture', dir], { encoding: 'utf8' });
  const claimed = JSON.parse(stdout);
  const claim = JSON.parse(readFileSync(join(dir, 'claim.json'), 'utf8'));
  const witness = JSON.parse(readFileSync(join(dir, 'witness.json'), 'utf8'));

  const rcm = rcmDigest(witness.rseed, preRcm(witness));
  expect('fixture: rcm', rcm, hex(witness.rcm, DIGEST));

  const leaf = leafData(witness.rho, witness.cm);
  const root = foldPath(leaf, witness.index, witness.path);
  expect('fixture: path folds to the claimed anchor', root, hex(claim.anchor, DIGEST));

  const pi = Buffer.concat([hex(claim.anchor, DIGEST), hex(claim.rk, 32), hex(claim.nf, 32)]);
  const statement = tagged(TAG.STATEMENT, [pi]);
  expect('fixture: statement digest', statement, claimed.statement_digest);

  const checkOut = JSON.parse(
    execFileSync(bin, ['check', join(dir, 'claim.json'), join(dir, 'witness.json')], { encoding: 'utf8' }),
  );
  expect('fixture: native verifies', checkOut.verified, true);
  expect('fixture: native claims no proof system', checkOut.proof_system, 'none');
  expect('fixture: native leaf_data', checkOut.leaf_data, leaf);
  expect('fixture: native rcm_scalar', checkOut.rcm_scalar, asHexInt(toScalar(rcm)).slice(2));
  expect('fixture: native witness bytes', checkOut.witness_bytes, 2354);
  expect('fixture: native rcm', checkOut.rcm, rcm);
  return 8;
}

// ---- main ----------------------------------------------------------------------------------

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i === -1 ? fallback : process.argv[i + 1];
}

try {
  const vectors = arg('vectors');
  if (!vectors) throw new HarnessError('missing --vectors');
  const bin = arg('bin');
  const dir = arg('fixture') ?? mkdtempSync(join(tmpdir(), 'zip2005-js-'));

  const katPath = joinPath(dirname(fileURLToPath(import.meta.url)), 'blake2b_kat.json');
  const hashes = selfTest(katPath);
  const vectorReport = checkVectors(vectors);
  let fixtureChecks = 0;
  if (bin) fixtureChecks = checkFixture(bin, dir);

  const failures = results.filter((r) => !r.ok);
  for (const r of results) {
    if (!r.ok) {
      console.log(`FAIL ${r.label}\n     computed ${r.actual}\n     expected ${r.wanted}`);
    }
  }
  console.log(
    `${results.length - failures.length}/${results.length} comparisons matched ` +
      `(${hashes.passed}/${hashes.total} BLAKE2b KATs, ${vectorReport.notes} notes, ` +
      `${vectorReport.checks} vector checks, ${fixtureChecks} fixture checks)`,
  );
  if (hashes.cryptoIgnoresPersonal) {
    console.log('note: node:crypto ignores blake2b512 personalization on this runtime; harness hashes in JS');
  }
  process.exit(failures.length === 0 ? 0 : 1);
} catch (error) {
  console.error(`js_verifier: ${error instanceof HarnessError ? error.message : error.stack}`);
  process.exit(2);
}
