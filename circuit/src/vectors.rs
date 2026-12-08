//! Cross-language agreement with `circuit/tools/gen_zip2005_vectors.py`.
//!
//! The Rust tests in `zip2005.rs` and `recover.rs` pin constants that a human copied out of
//! the generator's stdout. That catches a change in the Rust code, but not a change in the
//! generator, and not the case where both drifted together. This module closes that hole by
//! reading the generator's output as a file and recomputing every field of it here:
//!
//! ```text
//! python3 circuit/tools/gen_zip2005_vectors.py --check circuit/tests/zip2005_vectors.json
//! cargo test --test zip2005_vectors
//! ```
//!
//! The generator is an independent implementation — `hashlib.blake2b` instead of the
//! hand-rolled BLAKE2b in `blake2b512.rs`, Python's big integers instead of four-limb
//! arithmetic — so agreement is evidence about the code, not a tautology.
//!
//! Every check is collected before returning, because a report that says *which* field moved
//! is worth more than the first mismatch.

use crate::blake2b512::hash_tagged;
use crate::encoding::{hex_decode_32, hex_encode};
use crate::merkle::{self, Digest, MerkleTree};
use crate::minijson::{self, Value};
use crate::recover::{check, PublicInputs, Witness};
use crate::zip2005::{
    derive_rcm, pre_rcm, recovery_leaf_data, to_scalar_orchard, Q_PALLAS,
};

/// What a successful check established.
#[derive(Clone, Debug)]
pub struct VectorReport {
    /// Number of notes in the file.
    pub notes: usize,
    /// Number of individual comparisons that ran.
    pub checks: usize,
    /// Tree root recomputed from the notes' leaf data.
    pub root: Digest,
}

