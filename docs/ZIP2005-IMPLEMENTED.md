# ZIP 2005: what is now implemented in Rust, and what is deliberately absent

Rust, with the checks written in two other languages. Zcash is a Rust (Zebra) and C++ (zcashd)
codebase; there is no EVM in it, so no part of the Recovery Protocol is expressed in Solidity.
Everything below is `circuit/src/*.rs`, builds with `cargo`, and runs on
`wasm32-unknown-unknown`; the Python and JavaScript files are harnesses, not shipped code.

Reproduce:

```bash
source ~/.local/pqtools/env.sh
cd circuit
cargo test --offline                          # 120 tests
cargo run --offline --release --bin recover_kat
python3 tools/gen_zip2005_vectors.py --check tests/zip2005_vectors.json
cargo run --offline --release --bin zip2005 -- vectors tests/zip2005_vectors.json
node tools/js_verifier.mjs --vectors tests/zip2005_vectors.json   # third implementation
```

## What is implemented

| File | Contents |
|---|---|
| `src/zip2005.rs` | `pre_rcm` (137 B layout), `rcm = ToScalar(PRF^expand_rseed(pre_rcm))` with the **`Zcash_ExpandSeed`** personalization, `ToScalar_Orchard` (512-bit → `q_Pallas`), `recovery_leaf_data = H_tag(0x30, ρ ‖ cm★x)` |
| `src/recover.rs` | `PublicInputs { anchor, rk, nf }`, `Witness`, `check()`, error taxonomy, `Assumption` enum, `PallasStep` enum |
| `src/encoding.rs` | the wire format: 128-byte public inputs, 2 354-byte witness, `H_tag(0x31, pi)` statement id, `H_tag(0x32, witness)` commitment; strict, canonical decoders |
| `src/vectors.rs` | recomputes every field of the generator's JSON in Rust: 28 comparisons, including the tree root |
| `src/minijson.rs` | 200-line JSON reader, no dependencies, numbers kept as text so `2^53+1` survives |
| `src/bin/zip2005.rs` | CLI: `statement`, `check`, `vectors`; exit `0`/`1`/`2`; **no `prove`**, because there is no AIR yet |
| `src/bin/recover_kat.rs` | known-answer output + cost measurement |
| `src/wasm_api.rs` | `extern "C"` ABI (`abi_version`/`alloc`/`free`/`check`/`vectors`), 256-byte output, `0`/`1`/`-1` for verified / false / malformed |
| `tools/gen_zip2005_vectors.py` | the only source of the constants; `hashlib` only; `--out` / `--check` |
| `tools/js_verifier.mjs` | a third implementation of the hash-only layer, written from the prose; 33 comparisons against the vectors and a live fixture |
| `tools/blake2b.mjs` | BLAKE2b-512 with personalization in plain JS — `node:crypto` ignores that option — pinned to `hashlib` by `tools/blake2b_kat.json` (52 cases) |
| `tests/zip2005_vectors.json` | its committed output, embedded into the test build |
| `tests/zip2005_vectors.rs`, `tests/cli.rs`, `tests/wasm_parity.rs`, `tests/js_verifier.rs` | cross-language drift, the binary's real exit codes, native-vs-wasm agreement, and Rust-vs-JavaScript agreement |

## Measured (linux x86_64, release, 1 000 rounds, `black_box` around every call)

| Operation | Cost |
|---|---|
| `derive_rcm` (BLAKE2b-512 over 169 B) | **0.82 µs** |
| `to_scalar_orchard` (512-bit mod `q`) | **1.14 µs** |
| `statement_digest` (128 B → 64 B) | **0.32 µs** |
| `encode_witness` / `decode_witness` | **0.13 µs** each, 2 354 B |
| `witness_commitment` (2 354 B) | **5.26 µs** |
| `check`, layer H (rcm + leaf + 32-node path) | **13.01 µs** |
| `zip2005 vectors` end to end (process spawn included) | **1.74 ms** |
| Path witness size | **2 052 B** (32 × 64 B siblings + 32 direction bits) |
| `pre_rcm` | 137 B |

The previous revision of this table read 0.45 / 0.93 / 9.38 µs for the first, second and sixth
row. Same code, different sandbox instance, 40–80 % apart — so both are recorded and neither is
called a regression.

Pinned values: root of the three-note fixture `0e0c7885…0912150`, `rcm` for the anchor note
`882e9656…0119bc`, `ToScalar` `227c1dfc…0e556d0`.

## What is *not* implemented, on purpose

The recovery statement is not one relation, it is two:

- **Layer H** (above) — hashes only, post-quantum.
- **Layer P** — `NoteCommit` (Sinsemilla over Pallas), `nf = Extract_P(PRF^nf_nk(ρ) ‖ ψ)`,
  `ivk`/`pk_d`/`rivk_ext` from `ak`/`nk`, `SoK^qsk`, RedDSA.

Layer P needs Pallas group arithmetic inside the proof system. This crate has no curve code
and will not grow one by pretending. Every layer-P entry point returns
`Err(RecoverError::PallasRequired(step))`, and `Verified::unchecked_public_inputs()` reports
`["rk", "nf"]` in the successful case, so a caller cannot read more into `Ok(())` than is
there. `recover::tests::rk_and_nf_are_carried_but_not_constrained` asserts that gap
positively, so it fails the day someone closes it without saying so.

Therefore the honest sentence for this module is:

> It proves knowledge of a note whose randomness binds its own fields, and whose
> `(ρ, cm★x)` leaf sits at the given anchor. It does not prove that `cm★x` was computed
> correctly from those fields, and it does not prove that `nf` is that note's nullifier.

## Test inventory

- `zip2005`: modulus limbs vs published hex, `pre_rcm` layout, anchor KAT vs `hashlib`,
  `ToScalar` edges (0, q−1, q, 2^512−1), every field changes `rcm`, Zcash-vs-repo
  personalization are different, leaf binds `ρ` and `cm` and is order-sensitive.
- `recover`: root KAT vs the Python generator, every leaf verifies against its path, tamper
  matrix (six field mutations → `RcmMismatch`; `cm`, a path node, the anchor →
  `AnchorMismatch`; truncated path → `PathLength`; wrong index → `PathBitMismatch`),
  `rk`/`nf` unconstrained, all four `PallasStep`s report `PallasRequired`, fixture `cm`
  pinned to the generator.

Plus, this round: 9 `encoding` tests (golden digests, canonical decoding, total decoding on
20 000 random buffers), 5 `minijson` tests, 1 `vectors` test, the 4 096-flip mutation sweep in
`recover`, 5 cross-language tests and 6 CLI tests.

Total: **113 passed, 0 failed, 0 warnings**; `wasm32-unknown-unknown` release lib builds
(1 001 342 B). The sweep found a real malleability bug in the wire format on its first run —
index bits 32..63 were read by nothing — and `docs/ZIP2005-TESTS.md` records both the fix and
what is still untested.

## Next, in dependency order

1. Trace layout for layer H and a real FRI proof over it — measure `rows` first, because the
   BLAKE2b blocks dominate (`derive_rcm` alone is 2 compressions of 128 B, the path is 32
   more). `docs/ZIP2005-TESTS.md` lists the constraint tests this needs.
2. Decide how layer P enters: non-native Pallas AIR, a curve-friendly wrapper, or an
   explicit out-of-protocol assumption signed by the verifier. This is a design decision with
   a number attached, not a coding task.
3. `nf` linkage. Without it, a recovered note can be claimed twice; ZIP 2005 requires the
   recovery protocol to bind `nf`.
