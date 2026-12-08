//! Known-answer output and cost measurement for the ZIP 2005 hash-only recovery layer.
//!
//! Run with `cargo run --offline --release --bin recover_kat`.
//!
//! The fixture is duplicated from the unit tests on purpose: the library should not export a
//! "make me a note" helper, because these are pattern bytes, not notes. Numbers printed here
//! are the ones quoted in `docs/CLAIMS.md`; if they change, that file must change too.

use std::hint::black_box;
use std::time::Instant;

use hcmtrail_circuit::blake2b512::hash_tagged;
use hcmtrail_circuit::merkle::MerkleTree;
use hcmtrail_circuit::recover::{check, PublicInputs, Witness};
use hcmtrail_circuit::zip2005::{derive_rcm, recovery_leaf_data, to_scalar_orchard, PRE_RCM_LEN};
use hcmtrail_circuit::merkle::DEPTH;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn synthetic(seed: u8, path: Vec<([u8; 64], bool)>, index: usize) -> Witness {
    let v = 1000 + u64::from(seed);
    let rseed = [seed; 32];
    let (g_d, pk_d, rho, psi) = ([0x11u8; 32], [0x22u8; 32], [0x33u8; 32], [0x44u8; 32]);
    let rcm = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);

    let mut cm_buf = [0u8; 40];
    cm_buf[..32].copy_from_slice(&[seed; 32]);
    cm_buf[32..].copy_from_slice(&v.to_le_bytes());
    let cm: [u8; 32] = hash_tagged(0x33, &cm_buf)[..32].try_into().unwrap();

    Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index, path }
}

fn main() {
    // --- known answers -------------------------------------------------------------
    let mut tree = MerkleTree::new();
    for seed in 1u8..=3 {
        let note = synthetic(seed, Vec::new(), 0);
        tree.push(&recovery_leaf_data(&note.rho, &note.cm));
    }
    let anchor = tree.root();
    println!("pre_rcm_len      = {PRE_RCM_LEN}");
    println!("root             = {}", hex(&anchor));
    println!("path_bytes       = {} ({} siblings x 64 + {} direction bits)", DEPTH * 64 + DEPTH / 8, DEPTH, DEPTH);

    let pi = PublicInputs { anchor, rk: [0x55; 32], nf: [0x66; 32] };
    for (index, seed) in (1u8..=3).enumerate() {
        let note = synthetic(seed, tree.path(index).expect("leaf"), index);
        let v = check(&pi, &note).expect("layer H accepts");
        println!(
            "note {seed}: rcm_scalar[0] = {:016x}, leaf = {}…, unchecked = {:?}",
            v.rcm_scalar[0],
            &hex(&v.leaf_data)[..16],
            v.unchecked_public_inputs()
        );
    }

    // --- cost ----------------------------------------------------------------------
    let rounds = 1000u32;
    let note = synthetic(2, tree.path(1).expect("leaf"), 1);

    let t = Instant::now();
    for _ in 0..rounds {
        black_box(derive_rcm(&note.rseed, &note.g_d, &note.pk_d, note.v, &note.rho, &note.psi));
    }
    let rcm_us = t.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);

    let t = Instant::now();
    for _ in 0..rounds {
        black_box(to_scalar_orchard(&note.rcm));
    }
    let scalar_us = t.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);

    let t = Instant::now();
    for _ in 0..rounds {
        black_box(check(&pi, &note).expect("layer H accepts"));
    }
    let check_us = t.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);

    println!("derive_rcm      = {rcm_us:.2} us/op");
    println!("to_scalar       = {scalar_us:.2} us/op");
    println!("check (layer H) = {check_us:.2} us/op  ({rounds} rounds)");
    println!("machine         = {} {}", std::env::consts::OS, std::env::consts::ARCH);
}
