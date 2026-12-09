# ZIP 2005 recovery layer: what the tests actually test, and what they do not

Rust for the implementation, and two other languages for the cross-checks. Everything below is
`circuit/`, builds with `cargo`, runs offline, and has no dependencies — the crate's
`[dependencies]` section is empty on purpose. The cross-checks are Python
(`tools/gen_zip2005_vectors.py`) and JavaScript (`tools/js_verifier.mjs`,
`tools/wasm_parity.mjs`); neither is needed to build the crate.

```bash
source ~/.local/pqtools/env.sh
cd circuit
cargo test --offline                        # 120 tests
cargo build --offline --release --target wasm32-unknown-unknown   # prerequisite for one test
cargo run --offline --release --bin recover_kat
python3 tools/gen_zip2005_vectors.py --check tests/zip2005_vectors.json
node tools/wasm_parity.mjs --wasm target/wasm32-unknown-unknown/release/hcmtrail_circuit.wasm \
     --bin target/release/zip2005 --vectors tests/zip2005_vectors.json --rounds 2000
```

The first command is the whole claim. If it does not print `120 passed; 0 failed; 0 warnings`,
nothing else in this document is worth reading. The `wasm_parity` test *skips* rather than fails
when the wasm artifact is missing — it prints `wasm_parity: SKIPPED — <reason>` so the gap is
visible in the test log either way.

## Inventory

| File | Tests | What it would catch |
|---|---:|---|
| `src/blake2b512.rs`, `field.rs`, `fp8.rs`, `merkle.rs`, `transcript.rs`, `fri.rs`, `batch.rs` | 73 | the STARK stack from earlier milestones: KATs for BLAKE2b and the Fp tower, Merkle path/root agreement, FRI soundness parameters |
| `src/zip2005.rs` | 7 | wrong personalization, wrong `pre_rcm` layout, wrong modulus limbs, wrong `ToScalar` reduction at the edges (`0`, `q−1`, `q`, `2^512−1`), a leaf that forgets `ρ` or `cm` |
| `src/recover.rs` | 7 | tampered field → the *specific* error, not a generic one; `rk`/`nf` carried but unconstrained; every layer-P step reporting `PallasRequired`; **the 4 096-flip mutation sweep** |
| `src/encoding.rs` | 9 | non-canonical encodings (trailing byte, short witness, `0x02` direction byte, high bits of `index`), golden statement/witness digests, domain separation, total + canonical decoding on random input |
| `src/minijson.rs` | 5 | malformed JSON, unescaped control characters, `\uXXXX` surrogate pairs, `2^53+1` surviving as an integer, runaway nesting |
| `src/vectors.rs` | 1 | the Python and Rust implementations agreeing on `hex(int)` formatting, which is what every string comparison in the vector checker depends on |
| `tests/zip2005_vectors.rs` | 5 | drift between the committed JSON and this build; a single changed nibble reported with its field name; truncation handled without a panic |
| `tests/cli.rs` | 6 | the binary: exit `0`/`1`/`2` meaning verified / rejected / malformed, deterministic output, `witness_bytes = 2354`, the `proof_system: "none"` label staying honest |
| `src/wasm_api.rs` | 5 | the `extern "C"` ABI itself: version pin, zero-length allocation refused, the 256-byte output layout matching `encoding`, `-1` (bad bytes) vs `1` (false claim) staying distinct, non-UTF-8 vectors rejected |
| `tests/wasm_parity.rs` | 1 | native and wasm32 builds disagreeing on any byte of any digest — the `usize` width assumption the whole wasm exercise exists to catch |
| `tests/js_verifier.rs` | 1 | the whole hash-only layer, re-derived in JavaScript from the prose, disagreeing with this crate, including a Merkle path folded by a third implementation. Skips loudly when `node` is absent |

**120 total: 107 unit + 6 CLI + 5 vector-file + 1 wasm parity + 1 JS cross-implementation.
0 failed, 0 warnings.** 27 of
them came from the wire-format round — 9 `encoding`, 5 `minijson`, 1 `vectors`, 1 mutation
sweep in `recover`, 5 vector-file, 6 CLI — and the 6 newest come from executing the wasm build
(5 `wasm_api`, 1 `wasm_parity`), and the newest one from the JavaScript verifier. The count went
86 → 113 → 119 → 120 across four rounds; what changed
more than the count is that three separate artefacts now cross-check each other — the Python
generator, the native binary, and the wasm module — instead of the Rust code checking itself.

## The test that paid for itself immediately

