//! Known-answer test runner and measurement harness.
//!
//! Everything printed here is computed, not estimated: digests a reviewer can check against
//! RFC 7693, the tower invariants, the soundness arithmetic of the query profile, and the real
//! byte size and wall-clock cost of a FRI proof at several domain sizes.

use std::time::Instant;

use hcmtrail_circuit::fri::{self, answer, batched_size, encoded_size};
use hcmtrail_circuit::{
    blake2b512, merkle::MerkleTree, Fp, Fp2, Fp4, Fp8, ReleaseGate, PROTOCOL_LABEL,
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fri_row(n: usize, params: &fri::Params) {
    let evals = vec![Fp8::from(Fp::new(7)); n];
    let t0 = Instant::now();
    let pd = match fri::prove(&evals, b"kat/fri", params) {
        Ok(pd) => pd,
        Err(e) => {
            println!("{n:>6}  prove failed: {e:?}");
            return;
        }
    };
    let prove_ms = t0.elapsed();
    let answers: Vec<Vec<fri::Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
    let t1 = Instant::now();
    let ok = fri::verify(&pd.proof, b"kat/fri", &answers).is_ok();
    let verify_ms = t1.elapsed();

    println!(
        "{n:>6}  blowup 2^{}  q={:>3}  grind {:>2} -> {:>3}/{:>3} bit  rounds {:>2}  per-query {:>9} B  batched {:>9} B  prove {:>6.1} ms  verify {:>5.1} ms  {}  {}",
        params.blowup_log2,
        params.queries,
        params.grinding_bits,
        params.classical_bits(),
        params.quantum_bits(),
        pd.proof.rounds.len(),
        encoded_size(&pd.proof, &answers),
        batched_size(&pd, &answers),
        prove_ms.as_secs_f64() * 1e3,
        verify_ms.as_secs_f64() * 1e3,
        if params.is_releasable() { "gate PASS" } else { "gate FAIL" },
        if ok { "ok" } else { "REJECTED" },
    );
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

    println!("--- tower ---");
    let u = Fp4::nonresidue();
    println!(
        "Fp4 non-residue U   : {} + {}x  (non-square, checked in fp8::tests)",
        u.re.0, u.im.0
    );
    let y = Fp4 { c0: Fp2::ZERO, c1: Fp2::ONE };
    println!("y² = U             : {}", y.mul(y) == Fp4::from_fp2(u));
    let zz = Fp8 { c0: Fp4::ZERO, c1: Fp4::ONE };
    println!("z² = y             : {}", zz.mul(zz) == Fp8::from_fp4(y));
    let w = Fp8::from(Fp::new(123_456_789));
    println!("Fp8 inverse ok      : {}", w.mul(w.inverse()) == Fp8::ONE);

    println!("--- release gate (queries x log2(1/rate), field bits) ---");
    for (q, rate_log, grinding, bits, note) in [
        (19u32, 3u32, 0u32, 64u32, "old: Goldilocks, 19 queries"),
        (19, 3, 0, 512, "Fp8 field, same 19 queries"),
        (86, 3, 0, 512, "blowup 8, 86 queries, no grinding"),
        (48, 5, 18, 512, "PROFILE: blowup 32, 48 queries, 18-bit grind"),
        (48, 5, 0, 512, "blowup 32, 48 queries, no grinding"),
        (86, 3, 0, 256, "Fp4, 86 queries"),
    ] {
        println!(
            "{q:>3} queries, rate 1/{:<4} grind {:>2} field {:>3} bit -> classical {:>3}, quantum {:>3} : {}  [{}]",
            1u32 << rate_log,
            grinding,
            bits,
            ReleaseGate::fri_bits(q, rate_log, grinding, bits),
            ReleaseGate::fri_bits(q, rate_log, grinding, bits) / 2,
            if ReleaseGate::is_releasable(q, rate_log, grinding, bits) { "PASS" } else { "blocked" },
            note
        );
    }

    println!("--- FRI profiles at n = 2^16 (constant word: size depends only on shape) ---");
    let profiles = [
        fri::Params { blowup_log2: 3, queries: 86, grinding_bits: 0 },
        fri::Params { blowup_log2: 3, queries: 80, grinding_bits: 18 },
        fri::Params { blowup_log2: 4, queries: 64, grinding_bits: 0 },
        fri::Params { blowup_log2: 4, queries: 60, grinding_bits: 18 },
        fri::Params { blowup_log2: 5, queries: 52, grinding_bits: 0 },
        fri::Params { blowup_log2: 5, queries: 48, grinding_bits: 18 },
        fri::Params { blowup_log2: 3, queries: 43, grinding_bits: 0 },
    ];
    for p in profiles {
        fri_row(65536, &p);
    }

    println!("--- smaller domains for the chosen profile ---");
    for n in [512usize, 4096, 16384] {
        fri_row(n, &fri::Params::PROFILE);
    }
}
