# ZIP 2005: what is now implemented in Rust, and what is deliberately absent

Rust only. Zcash is a Rust (Zebra) and C++ (zcashd) codebase; there is no EVM in it, so no
part of the Recovery Protocol is expressed in Solidity. Everything below is
`circuit/src/*.rs`, builds with `cargo`, and runs on `wasm32-unknown-unknown`.

Reproduce:

```bash
source ~/.local/pqtools/env.sh
cd circuit
cargo test --offline                          # 86 tests
cargo run --offline --release --bin recover_kat
python3 tools/gen_zip2005_vectors.py | diff - <(python3 tools/gen_zip2005_vectors.py) && echo "generator is deterministic"
```

## What is implemented

| File | Contents |
|---|---|
| `src/zip2005.rs` | `pre_rcm` (137 B layout), `rcm = ToScalar(PRF^expand_rseed(pre_rcm))` with the **`Zcash_ExpandSeed`** personalization, `ToScalar_Orchard` (512-bit → `q_Pallas`), `recovery_leaf_data = H(0x30 ‖ ρ ‖ cm★x)` |
| `src/recover.rs` | `PublicInputs { anchor, rk, nf }`, `Witness`, `check()`, error taxonomy, `Assumption` enum, `PallasStep` enum |
| `src/bin/recover_kat.rs` | known-answer output + cost measurement |
| `tools/gen_zip2005_vectors.py` | the only source of the constants; `hashlib` only |

## Measured (linux x86_64, release, 1000 rounds, `black_box` around every call)

| Operation | Cost |
|---|---|
| `derive_rcm` (BLAKE2b-512 over 169 B) | **0.45 µs** |
| `to_scalar_orchard` (512-bit mod `q`) | **0.93 µs** |
| `check`, layer H (rcm + leaf + 32-node path) | **9.38 µs** |
| Path witness size | **2 052 B** (32 × 64 B siblings + 32 direction bits) |
| `pre_rcm` | 137 B |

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

## Test inventory (13 new)

- `zip2005`: modulus limbs vs published hex, `pre_rcm` layout, anchor KAT vs `hashlib`,
  `ToScalar` edges (0, q−1, q, 2^512−1), every field changes `rcm`, Zcash-vs-repo
  personalization are different, leaf binds `ρ` and `cm` and is order-sensitive.
- `recover`: root KAT vs the Python generator, every leaf verifies against its path, tamper
  matrix (six field mutations → `RcmMismatch`; `cm`, a path node, the anchor →
  `AnchorMismatch`; truncated path → `PathLength`; wrong index → `PathBitMismatch`),
  `rk`/`nf` unconstrained, all four `PallasStep`s report `PallasRequired`, fixture `cm`
  pinned to the generator.

Total: **86 passed, 0 failed, 0 warnings**; `wasm32-unknown-unknown` release lib builds.

## Next, in dependency order

1. Trace layout for layer H and a real FRI proof over it — measure `rows` first, because the
   BLAKE2b blocks dominate (`derive_rcm` alone is 2 compressions of 128 B, the path is 32
   more).
2. Decide how layer P enters: non-native Pallas AIR, a curve-friendly wrapper, or an
   explicit out-of-protocol assumption signed by the verifier. This is a design decision with
   a number attached, not a coding task.
3. `nf` linkage. Without it, a recovered note can be claimed twice; ZIP 2005 requires the
   recovery protocol to bind `nf`.
