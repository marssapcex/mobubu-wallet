# ZIP 2005 recovery layer: what the tests actually test, and what they do not

Rust only. Everything below is `circuit/`, builds with `cargo`, runs offline, and has no
dependencies — the crate's `[dependencies]` section is empty on purpose.

```bash
source ~/.local/pqtools/env.sh
cd circuit
cargo test --offline                       # 113 tests
cargo run --offline --release --bin recover_kat
python3 tools/gen_zip2005_vectors.py --check tests/zip2005_vectors.json
```

The first command is the whole claim. If it does not print `113 passed; 0 failed; 0 warnings`,
nothing else in this document is worth reading.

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

**113 total: 102 unit + 6 CLI + 5 vector-file. 0 failed, 0 warnings.** 27 of them are new
this round — 9 `encoding`, 5 `minijson`, 1 `vectors`, 1 mutation sweep in `recover`, 5
vector-file, 6 CLI — and the 86 before them are unchanged.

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
| `zip2005` release binary | — | 467 184 B |
| wasm32 release rlib | — | 1 001 342 B |

These are **not** the numbers from `docs/ZIP2005-IMPLEMENTED.md`: that table was measured on a
different sandbox instance and read 0.45 / 0.93 / 9.38 µs for `derive_rcm` / `to_scalar` /
`check`. Same code, same commands, 40–80 % apart. Compare runs within one instance only; do
not diff across machines and call it a regression.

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
5. **Wasm execution.** The `wasm32-unknown-unknown` release build compiles; nothing *runs* it
   yet. A digest comparison between native and wasm would catch a `usize` width assumption —
   the `index < 2^32` check is exactly the kind of code that behaves differently there.
6. **Big-endian host.** Not available, so untested. Every field is explicitly
   `to_le_bytes`, which is the point, but "explicit" is a code review claim, not a test.

## The sentence to keep

> The Rust `check()` proves *"the prover knows a note whose `rcm` binds its own fields, and
> whose `(ρ, cm★x)` leaf is in the re-hashed tree at this anchor"*. It does **not** prove
> `cm = NoteCommit(...)` and it does **not** prove `nf` is that note's nullifier.

`Verified::assumptions()` returns three named assumptions with every `Ok`, and
`recover::tests::rk_and_nf_are_carried_but_not_constrained` asserts the gap positively — it
fails the day someone closes it without updating this document.
