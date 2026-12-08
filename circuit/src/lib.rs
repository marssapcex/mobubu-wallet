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
//! This crate currently ships the primitives the rest of the system stands on, each with
//! known-answer tests: BLAKE2b-512, Goldilocks + Fp2, a depth-32 Merkle tree, and a
//! Fiat–Shamir transcript. No field extension arithmetic is used to *hide* anything yet;
//! the AIR and the FRI prover land on top of these modules.

pub mod blake2b512;
pub mod field;
pub mod merkle;
pub mod transcript;

pub use blake2b512::{blake2b512, hash_tagged};
pub use field::{Fp, Fp2, P};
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
