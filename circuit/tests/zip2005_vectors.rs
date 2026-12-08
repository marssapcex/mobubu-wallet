//! Cross-language check against the Python generator's committed output.
//!
//! `circuit/tools/gen_zip2005_vectors.py` is an independent implementation of the same
//! specification: `hashlib.blake2b` instead of the hand-rolled BLAKE2b in this crate, Python
//! big integers instead of four-limb arithmetic, and a tree built from a different code path.
//! If both agree, the constants pinned in the unit tests are evidence about the code rather
//! than a record of what the code happens to print.
//!
//! Regenerate with:
//!
//! ```text
//! python3 circuit/tools/gen_zip2005_vectors.py --out circuit/tests/zip2005_vectors.json
//! ```

use std::path::PathBuf;

use hcmtrail_circuit::encoding::hex_encode;
use hcmtrail_circuit::minijson;
use hcmtrail_circuit::vectors::check_vectors;

/// The committed file, embedded at compile time.
const EMBEDDED: &str = include_str!("zip2005_vectors.json");

fn on_disk() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/zip2005_vectors.json");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn the_committed_vectors_agree_with_this_build() {
    let report = check_vectors(EMBEDDED).unwrap_or_else(|failures| {
        panic!("{} disagreement(s):\n{}", failures.len(), failures.join("\n"))
    });
    assert_eq!(report.notes, 3, "the file ships three synthetic notes");
    // 4 header + 4 to_scalar edges + 3 anchor-vector fields + 4 per note + 1 root + 3 checks.
    assert!(report.checks >= 25, "only {} comparisons ran", report.checks);
    assert_eq!(
        hex_encode(&report.root),
        "0e0c7885c2ba58690f94e0757a80349f3037c8a6a3fe37574357d0a474fe62e3\
         199df9a120765c46390652c4099d8c3b4ee3279c97bdc356ed510a6810912150"
    );
}

#[test]
fn the_file_on_disk_is_the_file_embedded_in_this_test() {
    // Guards the one failure mode an embedded fixture always has: the file on disk gets
    // regenerated while the binary keeps testing the old copy.
    assert_eq!(on_disk(), EMBEDDED);
}

#[test]
fn a_single_changed_digit_is_reported_with_its_field_name() {
    // Take a real value and break one nibble of it. The report must name the field, or the
    // next person to hit a drift has to bisect 5 KB of JSON by hand.
    let original = "49a8db53c455973dcc8031ebc8dfad9be86c70de01fb02038afdb5bf30b9b0d7";
    let broken = "49a8db53c455973dcc8031ebc8dfad9be86c70de01fb02038afdb5bf30b9b0d8";
    assert!(EMBEDDED.contains(original));
    let mutated = EMBEDDED.replacen(original, broken, 1);

    let failures = check_vectors(&mutated).expect_err("changing cm must be detected");
    assert!(
        failures.iter().any(|f| f.starts_with("notes[0].leaf_data")),
        "expected a notes[0].leaf_data failure, got {failures:?}"
    );
    // One changed field must not cascade into a wall of noise about unrelated fields.
    assert!(failures.len() <= 2, "too many failures: {failures:?}");
}

#[test]
fn a_truncated_file_is_rejected_without_panicking() {
    let mut failures = check_vectors(EMBEDDED.get(..1000).expect("long enough"))
        .expect_err("truncated JSON must not verify");
    assert!(!failures.is_empty());
    // Whatever it complains about, it must not be a panic and must mention JSON.
    failures.sort();
    assert!(
        failures.iter().any(|f| f.contains("JSON")),
        "expected a JSON complaint, got {failures:?}"
    );
}

#[test]
fn the_vector_file_names_the_personalization_it_used() {
    // The single most dangerous mistake in this whole module is hashing with the repo's
    // personalization instead of Zcash's. The file records both, so a regenerated file that
    // silently switched is caught here rather than in a proof nobody can reproduce.
    let value = minijson::parse(EMBEDDED).expect("valid JSON");
    assert_eq!(value.str_at("personal_zcash"), Some("Zcash_ExpandSeed"));
    assert_ne!(value.str_at("personal_zcash"), value.str_at("personal_this_repo"));
}
