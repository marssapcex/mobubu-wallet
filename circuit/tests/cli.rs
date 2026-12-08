//! End-to-end tests for the `zip2005` binary: real files, real process, real exit codes.
//!
//! A CLI that is only exercised through its library functions is a CLI nobody has ever run.
//! These tests spawn the compiled binary, hand it files on disk, and check the exit code and
//! the JSON it prints — including the failure paths, because an offline verifier that exits 0
//! on garbage is worse than no verifier at all.

use std::path::{Path, PathBuf};
use std::process::Command;

use hcmtrail_circuit::encoding::{hex_encode, statement_digest, witness_commitment};
use hcmtrail_circuit::merkle::MerkleTree;
use hcmtrail_circuit::minijson;
use hcmtrail_circuit::recover::{PublicInputs, Witness};
use hcmtrail_circuit::zip2005::{derive_rcm, recovery_leaf_data};

const BIN: &str = env!("CARGO_BIN_EXE_zip2005");

/// A directory that does not collide between test binaries or concurrent runs.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zip2005-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn write(dir: &Path, name: &str, contents: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).expect("write fixture");
    path
}

/// The same synthetic note the unit tests use, with a real path from a one-leaf tree.
fn fixture() -> (PublicInputs, Witness) {
    let v = 1001u64;
    let rseed = [1u8; 32];
    let g_d = [0x11u8; 32];
    let pk_d = [0x22u8; 32];
    let rho = [0x33u8; 32];
    let psi = [0x44u8; 32];
    let rcm = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);
    let cm = [0x49u8; 32];

    let mut tree = MerkleTree::new();
    tree.push(&recovery_leaf_data(&rho, &cm));
    let path = tree.path(0).expect("leaf exists");
    let pi = PublicInputs { anchor: tree.root(), rk: [0x55; 32], nf: [0x66; 32] };
    (pi, Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index: 0, path })
}

fn claim_json(pi: &PublicInputs) -> String {
    format!(
        "{{\n  \"anchor\": \"{}\",\n  \"rk\": \"{}\",\n  \"nf\": \"{}\"\n}}\n",
        hex_encode(&pi.anchor),
        hex_encode(&pi.rk),
        hex_encode(&pi.nf)
    )
}

fn witness_json(w: &Witness) -> String {
    let mut path = String::new();
    for (i, (sibling, right)) in w.path.iter().enumerate() {
        path.push_str(&format!(
            "    {{\"sibling\": \"{}\", \"right\": {}}}{}\n",
            hex_encode(sibling),
            right,
            if i + 1 == w.path.len() { "" } else { "," }
        ));
    }
    format!(
        "{{\n  \"rseed\": \"{}\",\n  \"g_d\": \"{}\",\n  \"pk_d\": \"{}\",\n  \"v\": {},\n  \
         \"rho\": \"{}\",\n  \"psi\": \"{}\",\n  \"rcm\": \"{}\",\n  \"cm\": \"{}\",\n  \
         \"index\": {},\n  \"path\": [\n{}\n  ]\n}}\n",
        hex_encode(&w.rseed),
        hex_encode(&w.g_d),
        hex_encode(&w.pk_d),
        w.v,
        hex_encode(&w.rho),
        hex_encode(&w.psi),
        hex_encode(&w.rcm),
        hex_encode(&w.cm),
        w.index,
        path
    )
}

fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(BIN).args(args).output().expect("spawn zip2005");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
    )
}

#[test]
fn vectors_accepts_the_committed_file() {
    let vectors = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/zip2005_vectors.json");
    let (code, stdout, stderr) = run(&["vectors", vectors.to_str().expect("utf-8 path")]);
    assert_eq!(code, 0, "stderr: {stderr}");

    let value = minijson::parse(&stdout).expect("valid JSON");
    assert_eq!(value.get("ok").and_then(minijson::Value::as_bool), Some(true));
    assert_eq!(value.usize_at("notes"), Some(3));
    assert!(value.usize_at("checks").unwrap_or(0) >= 25);
}

