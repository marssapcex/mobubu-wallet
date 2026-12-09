//! The hash-only layer of ZIP 2005's Recovery Statement, and an explicit account of what
//! is *not* checked.
//!
//! ZIP 2005 leaves the Recovery Protocol deliberately unspecified, but the statement a
//! future proof system must enforce is stated in prose: given an anchor, a randomized spend
//! validating key `rk` and a nullifier `nf`, the prover knows a note, its keys and a Merkle
//! path such that the key derivations hold, `ivk`, `pk_d`, `ψ`, `rcm` and the commitment are
//! derived as specified, the commitment sits in the re-hashed tree, and `nf` is that note's
//! nullifier.
//!
//! That statement mixes two radically different kinds of arithmetic:
//!
//! * **Layer H — hashes only.** `rcm` binds all five note fields; the leaf `H(ρ ‖ cm★x)` and
//!   the depth-32 path to `anchor`. Post-quantum, because Grover is the only tool a quantum
//!   adversary has against BLAKE2b.
//! * **Layer P — Pallas.** `NoteCommit` is Sinsemilla over Pallas, the nullifier ends in
//!   `Extract_P`, and `ivk`/`pk_d`/`rivk_ext` come from group operations on `ak`/`nk`.
//!
//! This module implements layer H and *refuses* to pretend about layer P. [`check`] returns
//! `Ok` only for what it actually verified, and [`Verified::unchecked_public_inputs`] names
//! the inputs it carried but did not constrain. Anything that needs Pallas returns
//! [`RecoverError::PallasRequired`] rather than a plausible-looking boolean.
//!
//! Consequence, stated in one sentence so it cannot be misread: this proves *"the prover
//! knows a note whose randomness binds its own fields, and whose `(ρ, cm★x)` leaf is in the
//! tree at this anchor"*. It does **not** prove that `cm★x` was computed correctly from
//! those fields, and it does **not** prove that `nf` is that note's nullifier.

use crate::merkle::{self, Digest};
use crate::zip2005::{derive_rcm, recovery_leaf_data, to_scalar_orchard};

/// Public inputs of the recovery statement, as a verifier would see them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicInputs {
    /// Root of the re-hashed commitment tree at some block height.
    pub anchor: Digest,
    /// Randomized spend validating key. Carried, not constrained here (see [`Assumption`]).
    pub rk: [u8; 32],
    /// Nullifier. Carried, not constrained here (see [`Assumption`]).
    pub nf: [u8; 32],
}

/// Everything the prover must know. `rcm` is included so that a wrong field is caught as a
/// randomness mismatch, which is what makes the tamper matrix below distinguishable.
#[derive(Clone, Debug)]
pub struct Witness {
    pub rseed: [u8; 32],
    pub g_d: [u8; 32],
    pub pk_d: [u8; 32],
    pub v: u64,
    pub rho: [u8; 32],
    pub psi: [u8; 32],
    pub rcm: [u8; 64],
    pub cm: [u8; 32],
    pub index: usize,
    pub path: Vec<(Digest, bool)>,
}

/// Why a check failed. Deliberately fine-grained: a coarse "invalid" would let a test pass
/// for the wrong reason, which is exactly the failure mode this file exists to avoid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoverError {
    /// `rcm` recomputed from the note fields differs from the one supplied.
    RcmMismatch,
    /// The path's direction bits do not match the leaf index.
    PathBitMismatch,
    /// The recomputed root does not equal the public anchor.
    AnchorMismatch,
    /// The path does not have exactly `DEPTH` siblings.
    PathLength,
    /// The leaf index does not fit in the tree: `index >= 2^DEPTH`.
    ///
    /// Found by `a_single_flipped_bit_never_verifies`: bits 32..63 of the `u64` index are read
    /// by nothing, so without this check the wire format had 2^32 encodings for one statement.
    IndexOutOfRange,
    /// The caller asked for a step that needs Pallas group arithmetic.
    PallasRequired(PallasStep),
}

/// The steps this crate cannot perform, named so they can be counted rather than waved at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PallasStep {
    /// `cm = NoteCommit^Orchard(g_d, pk_d, v, rcm)` — Sinsemilla over Pallas.
    NoteCommitment,
    /// `nf = Extract_P(PRF^nf_nk(ρ) ‖ ψ)`.
    Nullifier,
    /// `ivk`, `pk_d`, `rivk_ext` from `ak`/`nk`.
    IncomingViewingKey,
    /// `SoK^qsk` and the RedDSA spend-authorization signature.
    SpendAuthorization,
}

