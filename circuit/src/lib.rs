//! hcmtrail post-quantum proof system — foundations.
//!
//! Design constraints that are not negotiable, from the CNSA 2.0 analysis:
//!   * no elliptic curves, no pairings: P-256/X25519/Ed25519/BN254/BLS12-381 are all
//!     either deprecated, under active suspicion of classical attack, or outright
//!     broken by Shor;
//!   * no trusted setup and no KZG: a transparent, hash-based proof system only;
//!   * the transcript and every Merkle node use BLAKE2b-512 (256-bit collision
//!     resistance, no length extension);
//!   * the proof field must be ≥256 bits for a 128-bit *quantum* claim, because Grover
//!     halves the field-size cap; that rules out Goldilocks alone and rules in Fp4/Fp8.
//!
//! What ships today, each with known-answer tests: BLAKE2b-512, Goldilocks + Fp2, the
//! extension tower up to Fp8, a depth-32 Merkle tree, a Fiat–Shamir transcript, and a working
//! FRI prover/verifier over Fp8 committed with BLAKE2b-512. What does not ship yet: the AIR for
//! the note-withdraw relation, the Solidity verifier, and anything that touches keys.
//!
//! Measured, not assumed: `cargo run --release --bin kat` prints the real size of a FRI proof
//! at several domain sizes. At a 2^16 trace it is 1.58 MB (600 KB if openings are deduplicated),
//! which is why `docs/PQ-PROFILE.md` records that the L1 gas budget cannot hold this profile
//! and that milestone 4 needs an explicit off-chain/L2/recursion decision first.

pub mod batch;
pub mod blake2b512;
pub mod field;
pub mod fp8;
pub mod fri;
pub mod merkle;
pub mod transcript;

pub use blake2b512::{blake2b512, hash_tagged};
pub use field::{Fp, Fp2, P};
pub use fp8::{Fp4, Fp8};
pub use fri::{
    FriError, Proof, ProverData, MIN_QUERIES, ROOT_OF_UNITY_2_32,
};
pub use merkle::{verify as merkle_verify, Digest, MerkleTree, DEPTH};
pub use transcript::Transcript;

/// Version of the protocol parameters. Any change to a primitive, a tag, a field or a
/// parameter set must bump this string; it is hashed into every transcript label.
pub const PROTOCOL_LABEL: &[u8] = b"hcmtrail/pq-stark/v0.1-cnsa2";

/// Release gate, mirroring `pool/release-policy.mjs` on the Solidity side.
pub struct ReleaseGate;

impl ReleaseGate {
    pub const MIN_CLASSICAL_BITS: u32 = 256;
    pub const TARGET_QUANTUM_BITS: u32 = 128;

    /// FRI soundness in bits: queries × log2(1/rate), capped by field size.
    pub fn fri_bits(queries: u32, log2_inv_rate: u32, field_bits: u32) -> u32 {
        let by_queries = queries.saturating_mul(log2_inv_rate);
        by_queries.min(field_bits)
    }

    /// A profile is releasable when the classical bound clears 256 bits and Grover on
    /// that bound still leaves 128 bits.
    pub fn is_releasable(queries: u32, log2_inv_rate: u32, field_bits: u32) -> bool {
        let classical = Self::fri_bits(queries, log2_inv_rate, field_bits);
        classical >= Self::MIN_CLASSICAL_BITS && classical / 2 >= Self::TARGET_QUANTUM_BITS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_profile_clears_the_release_gate() {
        // The constant the code enforces and the arithmetic the gate claims must agree, or one
        // of them is a lie that only shows up in a document nobody re-runs.
        assert_eq!(MIN_QUERIES, 86);
        assert!(ReleaseGate::is_releasable(
            MIN_QUERIES as u32,
            3,
            512
        ));
        assert!(!ReleaseGate::is_releasable(19, 3, 512));
        // Fp4 is the documented minimum: 86 × 3 = 258, capped at 256 by the field.
        assert_eq!(ReleaseGate::fri_bits(86, 3, 256), 256);
        assert_eq!(ReleaseGate::fri_bits(86, 3, 512), 258);
    }

    #[test]
    fn the_pinned_root_of_unity_is_the_one_in_the_field() {
        let w = ROOT_OF_UNITY_2_32;
        assert_eq!(w.pow(1u64 << 31), Fp(P - 1));
        assert_eq!(w.pow(1u64 << 32), Fp::ONE);
        assert!(fri::omega_of_order(1 << 20).pow_u64(1 << 20) == Fp8::ONE);
    }
}
