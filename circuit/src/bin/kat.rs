//! Known-answer test runner and measurement harness.
//!
//! Everything printed here is computed, not estimated: digests a reviewer can check against
//! RFC 7693, the tower invariants, the soundness arithmetic of the query profile, and the real
//! byte size and wall-clock cost of a FRI proof at several domain sizes.

use std::time::Instant;

use hcmtrail_circuit::fri::{self, answer, deduped_size, encoded_size, MIN_QUERIES};
use hcmtrail_circuit::{
    blake2b512, merkle::MerkleTree, Fp, Fp2, Fp4, Fp8, ReleaseGate, PROTOCOL_LABEL,
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fri_row(n: usize) {
    let omega = fri::omega_of_order(n);
    let deg = n / 8;
    // Deterministic pseudo-random coefficients: no RNG dependency, reproducible output.
    let conv = |i: usize, salt: u64| {
        let x = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ salt;
        Fp2::new(x.rotate_left(17) % 7 + 1, x.rotate_left(31) % 11 + 2)
    };
    let coeffs: Vec<Fp8> = (0..deg)
        .map(|i| {
            Fp8::from_fp4(Fp4 {
                c0: conv(i, 0x1234_5678),
                c1: conv(i, 0x9abc_def0),
            })
        })
        .collect();
    let evals: Vec<Fp8> = (0..n)
        .map(|i| fri::evaluate(&coeffs, omega.pow_u64(i as u64)))
        .collect();

    let t0 = Instant::now();
    let pd = match fri::prove(&evals, b"kat/fri", MIN_QUERIES) {
        Ok(pd) => pd,
        Err(e) => {
            println!("{n:>6}  prove failed: {e:?}");
            return;
        }
    };
    let prove_ms = t0.elapsed();

    let t1 = Instant::now();
    let answers: Vec<Vec<fri::Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
    let answer_us = t1.elapsed();

    let t2 = Instant::now();
    let ok = fri::verify(&pd.proof, b"kat/fri", &answers).is_ok();
    let verify_ms = t2.elapsed();

    let size = encoded_size(&pd.proof, &answers);
    println!(
        "{n:>6}  deg {deg:>5}  rounds {:>2}  {:>8} B  {:>6} B/query  prove {:>7.1} ms  answer {:>6.1} ms  verify {:>6.1} ms  {}",
        pd.proof.rounds.len(),
        size,
        size / answers.len(),
        prove_ms.as_secs_f64() * 1e3,
        answer_us.as_secs_f64() * 1e3,
        verify_ms.as_secs_f64() * 1e3,
        if ok { "ok" } else { "REJECTED" },
    );
}


/// Proof size depends only on the shape (n, rounds, queries), not on the polynomial. A constant
/// word is a degree-0 word, so it proves honestly at any n without the O(n·d) cost of building a
/// high-degree one — this is how the table reaches trace sizes that matter for the real circuit.
fn fri_row_shape_only(n: usize) {
    let evals = vec![Fp8::from(Fp::new(7)); n];
    let pd = match fri::prove(&evals, b"kat/fri", MIN_QUERIES) {
        Ok(pd) => pd,
        Err(e) => {
            println!("{n:>6}  prove failed: {e:?}");
            return;
        }
    };
    let answers: Vec<Vec<fri::Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
    let size = encoded_size(&pd.proof, &answers);
    let ok = fri::verify(&pd.proof, b"kat/fri", &answers).is_ok();
    let dedup = deduped_size(&pd.proof, &answers);
    println!(
        "{n:>6}  (constant word)      rounds {:>2}  {:>9} B  dedup {:>9} B ({:.0}%)  {:>6} B/query  {}",
        pd.proof.rounds.len(),
        size,
        dedup,
        100.0 * dedup as f64 / size as f64,
        size / answers.len(),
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

    println!("--- FRI measured (Fp8, BLAKE2b-512 leaves and nodes, 86 queries) ---");
    for n in [512usize, 1024, 2048, 4096] {
        fri_row(n);
    }
    for n in [16384usize, 65536, 262144] {
        fri_row_shape_only(n);
    }
}