/// Every assumption the returned `Ok` carries. If a check is ever added, remove the entry —
/// the test below fails until it is removed, which is the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assumption {
    /// Tree leaves are `H(ρ ‖ cm★x)` with `cm★x` taken from chain, not recomputed.
    LeafIsHashOfRhoAndCmx,
    /// `cm★x` was validated when the note was created, outside this proof.
    CommitmentCheckedElsewhere,
    /// `nf` corresponds to the same note; nothing here links them.
    NullifierCheckedElsewhere,
}

/// What a successful [`check`] actually established.
#[derive(Clone, Debug)]
pub struct Verified {
    pub anchor: Digest,
    /// Randomness recomputed from the note fields (64 raw bytes).
    pub rcm: [u8; 64],
    /// `ToScalar_Orchard(rcm)` — the value that enters `NoteCommit`. Provided for
    /// measurement and cross-implementation pinning, not checked against anything.
    pub rcm_scalar: [u64; 4],
    /// `H_tag(0x30, ρ ‖ cm★x)`, the leaf input.
    pub leaf_data: Digest,
}

impl Verified {
    /// Public inputs that were carried but not constrained by this check.
    #[must_use]
    pub fn unchecked_public_inputs(&self) -> &'static [&'static str] {
        &["rk", "nf"]
    }

    /// The assumptions this `Ok` is conditional on.
    #[must_use]
    pub fn assumptions(&self) -> &'static [Assumption] {
        &[
            Assumption::LeafIsHashOfRhoAndCmx,
            Assumption::CommitmentCheckedElsewhere,
            Assumption::NullifierCheckedElsewhere,
        ]
    }
}

/// Check the hash-only layer of the recovery statement.
///
/// Order matters for the error taxonomy: randomness first (so a wrong note field is reported
/// as such), then the path direction bits, then the root.
pub fn check(pi: &PublicInputs, w: &Witness) -> Result<Verified, RecoverError> {
    if w.path.len() != merkle::DEPTH {
        return Err(RecoverError::PathLength);
    }
    if u64::try_from(w.index).map_or(true, |index| index >= 1 << merkle::DEPTH) {
        return Err(RecoverError::IndexOutOfRange);
    }

    let rcm = derive_rcm(&w.rseed, &w.g_d, &w.pk_d, w.v, &w.rho, &w.psi);
    if rcm != w.rcm {
        return Err(RecoverError::RcmMismatch);
    }

    for (level, (_, is_right)) in w.path.iter().enumerate() {
        if usize::from(*is_right) != ((w.index >> level) & 1) {
            return Err(RecoverError::PathBitMismatch);
        }
    }

    let leaf_data = recovery_leaf_data(&w.rho, &w.cm);
    if !merkle::verify(&pi.anchor, w.index, &leaf_data, &w.path) {
        return Err(RecoverError::AnchorMismatch);
    }

    Ok(Verified { anchor: pi.anchor, rcm, rcm_scalar: to_scalar_orchard(&rcm), leaf_data })
}