`recover::tests::a_single_flipped_bit_never_verifies` encodes a valid witness, flips one bit
at 4 096 pseudo-random offsets, and requires every result to be rejected — recording *which*
error came back, so "rejected" cannot hide a panic or a field outside the statement.

Its first run found **5 mutations that still verified**. Not a hashing mistake: the leaf index
is stored as a `u64`, but only bits 0..31 are ever read (the tree is depth 32). The top half
of the word was dead weight in the encoding, so one statement had 2^32 valid encodings — a
malleability hole in the wire format, and exactly the kind of thing that turns into a
duplicate-claim bug once a proof commits to a statement id.

Fixed in two places, because native and wire must agree:

- `recover::check` now returns `RecoverError::IndexOutOfRange` for `index >= 2^32`;
- `encoding::decode_witness` rejects the same input with `WireError::IndexOutOfRange`, so the
  decoder has one encoding per witness and not 2^32.

After the fix, same seed, same 4 096 flips:

```
mutation sweep: 4096 flips, 0 accepted
  (rcm 390, direction 9, anchor 3642, out-of-range 0, decode-rejected 55)
```

The bucket counts matter as much as the zero: 390 flips landed in the field that feeds `rcm`,
9 in the path direction bits, 3 642 in the sibling digests, 55 were rejected before `check` was
ever reached. A sweep that only ever hit one field would report the same zero while testing
almost nothing.

## Cross-language, not self-referential

`tools/gen_zip2005_vectors.py` is a separate implementation: `hashlib.blake2b` instead of the
hand-rolled compression function, Python big integers instead of four-limb arithmetic, and a
tree written from the frontier rather than from levels. `tests/zip2005_vectors.json` is its
output, committed; `--check` regenerates and byte-compares it, `src/vectors.rs` recomputes
every field and the tree root in Rust, and `tests/zip2005_vectors.rs` runs that against the
embedded copy (and fails if the file on disk and the embedded copy diverge).

28 comparisons per run. If both sides agreed only because one calls the other, the root would
still match — it would just mean nothing.

## A third implementation, in JavaScript, and the two defects it found

`tools/gen_zip2005_vectors.py` is a second implementation, but it only *produces constants*: it
never verifies a statement, so a misreading shared by the generator and the Rust code would
survive. `tools/js_verifier.mjs` closes that: it is a third implementation, written from the
prose in these files and from ZIP 2005, that re-derives `pre_rcm`, `rcm`, `ToScalar_Orchard`, the
recovery leaf, the depth-32 tree, the path fold, the statement digest and the witness
commitment, and then compares all of them against the committed vectors *and* against a fixture
the native binary has just produced.

```text
33/33 comparisons matched (52/52 BLAKE2b KATs, 3 notes, 16 vector checks, 8 fixture checks)
```

| Group | Comparisons | What a mismatch would mean |
|---|---:|---|
| BLAKE2b KATs | 52 | the harness's own hash is wrong, so nothing below it counts |
| vectors, per note (×3) | 4 each | `pre_rcm` layout, `rcm`, `ToScalar`, leaf input |
| tree | 3 | empty leaf, first empty level, root over three notes |
| `ToScalar` edges | 4 | reduction at `0`, `q−1`, `q`, `2^512−1` |
| anchor vector | 2 | a second note with a different `rseed` and `v` |
| tag placement | 1 | proves the tag-in-message and tag-in-personalization functions differ |
| fixture | 8 | native `check`, `leaf_data`, `rcm`, `rcm_scalar`, `witness_bytes`, `proof_system: "none"`, and a path folded **in JS** matching the anchor |

Two defects, both real, both found by building it:

1. **`node:crypto` silently ignores the `personalization` option for BLAKE2b-512.** On Node
   v22.22.3, `createHash('blake2b512', { personalization: Buffer.from("Zcash_ExpandSeed") })`
   returns the same digest as passing no options at all — measured, not guessed. Every domain in
   this protocol lives in the personalization, so a verifier built on `node:crypto` would have
   collapsed six functions into one and still produced plausible-looking 64-byte values. The
   harness therefore carries its own BLAKE2b (`tools/blake2b.mjs`, ~120 lines of BigInt) pinned
   to `hashlib` by `tools/blake2b_kat.json` — 52 cases, regenerable with
   `tools/gen_blake2b_kat.py`, including RFC 7693's `"abc"` and lengths straddling the 128-byte
   block boundary in both directions.
