//! Runs the verifier inside `wasm32` and diffs every output byte against the native binary.
//!
//! This test is a *skip* rather than a failure when the wasm artifact or Node.js is absent,
//! because `cargo test` must not depend on having built a second target. The skip is loud — it
//! prints why — and `docs/ZIP2005-TESTS.md` says which command produces the prerequisite:
//!
//! ```text
//! cargo build --release --target wasm32-unknown-unknown
//! cargo test --offline --test wasm_parity -- --nocapture
//! ```
//!
//! The value of this test over the harness alone: it fails in CI-shaped runs, where someone
//! would otherwise never invoke `node tools/wasm_parity.mjs` at all.

use std::path::PathBuf;
use std::process::Command;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn skip(reason: &str) {
    // Loud on purpose: a silent skip is how a test suite lies about its coverage.
    println!("wasm_parity: SKIPPED — {reason}");
}

#[test]
fn wasm_and_native_agree_on_every_byte() {
    let wasm = manifest_dir().join("target/wasm32-unknown-unknown/release/hcmtrail_circuit.wasm");
    if !wasm.exists() {
        skip(&format!(
            "{} not found; build it with `cargo build --release --target wasm32-unknown-unknown`",
            wasm.display()
        ));
        return;
    }
    let node = Command::new("node").arg("--version").output();
    let Ok(node) = node else {
        skip("node is not on PATH");
        return;
    };
    if !node.status.success() {
        skip("`node --version` failed");
        return;
    }

    let harness = manifest_dir().join("tools/wasm_parity.mjs");
    let vectors = manifest_dir().join("tests/zip2005_vectors.json");
    let bin = env!("CARGO_BIN_EXE_zip2005");

    let output = Command::new("node")
        .arg(&harness)
        .arg("--wasm")
        .arg(&wasm)
        .arg("--bin")
        .arg(bin)
        .arg("--vectors")
        .arg(&vectors)
        .arg("--rounds")
        .arg("50")
        .output()
        .expect("run the wasm parity harness");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "wasm parity failed\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    );
    assert!(
        stdout.contains("comparisons matched"),
        "harness did not report a comparison total:\n{stdout}"
    );
    println!("wasm_parity: RAN\n{stdout}");
}
