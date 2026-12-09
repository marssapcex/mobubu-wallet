//! hcmtrail post-quantum proof system — foundations.
//!
//! Design constraints that are not negotiable:
//!   * no elliptic curves, no pairings: P-256/X25519/Ed25519/BN254/BLS12-381 are all
//!     either deprecated, under active suspicion of classical attack, or outright
//!     broken by Shor;
//!   * no trusted setup and no KZG: a transparent, hash-based proof system only;
//!   * the transcript and every Merkle node use BLAKE2b-512 (256-bit collision
//!     resistance, no length extension);
//!   * the proof field must be ≥256 bits for a 128-bit *quantum* claim, because Grover
//!     halves the field-size cap; that rules out Goldilocks alone and rules in Fp4/Fp8.
//!
//! Two layers live here. The generic one is the STARK stack: BLAKE2b-512, Goldilocks + Fp2,
//! the extension tower up to Fp8, a depth-32 Merkle tree, a Fiat–Shamir transcript, and a working
//! FRI prover/verifier over Fp8 committed with BLAKE2b-512. The ZIP 2005 one is the hash-only
//! half of Ironwood quantum recovery: [`zip2005`] derives `rcm` exactly as the ZIP specifies,
//! [`recover`] checks the recovery statement as far as hashes alone can, [`encoding`] fixes the
//! wire format, and [`vectors`] cross-checks the whole thing against an independent Python
//! implementation.
//!
//! What does not ship yet: the AIR for the note-withdraw *or* the recovery relation, the
//! Solidity verifier, and every step that needs Pallas — `NoteCommit`, `nf`, `ivk`, `SoK^qsk`.
//!
//! Measured, not assumed: `cargo run --release --bin kat` prints the real size of a FRI proof
//! at several domain sizes. At a 2^16 trace it is 1.58 MB (600 KB if openings are deduplicated),
//! which is why `docs/PQ-PROFILE.md` records that the L1 gas budget cannot hold this profile
//! and that milestone 4 needs an explicit off-chain/L2/recursion decision first.

pub mod batch;
pub mod blake2b512;
pub mod encoding;
pub mod field;
pub mod fp8;
pub mod fri;
pub mod merkle;
pub mod minijson;
pub mod recover;
pub mod transcript;
pub mod fixture;
pub mod vectors;
pub mod wasm_api;
pub mod zip2005;

pub use blake2b512::{blake2b512, hash_tagged};
pub use field::{Fp, Fp2, P};
pub use fp8::{Fp4, Fp8};
pub use fri::{FriError, Params, Proof, ProverData, ROOT_OF_UNITY_2_32};
pub use merkle::{verify as merkle_verify, Digest, MerkleTree, DEPTH};
pub use encoding::{
    decode_witness, encode_public_inputs, encode_witness, statement_digest, witness_commitment,
};
pub use recover::{Assumption, PallasStep, PublicInputs, RecoverError, Verified, Witness};
pub use transcript::Transcript;
pub use zip2005::{derive_rcm, pre_rcm, recovery_leaf_data, to_scalar_orchard};

/// Version of the protocol parameters. Any change to a primitive, a tag, a field or a parameter
/// set must bump this string; it is hashed into every transcript label.
///
/// v0.2: domain separation moved from a prefixed tag byte to BLAKE2b's 16-byte `personal`
/// parameter (`hcmtrail-pq-v02` + tag), and the state is wiped on drop. Both change every tagged
/// digest in the system, so every pinned value and the FRI parameter profile moved with it.
pub const PROTOCOL_LABEL: &[u8] = b"hcmtrail/pq-stark/v0.2-cnsa2";

/// Release gate, mirroring `pool/release-policy.mjs` on the Solidity side.
pub struct ReleaseGate;

impl ReleaseGate {
    pub const MIN_CLASSICAL_BITS: u32 = 256;
    pub const TARGET_QUANTUM_BITS: u32 = 128;

    /// FRI soundness in bits, the form `winter-air::ProofOptions` documents and ethSTARK uses:
    /// `queries × log2(blowup) + grinding`, capped by the field size. Grinding is not a bonus —
    /// it is a term in the bound, and leaving it out of this function made the gate reject the
    /// profile it had just certified.
    pub fn fri_bits(queries: u32, log2_inv_rate: u32, grinding_bits: u32, field_bits: u32) -> u32 {
        queries
            .saturating_mul(log2_inv_rate)
            .saturating_add(grinding_bits)
            .min(field_bits)
    }

    /// A profile is releasable when the classical bound clears 256 bits and Grover on
    /// that bound still leaves 128 bits.
    pub fn is_releasable(
        queries: u32,
        log2_inv_rate: u32,
        grinding_bits: u32,
        field_bits: u32,
    ) -> bool {
        let classical = Self::fri_bits(queries, log2_inv_rate, grinding_bits, field_bits);
        classical >= Self::MIN_CLASSICAL_BITS && classical / 2 >= Self::TARGET_QUANTUM_BITS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_profile_clears_the_release_gate() {
        // The parameters the code ships and the arithmetic the gate claims must agree, or one of
        // them is a lie that only shows up in a document nobody re-runs.
        let p = Params::PROFILE;
        assert_eq!((p.blowup_log2, p.queries, p.grinding_bits), (5, 48, 18));
        assert_eq!(p.classical_bits(), 258);
        assert_eq!(p.quantum_bits(), 129);
        assert!(p.is_valid() && p.is_releasable());
        assert!(ReleaseGate::is_releasable(
            p.queries as u32,
            p.blowup_log2,
            p.grinding_bits,
            512
        ));
        // The old 86-query / blowup-8 profile still clears the gate, it is just bigger.
        assert!(ReleaseGate::is_releasable(86, 3, 0, 512));
        // Without grinding, 48 queries at blowup 32 are 240 bits: below the bar, which is why
        // the shipped profile grinds 18 bits.
        assert!(!ReleaseGate::is_releasable(48, 5, 0, 512));
        assert_eq!(ReleaseGate::fri_bits(48, 5, 18, 512), 258);
        assert!(!ReleaseGate::is_releasable(19, 3, 0, 512));
        // Fp4 is the documented minimum: 86 × 3 = 258, capped at 256 by the field.
        assert_eq!(ReleaseGate::fri_bits(86, 3, 0, 256), 256);
    }

    #[test]
    fn the_pinned_root_of_unity_is_the_one_in_the_field() {
        let w = ROOT_OF_UNITY_2_32;
        assert_eq!(w.pow(1u64 << 31), Fp(P - 1));
        assert_eq!(w.pow(1u64 << 32), Fp::ONE);
        assert!(fri::omega_of_order(1 << 20).pow_u64(1 << 20) == Fp8::ONE);
    }
}