2. **The doc comments described a different function than the code computed.** Six places wrote
   the domain tags as `H(0x31 ‖ public inputs)`, i.e. tag prepended to the message; the code
   puts the tag in BLAKE2b's parameter block (`blake2b512::hash_tagged`). An implementer following
   the comments would compute different digests and have no way to tell which side was wrong.
   The vectors decided it — `tests/zip2005_vectors.json` pins `personal_this_repo`, and
   `src/blake2b512.rs` is the definition — so the *comments* were corrected to `H_tag(0x31, ·)`,
   not the code. `tests/zip2005_vectors.rs::the_vector_file_names_the_personalization_it_used`
   is the test that keeps this honest.

The harness failed its own first run, on the fixture path fold: it folded `leaf_data` where the
tree leaf is `H_tag(0x00, leaf_data)`. That is worth stating because it is evidence the
comparison is not vacuous — a checker that passes on its first attempt is usually a checker that
is comparing the wrong things.

Wall clock for the whole run, 5 consecutive runs: **77, 79, 92, 93, 94 ms** — nearly all of it
process start plus pure-JS BLAKE2b at ~616 µs/KiB. It is a correctness harness, not a
performance one; the 21.9 µs wasm figure below is the number to use for cost.

**What it does not prove:** that the relation is the one Zcash needs (that still needs Pallas and
a Sinsemilla tree), that a *proof* verifies (there is none), or that the Rust code is
constant-time. It proves the hash-only layer has three implementations that agree, field by
field, on the same committed constants — and that the recorded constants are reproducible from
the documentation alone.

## The CLI is native re-execution, and says so

```
$ zip2005 check claim.json witness.json
{ "layer": "H", "proof_system": "none",
  "method": "native re-execution with a public witness", "verified": true, ... }
```

Exit codes: `0` verified, `1` the claim is false (`RcmMismatch`, `PathBitMismatch`,
`AnchorMismatch`, `PathLength`, `IndexOutOfRange`), `2` your file is broken. The distinction
is tested, because an offline verifier that exits 0 on garbage is worse than none.

There is deliberately no `prove` subcommand. The AIR for this relation does not exist yet, so
there is no STARK to emit, and a subcommand named `prove` would be a lie in the help text.
What the CLI does give a second party today: they can re-run the check themselves without
trusting our binary, and `statement_digest` / `witness_commitment` are the two values a future
proof will carry.

## Measured (linux x86_64, release, 1 000 rounds, `black_box`)

| Operation | Cost | Size |
|---|---|---|
| `derive_rcm` | 0.82 µs | 169 B hashed → 64 B |
| `to_scalar_orchard` | 1.14 µs | 512 bit → 255 bit |
| `statement_digest` | 0.32 µs | 128 B → 64 B |
| `encode_witness` | 0.13 µs | 2 354 B out |
| `decode_witness` | 0.13 µs | 2 354 B in |
| `witness_commitment` | 5.26 µs | 2 354 B hashed |
| `check`, layer H | 13.01 µs | — |
| `zip2005 vectors` end to end | **1.74 ms** (50 runs / 0.087 s, process spawn included) | 28 checks |
| `zip2005` release binary | — | 484 968 B |
| wasm32 release rlib | — | 1 001 342 B (round 29; sized a build, never ran it) |
| wasm32 `cdylib` module | — | **106 034 B**, 0 imports |
| `check` inside wasm, buffers copied per call | 26.9–34.2 µs | 2 000 rounds, 3 runs |
| `check` inside wasm, pointers reused | **21.88 / 21.92 / 22.04 µs** | 2 000 rounds, 3 runs |
| `check` native, same instance, same hour | 11.61 µs | `recover_kat`, 1 000 rounds |

Wasm costs **1.89×** the native figure measured minutes apart on the same machine. That is a
plausible number for BLAKE2b-512 in a 32-bit address space (every 64-bit word in the compression
function is split across two wasm locals) and it is *not* being presented as a limit: a browser,
a wasm-SNARK prover and a native binary are three different cost models, and only two of them
have been measured here.

These are **not** the numbers from `docs/ZIP2005-IMPLEMENTED.md`: that table was measured on a
different sandbox instance and read 0.45 / 0.93 / 9.38 µs for `derive_rcm` / `to_scalar` /
`check`. Same code, same commands, 40–80 % apart. Compare runs within one instance only; do
not diff across machines and call it a regression.

## Executing the wasm build, and why it found nothing (this time)

Round 29 recorded `wasm32` as *compiled but never executed*, with the honest note that
`usize` is 32 bits there and `index < 2^32` is exactly the check that behaves differently.
This round closes it. `circuit/tools/wasm_parity.mjs` loads
`target/wasm32-unknown-unknown/release/hcmtrail_circuit.wasm`, refuses to run if the module
imports anything, checks the ABI version, and then compares its output against the native
binary on identical bytes.