/// Ask for a layer-P step. Always an error, by construction; exists so callers cannot
/// accidentally get a silent `Ok`.
pub fn require_pallas(step: PallasStep) -> Result<(), RecoverError> {
    Err(RecoverError::PallasRequired(step))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blake2b512::hash_tagged;
    use crate::merkle::MerkleTree;

    /// Root of the three synthetic notes below, from
    /// `python3 circuit/tools/gen_zip2005_vectors.py`.
    const ROOT_HEX: &str =
        "0e0c7885c2ba58690f94e0757a80349f3037c8a6a3fe37574357d0a474fe62e3\
         199df9a120765c46390652c4099d8c3b4ee3279c97bdc356ed510a6810912150";

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn hex_to_32(s: &str) -> [u8; 32] {
        let mut out = [0u8; 32];
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap();
        }
        out
    }

    /// A *synthetic* note: the field bytes are pattern-filled and `cm` is an opaque hash,
    /// so this exercises the hash path only. It is not a spendable note and no test here
    /// claims otherwise.
    fn synthetic_note(seed: u8, path_and_index: Option<(Vec<(Digest, bool)>, usize)>) -> Witness {
        let v = 1000 + u64::from(seed);
        let rseed = [seed; 32];
        let g_d = [0x11; 32];
        let pk_d = [0x22; 32];
        let rho = [0x33; 32];
        let psi = [0x44; 32];
        let rcm = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);

        let mut cm_buf = [0u8; 40];
        cm_buf[..32].copy_from_slice(&[seed; 32]);
        cm_buf[32..].copy_from_slice(&v.to_le_bytes());
        let cm: [u8; 32] = hash_tagged(0x33, &cm_buf)[..32].try_into().unwrap();

        let (path, index) = path_and_index.unwrap_or_else(|| (Vec::new(), 0));
        Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index, path }
    }

    fn tree_and_inputs() -> (MerkleTree, PublicInputs) {
        let mut tree = MerkleTree::new();
        for seed in 1u8..=3 {
            let note = synthetic_note(seed, None);
            tree.push(&recovery_leaf_data(&note.rho, &note.cm));
        }
        let pi = PublicInputs { anchor: tree.root(), rk: [0x55; 32], nf: [0x66; 32] };
        (tree, pi)
    }

    #[test]
    fn tree_root_matches_the_python_generator() {
        let (tree, _) = tree_and_inputs();
        assert_eq!(to_hex(&tree.root()), ROOT_HEX);
    }

    #[test]
    fn every_leaf_verifies_against_its_path() {
        let (tree, pi) = tree_and_inputs();
        for (index, seed) in (1u8..=3).enumerate() {
            let path = tree.path(index).expect("leaf exists");
            let note = synthetic_note(seed, Some((path, index)));
            let verified = check(&pi, &note).expect("layer H must accept a real path");
            assert_eq!(verified.anchor, pi.anchor);
            assert_eq!(verified.unchecked_public_inputs(), &["rk", "nf"]);
            assert_eq!(verified.assumptions().len(), 3);
        }
    }

    #[test]
    fn tampering_each_field_yields_its_own_error() {
        let (tree, pi) = tree_and_inputs();
        let path = tree.path(1).expect("leaf exists");
        let base = synthetic_note(2, Some((path, 1)));
        assert!(check(&pi, &base).is_ok());

        // Fields that enter `rcm`: the mismatch must be reported as randomness, not as a
        // generic failure.
        for mutate in [
            (|w: &mut Witness| w.rseed[0] ^= 0xff) as fn(&mut Witness),
            |w: &mut Witness| w.g_d[0] ^= 0xff,
            |w: &mut Witness| w.pk_d[0] ^= 0xff,
            |w: &mut Witness| w.v += 1,
            |w: &mut Witness| w.rho[0] ^= 0xff,
            |w: &mut Witness| w.psi[0] ^= 0xff,
        ] {
            let mut w = base.clone();
            mutate(&mut w);
            assert_eq!(check(&pi, &w).unwrap_err(), RecoverError::RcmMismatch);
        }

        // `cm` and the path are outside `rcm` but inside the leaf, so they must surface as
        // an anchor mismatch.
        let mut w = base.clone();
        w.cm[0] ^= 0xff;
        assert_eq!(check(&pi, &w).unwrap_err(), RecoverError::AnchorMismatch);

        let mut w = base.clone();
        w.path[0].0[0] ^= 0xff;
        assert_eq!(check(&pi, &w).unwrap_err(), RecoverError::AnchorMismatch);

        let mut w = base.clone();
        w.path.pop();
        assert_eq!(check(&pi, &w).unwrap_err(), RecoverError::PathLength);

        let mut w = base.clone();
        w.index = 1 << 32;
        assert_eq!(check(&pi, &w).unwrap_err(), RecoverError::IndexOutOfRange);

        // Direction bits are checked before the root, so a wrong index is reported as such.
        let mut w = base.clone();
        w.index = 2;
        assert_eq!(check(&pi, &w).unwrap_err(), RecoverError::PathBitMismatch);

        // And a wrong anchor is a wrong anchor.
        let mut bad_pi = pi.clone();
        bad_pi.anchor[0] ^= 0xff;
        assert_eq!(check(&bad_pi, &base).unwrap_err(), RecoverError::AnchorMismatch);
    }

    #[test]
    fn rk_and_nf_are_carried_but_not_constrained() {
        // Documenting the gap in code: changing them does not change the verdict. When a
        // real key/nullifier layer lands, this test must be deleted, not weakened.
        let (tree, pi) = tree_and_inputs();
        let path = tree.path(0).expect("leaf exists");
        let note = synthetic_note(1, Some((path, 0)));

        let mut other = pi.clone();
        other.rk = [0x00; 32];
        other.nf = [0xff; 32];
        assert!(check(&other, &note).is_ok());
    }

    /// Deterministic mutation sweep: every single-byte change to the canonical witness
    /// encoding must be rejected, and for the right reason.
    ///
    /// This is the test that has to exist before any of this is worth showing to anyone. The
    /// tamper matrix above checks eleven hand-picked mutations; an adversary does not pick
    /// the mutations we thought of. A xorshift64* generator walks the whole 2354-byte
    /// encoding, flipping one bit at each of 4096 pseudo-random offsets, and the sweep
    /// records *which* error came back so that "rejected" cannot hide a decoder panic or a
    /// mutation that was silently outside the statement.
    #[test]
    fn a_single_flipped_bit_never_verifies() {
        use crate::encoding::{decode_witness, encode_witness};

        let (tree, pi) = tree_and_inputs();
        let path = tree.path(1).expect("leaf exists");
        let base = synthetic_note(2, Some((path, 1)));
        let encoded = encode_witness(&base);
        assert!(check(&pi, &base).is_ok(), "the unmutated witness must pass");

        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut accepted = 0usize;
        let mut rcm = 0usize;
        let mut direction = 0usize;
        let mut anchor = 0usize;
        let mut decode_rejected = 0usize;
        let mut out_of_range = 0usize;
        for _ in 0..4096 {
            let offset = (next() as usize) % encoded.len();
            let bit = (next() % 8) as u8;
            let mut mutated = encoded.clone();
            mutated[offset] ^= 1 << bit;

            let Ok(witness) = decode_witness(&mutated) else {
                decode_rejected += 1;
                continue;
            };
            match check(&pi, &witness) {
                Ok(_) => accepted += 1,
                Err(RecoverError::RcmMismatch) => rcm += 1,
                Err(RecoverError::PathBitMismatch) => direction += 1,
                Err(RecoverError::AnchorMismatch) => anchor += 1,
                Err(RecoverError::IndexOutOfRange) => out_of_range += 1,
                Err(other) => panic!("unexpected error {other:?} at offset {offset}"),
            }
        }
        assert_eq!(accepted, 0, "a one-bit change to the witness verified");
        assert_eq!(
            rcm + direction + anchor + out_of_range + decode_rejected,
            4096,
            "every flip must land in exactly one bucket"
        );
        // The three layers the encoding has to protect must each be exercised, or the sweep
        // is only testing the field the offsets happen to hit.
        for (name, count) in [("rcm", rcm), ("direction", direction), ("anchor", anchor)] {
            assert!(count > 0, "{name} mutations were never produced: {count}");
        }
        println!(
            "mutation sweep: 4096 flips, 0 accepted \
             (rcm {rcm}, direction {direction}, anchor {anchor}, \
             out-of-range {out_of_range}, decode-rejected {decode_rejected})"
        );
    }

    #[test]
    fn layer_p_always_reports_the_missing_step() {
        for step in [
            PallasStep::NoteCommitment,
            PallasStep::Nullifier,
            PallasStep::IncomingViewingKey,
            PallasStep::SpendAuthorization,
        ] {
            assert_eq!(require_pallas(step).unwrap_err(), RecoverError::PallasRequired(step));
        }
    }

    #[test]
    fn synthetic_cm_matches_the_generator_script() {
        // Pins the test fixture itself to the Python side, so a fixture change cannot make
        // the tamper matrix pass vacuously.
        let note = synthetic_note(1, None);
        assert_eq!(to_hex(&note.cm), "49a8db53c455973dcc8031ebc8dfad9be86c70de01fb02038afdb5bf30b9b0d7");
        assert_eq!(
            to_hex(&note.rcm),
            "e0a940da3cc4ffb77185e5ea359ef94b59e0b011924aca65c8ef37adaa846a23\
             b28986447edea4a97220d18f52115dda323f003a37df14bb7124b2f08532748a"
        );
        assert_eq!(to_hex(&note.rho), "33".repeat(32));
        assert_eq!(hex_to_32(&"ab".repeat(32))[0], 0xab);
    }
}
