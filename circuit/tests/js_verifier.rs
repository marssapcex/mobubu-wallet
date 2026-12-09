//! Cross-implementation test: the Rust implementation against the JavaScript verifier.
//!
//! `tools/js_verifier.mjs` is a second implementation of the whole hash-only layer, written from
//! the spec text rather than from `src/`. It re-derives `pre_rcm`, `rcm`, `ToScalar_Orchard`,
//! the recovery leaf, the depth-32 tree, the path fold, the statement digest and the witness
//! commitment, then compares all of it against `tests/zip2005_vectors.json` and against this
//! crate's own binary on a freshly generated fixture.
//!
//! It caught two things that no Rust-only test could: `node:crypto` silently ignores the
//! `personalization` option for BLAKE2b-512 (so the harness carries its own BLAKE2b, pinned to
//! `hashlib` by `tools/blake2b_kat.json`), and the doc comments here used to write the domain
//! tags as if they were prepended to the message when they are in fact in the parameter block.
//!
//! The test skips itself, loudly, when `node` is not on `PATH` — a cross-implementation check
//! that silently passes without the second implementation would be worse than not having one.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_zip2005");
const NODE: &str = "node";

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn node_present() -> bool {
    Command::new(NODE)
        .arg("--version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn scratch() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("js-verifier");
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

#[test]
fn the_javascript_verifier_agrees_with_this_crate() {
    if !node_present() {
        eprintln!("js_verifier: SKIPPED — `node` is not on PATH");
        return;
    }
    let root = crate_root();
    assert!(
        root.join("tools/js_verifier.mjs").is_file(),
        "the harness is missing from {}",
        root.display()
    );

    // Generate the fixture with the same binary the harness will then cross-check.
    let dir = scratch();
    let fixture = Command::new(BIN)
        .arg("fixture")
        .arg(&dir)
        .output()
        .expect("run zip2005 fixture");
    assert!(
        fixture.status.success(),
        "fixture failed: {}",
        String::from_utf8_lossy(&fixture.stderr)
    );

    let run = Command::new(NODE)
        .arg(root.join("tools/js_verifier.mjs"))
        .arg("--vectors")
        .arg(root.join("tests/zip2005_vectors.json"))
        .arg("--bin")
        .arg(BIN)
        .arg("--fixture")
        .arg(&dir)
        .output()
        .expect("run js_verifier.mjs");

    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    eprintln!("{stdout}{stderr}");

    assert!(run.status.success(), "js_verifier disagreed (see output above)");
    assert!(
        stdout.contains("comparisons matched"),
        "the harness did not report a comparison count: {stdout}"
    );
    assert!(!stdout.contains("FAIL"), "a comparison failed: {stdout}");
    assert!(
        !stdout.contains("0/0"),
        "the harness compared nothing, which is a pass only in the arithmetic sense"
    );
}