The bytes it feeds in are built **in JavaScript**, from the JSON that
`zip2005 fixture <dir>` writes — not lifted out of the Rust encoder. So the harness is also a
second implementation of the wire format: if `src/encoding.rs` documented a layout that the
code did not implement, or the other way round, the wasm module would decode different bytes
and every digest would disagree. `public_inputs_hex` is compared against
`zip2005 statement`'s own encoding for the same reason.

```text
wasm: 106034 bytes, imports 0, abi v1, exports 8
17/17 comparisons matched · wasm 106034 B · check 21.882 µs/call steady-state · 2000 rounds
```

The 17 comparisons, in full:

| # | Comparison | Result |
|---:|---|---|
| 1 | witness encoded in JS is exactly 2 354 bytes | ok |
| 2 | the native binary verifies its own fixture | ok |
| 3 | wasm returns `0` for that fixture | ok |
| 4–7 | `statement_digest`, `witness_commitment`, `leaf_data`, `rcm` byte-identical to native | ok |
| 8 | JS-encoded public inputs match `zip2005 statement` | ok |
| 9–13 | flipped `ρ` / `anchor` / `rcm` / `index` / direction bit → code `1` | ok |
| 14 | witness with version byte `2` → code `-1`, not `1` | ok |
| 15 | `zip2005_vectors` in wasm returns the same comparison count as native | ok |
| 16 | same tree root (`0e0c7885…10912150`) from inside wasm | ok |
| 17 | pre-allocated pointers still verify (isolates the allocator from the check) | ok |

Comparison 14 is the one worth keeping: a harness that cannot tell *"your bytes are malformed"*
from *"your claim is false"* will eventually report a broken test as a security result. The ABI
uses `-1` and `1` for exactly that reason, and `src/wasm_api.rs` tests both codes natively too.

**What this proves:** the same relation, on the same bytes, gives the same five digests in two
different code models, and the 2 354-byte layout in the docs is implementable in ~40 lines of
JavaScript. **What it does not prove:** that the relation is right (that needs Pallas), that the
module runs in a browser, or that anything is constant-time — wasm has no timing guarantees and
this table measures a verifier, not a secret-holding prover.

## Not tested, in the order it should be fixed

1. **Anything Pallas.** `cm = NoteCommit(...)`, `nf`, `ivk`, `SoK^qsk`, RedDSA. No test can
   exist here because the code cannot compute them. This is the largest hole and it is not a
   testing problem.
2. **Differential test against upstream `zcash`.** `orchard` 0.16 / `zcash_primitives` would
   give real Sinsemilla commitments and real nullifiers for real V3 notes — the only way to
   prove our `pre_rcm`/`rcm` are byte-identical to the reference implementation. Blocked:
   crates.io is unreachable in this sandbox, so the crate cannot be vendored. The foreign
   agent's 4/4 pass against `orchard` is the closest thing anyone has, and it was not run
   here, so it is not in this table.
3. **AIR constraint tests.** For the STARK that does not exist yet: row constraints satisfied
   by an honest trace, boundary constraints, and a deliberately broken trace per constraint.
   The measurement that gates the design is rows per BLAKE2b block: 2 compressions for
   `derive_rcm` alone, plus 32 for the path.
4. **Longer fuzz.** 4 096 flips and 20 000 random buffers now; 10^6 and structured mutations
   (field swaps, two-byte flips, path reordering) next. Cheap, and the first 4 096 already
   found one bug.
5. **Wasm *outside* V8.** The module now executes (`node v22.22.3`, 17/17 comparisons, section
   below), but only there: not in a browser, not under `wasm32-wasip1`, not inside any zkVM, and
   never on a 32-bit *host* — a wasm module's `usize` is 32-bit regardless of host, and that is
   the part that is now covered.
6. **Big-endian host.** Not available, so untested. Every field is explicitly
   `to_le_bytes`, which is the point, but "explicit" is a code review claim, not a test.

## The sentence to keep

> The Rust `check()` proves *"the prover knows a note whose `rcm` binds its own fields, and
> whose `(ρ, cm★x)` leaf is in the re-hashed tree at this anchor"*. It does **not** prove
> `cm = NoteCommit(...)` and it does **not** prove `nf` is that note's nullifier.

`Verified::assumptions()` returns three named assumptions with every `Ok`, and
`recover::tests::rk_and_nf_are_carried_but_not_constrained` asserts the gap positively — it
fails the day someone closes it without updating this document.
