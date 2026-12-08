//! Known-answer test runner: prints digests a reviewer can check by hand against
//! RFC 7693 and against the Solidity side of the repo.

use hcmtrail_circuit::{blake2b512, merkle::MerkleTree, Fp, Fp2, ReleaseGate, PROTOCOL_LABEL};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() {
    println!("protocol label      : {}", String::from_utf8_lossy(PROTOCOL_LABEL));
    println!("blake2b512(\"abc\")   : {}", hex(&blake2b512(b"abc")));
    println!("blake2b512(\"\")      : {}", hex(&blake2b512(b"")));

    let mut tree = MerkleTree::new();
    for i in 0..4u8 {
        tree.push(&[i]);
    }
    println!("merkle root (4)     : {}", hex(&tree.root()));
    println!("merkle depth        : {}", hcmtrail_circuit::DEPTH);

    let a = Fp(3).inverse();
    println!("3^-1 in Goldilocks  : {} (ok={:?})", a.0, a.mul(Fp(3)) == Fp::ONE);
    let z = Fp2::new(3, 5);
    println!("fp2 inverse ok      : {}", z.mul(z.inverse()) == Fp2::ONE);

    println!("--- release gate (queries x log2(1/rate), field bits) ---");
    for (q, rate_log, bits, note) in [
        (19u32, 3u32, 64u32, "today: Goldilocks, 19 queries"),
        (19, 3, 512, "Fp8 field, same 19 queries"),
        (86, 3, 512, "Fp8, 86 queries (target profile)"),
        (86, 3, 256, "Fp4, 86 queries"),
    ] {
        println!(
            "{q:>3} queries, rate 1/{:<4} field {:>3} bit -> classical {:>3} bit, quantum {:>3} bit : {}  [{}]",
            1u32 << rate_log,
            bits,
            ReleaseGate::fri_bits(q, rate_log, bits),
            ReleaseGate::fri_bits(q, rate_log, bits) / 2,
            if ReleaseGate::is_releasable(q, rate_log, bits) { "PASS" } else { "blocked" },
            note
        );
    }
}