/// Verify every value in the vector file against this crate.
///
/// Returns the full list of disagreements rather than the first one. An empty list is
/// success; a non-empty one is a drift report, not a crash, because a verifier that panics
/// on bad input is a denial-of-service gadget.
pub fn check_vectors(json: &str) -> Result<VectorReport, Vec<String>> {
    let mut failures = Vec::new();
    let mut checks = 0usize;

    macro_rules! expect_eq {
        ($label:expr, $got:expr, $want:expr) => {{
            checks += 1;
            let got = $got;
            let want = $want;
            if got != want {
                failures.push(format!("{}: got {:?}, want {:?}", $label, got, want));
            }
        }};
    }

    // String comparisons go through owned values: borrowing a `format!` temporary inside a
    // `let` does not live long enough, and loosening the comparison is worse than the two
    // extra macros.
    macro_rules! expect_str {
        ($label:expr, $got:expr, $want:expr) => {{
            checks += 1;
            let got: Option<String> = $got.map(|s: &str| s.to_owned());
            let want: Option<String> = $want;
            if got != want {
                failures.push(format!("{}: got {:?}, want {:?}", $label, got, want));
            }
        }};
    }

    let root_value = match minijson::parse(json) {
        Ok(v) => v,
        Err(e) => return Err(vec![format!("vector file is not valid JSON: {e}")]),
    };

    expect_eq!("depth", root_value.usize_at("depth"), Some(merkle::DEPTH));
    expect_str!(
        "personal_this_repo",
        root_value.str_at("personal_this_repo"),
        Some(core::str::from_utf8(crate::blake2b512::PROTOCOL_PERSONAL).unwrap().to_owned())
    );
    expect_str!("personal_zcash", root_value.str_at("personal_zcash"),
                Some("Zcash_ExpandSeed".to_owned()));
    expect_str!("q_pallas", root_value.str_at("q_pallas"),
                Some(format!("0x{}", limbs_to_hex_int(&Q_PALLAS))));

    // Empty-subtree digests: the generator folds them itself, so this checks the tree shape
    // and not just the leaves.
    expect_str!(
        "empty_leaf",
        root_value.str_at("empty_leaf"),
        Some(hex_encode(&hash_tagged(0x02, &[0u8])))
    );

    // `to_scalar_edges`.
    if let Some(edges) = root_value.get("to_scalar_edges") {
        let q_bytes = limbs_to_le_bytes(&Q_PALLAS);
        expect_str!(
            "to_scalar_edges.zero",
            edges.str_at("zero"),
            Some(format!("0x{}", limbs_to_hex_int(&to_scalar_orchard(&[0u8; 64]))))
        );
        expect_str!(
            "to_scalar_edges.q",
            edges.str_at("q"),
            Some(format!("0x{}", limbs_to_hex_int(&to_scalar_orchard(&q_bytes))))
        );
        expect_str!(
            "to_scalar_edges.all_ones",
            edges.str_at("all_ones"),
            Some(format!("0x{}", limbs_to_hex_int(&to_scalar_orchard(&[0xff; 64]))))
        );
        // The generator computes `q-1` with Python integers; recompute the reduction here so
        // the comparison is against Rust arithmetic, not against a copied string.
        let mut q_minus_1 = q_bytes;
        q_minus_1[0] -= 1;
        expect_str!(
            "to_scalar_edges.q_minus_1",
            edges.str_at("q_minus_1"),
            Some(format!("0x{}", limbs_to_hex_int(&to_scalar_orchard(&q_minus_1))))
        );
    } else {
        failures.push("to_scalar_edges: missing".to_owned());
    }

    // The fixed anchor vector, the one every other test is pinned to.
    if let Some(anchor) = root_value.get("anchor_vector") {
        let rseed: [u8; 32] = core::array::from_fn(|i| i as u8);
        let g_d = [0x11u8; 32];
        let pk_d = [0x22u8; 32];
        let rho = [0x33u8; 32];
        let psi = [0x44u8; 32];
        let v = 1000u64;
        let digest = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);

        expect_eq!(
            "anchor_vector.pre_rcm_len",
            anchor.usize_at("pre_rcm_len"),
            Some(pre_rcm(&g_d, &pk_d, v, &rho, &psi).len())
        );
        expect_str!(
            "anchor_vector.digest64",
            anchor.str_at("digest64"),
            Some(hex_encode(&digest))
        );
        expect_str!(
            "anchor_vector.to_scalar",
            anchor.str_at("to_scalar"),
            Some(format!("0x{}", limbs_to_hex_int(&to_scalar_orchard(&digest))))
        );
    } else {
        failures.push("anchor_vector: missing".to_owned());
    }

    // Notes, then the tree built from their leaf data.
    let note_values = root_value.get("notes").and_then(Value::as_array).unwrap_or_default();
    if note_values.is_empty() {
        failures.push("notes: empty or missing".to_owned());
    }

    let mut witnesses: Vec<Witness> = Vec::with_capacity(note_values.len());
    let mut leaves: Vec<Digest> = Vec::with_capacity(note_values.len());
    let mut tree = MerkleTree::new();

    for (i, note) in note_values.iter().enumerate() {
        let label = |field: &str| format!("notes[{i}].{field}");
        let rseed = match note.str_at("rseed").map(hex_decode_32).transpose() {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                failures.push(format!("{}: missing", label("rseed")));
                continue;
            }
            Err(e) => {
                failures.push(format!("{}: {e}", label("rseed")));
                continue;
            }
        };
        let g_d = hex_decode_32(note.str_at("g_d").unwrap_or("")).unwrap_or([0u8; 32]);
        let pk_d = hex_decode_32(note.str_at("pk_d").unwrap_or("")).unwrap_or([0u8; 32]);
        let rho = hex_decode_32(note.str_at("rho").unwrap_or("")).unwrap_or([0u8; 32]);
        let psi = hex_decode_32(note.str_at("psi").unwrap_or("")).unwrap_or([0u8; 32]);
        let cm = hex_decode_32(note.str_at("cm").unwrap_or("")).unwrap_or([0u8; 32]);
        let v = note.u64_at("v").unwrap_or(0);

        let pre = pre_rcm(&g_d, &pk_d, v, &rho, &psi);
        expect_str!(label("pre_rcm"), note.str_at("pre_rcm"), Some(hex_encode(&pre)));

        let rcm = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);
        expect_str!(label("rcm"), note.str_at("rcm"), Some(hex_encode(&rcm)));
        expect_str!(
            label("to_scalar"),
            note.str_at("to_scalar"),
            Some(format!("0x{}", limbs_to_hex_int(&to_scalar_orchard(&rcm))))
        );

        let leaf_data = recovery_leaf_data(&rho, &cm);
        expect_str!(label("leaf_data"), note.str_at("leaf_data"), Some(hex_encode(&leaf_data)));

        leaves.push(leaf_data);
        tree.push(&leaf_data);
        witnesses.push(Witness {
            rseed,
            g_d,
            pk_d,
            v,
            rho,
            psi,
            rcm,
            cm,
            index: i,
            path: Vec::new(),
        });
    }

    let recomputed_root = tree.root();
    expect_str!(
        "root",
        root_value.str_at("root"),
        Some(hex_encode(&recomputed_root))
    );

    // Every note must also satisfy the layer-H check with a path from the tree rebuilt here.
    let pi = PublicInputs { anchor: recomputed_root, rk: [0x55; 32], nf: [0x66; 32] };
    for (i, w) in witnesses.iter_mut().enumerate() {
        let path = match tree.path(i) {
            Some(path) => path,
            None => {
                failures.push(format!("notes[{i}]: no path"));
                continue;
            }
        };
        w.path = path;
        checks += 1;
        if let Err(e) = check(&pi, w) {
            failures.push(format!("notes[{i}]: layer-H check failed: {e:?}"));
        }
    }

    if failures.is_empty() {
        Ok(VectorReport { notes: witnesses.len(), checks, root: recomputed_root })
    } else {
        Err(failures)
    }
}

/// Big-endian hex of a limb array, no leading zeroes, no `0x`.
fn limbs_to_hex_int(limbs: &[u64; 4]) -> String {
    let mut bytes = [0u8; 32];
    for (i, limb) in limbs.iter().enumerate() {
        bytes[i * 8..(i + 1) * 8].copy_from_slice(&limb.to_le_bytes());
    }
    bytes.reverse();
    let hex = hex_encode(&bytes);
    let trimmed = hex.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Little-endian bytes of a limb array, the form `to_scalar_orchard` consumes.
fn limbs_to_le_bytes(limbs: &[u64; 4]) -> [u8; 64] {
    let mut bytes = [0u8; 64];
    for (i, limb) in limbs.iter().enumerate() {
        bytes[i * 8..(i + 1) * 8].copy_from_slice(&limb.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_int_matches_python_hex() {
        // Python prints `hex(int)` with no padding and a `0x`; the comparison in
        // `check_vectors` is string-based, so this has to be exact.
        assert_eq!(limbs_to_hex_int(&[0u64; 4]), "0");
        assert_eq!(limbs_to_hex_int(&[1u64, 0, 0, 0]), "1");
        assert_eq!(limbs_to_hex_int(&[0u64, 0, 0, 1]), "1000000000000000000000000000000000000000000000000"); // 2^192
        assert_eq!(
            limbs_to_hex_int(&Q_PALLAS),
            "40000000000000000000000000000000224698fc0994a8dd8c46eb2100000001"
        );
    }
}