#[test]
fn statement_is_deterministic_and_matches_the_library() {
    let (pi, _) = fixture();
    let dir = scratch("statement");
    let claim = write(&dir, "claim.json", &claim_json(&pi));

    let (code, first, _) = run(&["statement", claim.to_str().unwrap()]);
    assert_eq!(code, 0);
    let (_, second, _) = run(&["statement", claim.to_str().unwrap()]);
    assert_eq!(first, second, "statement output must be deterministic");

    let value = minijson::parse(&first).expect("valid JSON");
    assert_eq!(
        value.str_at("statement_digest"),
        Some(hex_encode(&statement_digest(&pi)).as_str())
    );
    assert_eq!(value.usize_at("public_inputs_len"), Some(128));
}

#[test]
fn check_accepts_a_real_witness_and_reports_what_it_did_not_prove() {
    let (pi, w) = fixture();
    let dir = scratch("check-ok");
    let claim = write(&dir, "claim.json", &claim_json(&pi));
    let witness = write(&dir, "witness.json", &witness_json(&w));

    let (code, stdout, stderr) = run(&["check", claim.to_str().unwrap(), witness.to_str().unwrap()]);
    assert_eq!(code, 0, "stderr: {stderr}");

    let value = minijson::parse(&stdout).expect("valid JSON");
    assert_eq!(value.get("verified").and_then(minijson::Value::as_bool), Some(true));
    // The labels that keep this honest. If one of them disappears the help text and the
    // output disagree about what was actually checked.
    assert_eq!(value.str_at("proof_system"), Some("none"));
    assert_eq!(value.str_at("layer"), Some("H"));
    assert_eq!(
        value.str_at("witness_commitment"),
        Some(hex_encode(&witness_commitment(&w)).as_str())
    );
    assert_eq!(value.usize_at("witness_bytes"), Some(2354));
    let assumptions = value.get("assumptions").and_then(minijson::Value::as_array).expect("array");
    assert_eq!(assumptions.len(), 3);
}

#[test]
fn check_rejects_a_tampered_witness_with_exit_code_one() {
    let (pi, mut w) = fixture();
    w.v += 1; // inside `rcm`, so the first check must catch it
    let dir = scratch("check-bad");
    let claim = write(&dir, "claim.json", &claim_json(&pi));
    let witness = write(&dir, "witness.json", &witness_json(&w));

    let (code, stdout, stderr) = run(&["check", claim.to_str().unwrap(), witness.to_str().unwrap()]);
    assert_eq!(code, 1, "a rejected claim must not exit 0. stderr: {stderr}");
    let value = minijson::parse(&stdout).expect("valid JSON");
    assert_eq!(value.get("verified").and_then(minijson::Value::as_bool), Some(false));
    assert_eq!(value.str_at("error"), Some("RcmMismatch"));
}

#[test]
fn malformed_input_is_a_usage_error_not_a_verification_failure() {
    let dir = scratch("malformed");
    let bogus = write(&dir, "bogus.json", "{ this is not json");
    let (code, _, stderr) = run(&["check", bogus.to_str().unwrap(), bogus.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert!(stderr.contains("not valid JSON"), "stderr: {stderr}");

    let (code, _, stderr) = run(&["nonsense"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("unknown subcommand"), "stderr: {stderr}");

    let (code, stdout, _) = run(&["help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("native re-execution"), "help must not call this a proof");
}

#[test]
fn a_witness_with_a_truncated_path_is_rejected_by_the_library_not_the_parser() {
    // 31 siblings is still valid JSON; the rejection has to come from `check`. This is the
    // boundary between "your file is broken" (exit 2) and "your claim is false" (exit 1).
    let (pi, mut w) = fixture();
    w.path.pop();
    let dir = scratch("short-path");
    let claim = write(&dir, "claim.json", &claim_json(&pi));
    let witness = write(&dir, "witness.json", &witness_json(&w));

    let (code, stdout, _) = run(&["check", claim.to_str().unwrap(), witness.to_str().unwrap()]);
    assert_eq!(code, 1);
    let value = minijson::parse(&stdout).expect("valid JSON");
    assert_eq!(value.str_at("error"), Some("PathLength"));
}
