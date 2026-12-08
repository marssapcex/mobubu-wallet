//! FRI low-degree proof over Fp8, committed with BLAKE2b-512 Merkle trees.
//!
//! One proof, one codeword, no batching:
//!
//!   * the prover commits `f₀`, the evaluation of a polynomial of degree < d = n/8 over the
//!     multiplicative subgroup of order n (blowup 2³);
//!   * round r folds `f(x) = g(x²) + x·h(x²)` into `g + β_r·h`, with
//!     `g(ωⁱ) = (f[i] + f[i+n/2])/2` and `h(ωⁱ) = (f[i] − f[i+n/2])/(2ωⁱ)`;
//!   * folding stops when the domain has shrunk to 8 = the blowup, which is exactly the point
//!     where the promised degree bound has decayed to 1. The last layer must therefore be the
//!     **constant** polynomial and the prover ships that single Fp8. A word of degree ≥ n/8
//!     cannot produce a constant last layer — this is the check that makes the low-degree test
//!     bite, and the reason an earlier draft that shipped 8 coefficients accepted a degree-20
//!     word: folding is honest all the way down and *any* 8 values interpolate to something;
//!   * a query opens both halves of every round, recomputes the fold, carries the value down
//!     the rounds, and finally compares it with the constant.
//!
//! Soundness (the part that is easy to get wrong): every query is worth log2(blowup) = 3 bits
//! against a committed word that is far from the code, so q queries give 3q bits, capped by
//! the field. `ReleaseGate::fri_bits` is the arithmetic of that cap and `MIN_QUERIES` is the
//! 86 from the PQ profile. A proof with fewer queries than that is rejected before any hash is
//! recomputed — otherwise a prover could simply send zero queries and be accepted, which was a
//! real hole in the first draft.
//!
//! Every hash here is BLAKE2b-512. There is no algebraic hash and no Poseidon, which keeps the
//! verifier's primitive set identical to the rest of the system (hash + field) and means the
//! Solidity verifier needs only what it already has: a field and a hash.

use crate::blake2b512::{hash_tagged, OUT_LEN};
use crate::field::{Fp, P};
use crate::fp8::Fp8;
use crate::transcript::Transcript;

pub const TAG_FRI_LEAF: u8 = 0x20;
pub const TAG_FRI_NODE: u8 = 0x21;
/// log2(domain / degree): 8 evaluations per coefficient.
pub const BLOWUP_LOG2: u32 = 3;
/// Domain size at which folding stops; equals the blowup, so the final bound is degree < 1.
pub const FINAL_LEN: usize = 1 << BLOWUP_LOG2;
/// 3 bits per query × 86 = 258 classical / 129 quantum bits at a 512-bit field.
pub const MIN_QUERIES: usize = 86;
/// Serialised size of one Fp8 element.
pub const FIELD_BYTES: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum FriError {
    NotPowerOfTwo,
    TooShort,
    BadShape,
    BadOpening,
    QueryMismatch,
    FinalMismatch,
    /// The last layer was not constant: the committed word was not of the promised degree.
    DegreeExceeded,
    /// Fewer queries than the profile allows.
    TooFewQueries,
}

fn leaf_hash(v: &Fp8) -> [u8; OUT_LEN] {
    hash_tagged(TAG_FRI_LEAF, &v.to_bytes())
}

fn node_hash(a: &[u8; OUT_LEN], b: &[u8; OUT_LEN]) -> [u8; OUT_LEN] {
    let mut buf = [0u8; OUT_LEN * 2];
    buf[..OUT_LEN].copy_from_slice(a);
    buf[OUT_LEN..].copy_from_slice(b);
    hash_tagged(TAG_FRI_NODE, &buf)
}

/// Plain binary Merkle tree over a codeword.
#[derive(Clone, Debug)]
pub struct Commitment {
    pub root: [u8; OUT_LEN],
    layers: Vec<Vec<[u8; OUT_LEN]>>,
}

impl Commitment {
    pub fn build(values: &[Fp8]) -> Result<Self, FriError> {
        if values.is_empty() || !values.len().is_power_of_two() {
            return Err(FriError::NotPowerOfTwo);
        }
        let mut layers = vec![values.iter().map(leaf_hash).collect::<Vec<_>>()];
        while layers.last().unwrap().len() > 1 {
            let cur = layers.last().unwrap().clone();
            let mut next = Vec::with_capacity(cur.len() / 2);
            for pair in cur.chunks_exact(2) {
                next.push(node_hash(&pair[0], &pair[1]));
            }
            layers.push(next);
        }
        let root = layers.last().unwrap()[0];
        Ok(Self { root, layers })
    }

    /// Sibling hashes from the leaf up to (but not including) the root.
    pub fn open(&self, mut index: usize) -> Vec<[u8; OUT_LEN]> {
        let mut out = Vec::with_capacity(self.layers.len().saturating_sub(1));
        for layer in &self.layers[..self.layers.len() - 1] {
            out.push(layer[index ^ 1]);
            index /= 2;
        }
        out
    }

    /// Recompute a root from one leaf and its siblings. The opening length sets the depth, so a
    /// truncated opening yields a root at the wrong height and cannot collide with the real one.
    pub fn verify(opening: &[[u8; OUT_LEN]], mut index: usize, value: &Fp8) -> [u8; OUT_LEN] {
        let mut node = leaf_hash(value);
        for sibling in opening {
            node = if index & 1 == 1 {
                node_hash(sibling, &node)
            } else {
                node_hash(&node, sibling)
            };
            index /= 2;
        }
        node
    }
}

/// The 2^32-th root of unity, pinned. The search below is the proof that it exists and is where
/// this literal came from; the Solidity verifier will carry the literal, because searching
/// on-chain for a root of unity is a very expensive way to obtain a constant.
pub const ROOT_OF_UNITY_2_32: Fp = Fp(1_753_635_133_440_165_772);

/// Search for a generator's 2^32-th power: p − 1 = 2^32 · 3 · 5 · 17 · 257 · 65537.
pub fn root_of_unity_2_32_search() -> Fp {
    let cofactor = (P - 1) >> 32;
    let minus_one = Fp(P.wrapping_sub(1));
    let mut candidate = Fp::new(3);
    loop {
        let w = candidate.pow(cofactor);
        if w.pow(1 << 31) == minus_one {
            return w;
        }
        candidate = candidate.add(Fp::ONE);
    }
}

/// ω of order `n` (n a power of two, ≤ 2^32).
pub fn omega_of_order(n: usize) -> Fp8 {
    // Compare in u64: `1usize << 32` is a compile error on wasm32, where usize is 32 bits.
    assert!(n.is_power_of_two() && (n as u64) <= (1u64 << 32));
    let mut w = Fp8::from(ROOT_OF_UNITY_2_32);
    let steps = 32 - n.trailing_zeros() as usize;
    for _ in 0..steps {
        w = w.square();
    }
    w
}

pub fn dft(values: &[Fp8], omega: Fp8) -> Vec<Fp8> {
    let n = values.len();
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let step = omega.pow_u64(k as u64);
        let mut acc = Fp8::ZERO;
        let mut w = Fp8::ONE;
        for v in values {
            acc = acc.add(v.mul(w));
            w = w.mul(step);
        }
        out.push(acc);
    }
    out
}

/// Values → coefficients over the subgroup generated by `omega`.
pub fn interpolate(values: &[Fp8], omega: Fp8) -> Vec<Fp8> {
    let n = values.len();
    let mut coeffs = dft(values, omega.inverse());
    let n_inv = Fp8::from(Fp::new(n as u64).inverse());
    for c in coeffs.iter_mut() {
        *c = c.mul(n_inv);
    }
    coeffs
}

/// Horner.
pub fn evaluate(coeffs: &[Fp8], x: Fp8) -> Fp8 {
    let mut acc = Fp8::ZERO;
    for c in coeffs.iter().rev() {
        acc = acc.mul(x).add(*c);
    }
    acc
}

/// One committed round. The proof carries the length and the root only; the tree itself stays
/// with the prover, so `Proof` is exactly what goes over the wire.
#[derive(Clone, Debug)]
pub struct Round {
    pub len: usize,
}

#[derive(Clone, Debug)]
pub struct Proof {
    pub rounds: Vec<Round>,
    pub roots: Vec<[u8; OUT_LEN]>,
    /// The constant the last layer must equal. One Fp8, not FINAL_LEN of them: with blowup 8
    /// and log2(n/8) folds the remaining degree bound is exactly 1.
    pub final_value: Fp8,
    pub queries: Vec<u64>,
    pub n: usize,
}

/// Values revealed for one query, one per round.
#[derive(Clone, Debug)]
pub struct Step {
    pub index: usize,
    pub value: Fp8,
    pub value_opening: Vec<[u8; OUT_LEN]>,
    pub sibling: Fp8,
    pub sibling_opening: Vec<[u8; OUT_LEN]>,
}

pub struct ProverData {
    pub proof: Proof,
    pub codewords: Vec<Vec<Fp8>>,
    pub commitments: Vec<Commitment>,
}

fn fold(codeword: &[Fp8], beta: Fp8, omega: Fp8) -> Vec<Fp8> {
    let half = codeword.len() / 2;
    let two_inv = Fp8::from(Fp::new(2).inverse());
    let mut out = Vec::with_capacity(half);
    for i in 0..half {
        let even = codeword[i].add(codeword[i + half]).mul(two_inv);
        let odd = codeword[i]
            .sub(codeword[i + half])
            .mul(two_inv)
            .mul(omega.pow_u64(i as u64).inverse());
        out.push(even.add(beta.mul(odd)));
    }
    out
}

/// Bind the shape before any root so that a proof cannot be replayed at another size.
fn shape_tag(tr: &mut Transcript, n: usize) {
    tr.absorb(b"fri/shape", &(n as u64).to_le_bytes());
}

pub fn prove(evals: &[Fp8], label: &[u8], queries: usize) -> Result<ProverData, FriError> {
    let n = evals.len();
    if !n.is_power_of_two() {
        return Err(FriError::NotPowerOfTwo);
    }
    if n < FINAL_LEN * 2 {
        return Err(FriError::TooShort);
    }
    if queries < MIN_QUERIES {
        return Err(FriError::TooFewQueries);
    }

    let mut tr = Transcript::new(label);
    shape_tag(&mut tr, n);

    let mut codewords: Vec<Vec<Fp8>> = Vec::new();
    let mut commitments: Vec<Commitment> = Vec::new();
    let mut rounds: Vec<Round> = Vec::new();
    let mut roots: Vec<[u8; OUT_LEN]> = Vec::new();

    let mut current = evals.to_vec();
    let mut omega = omega_of_order(n);

    while current.len() > FINAL_LEN {
        let c = Commitment::build(&current)?;
        tr.absorb(b"fri/root", &c.root);
        roots.push(c.root);
        codewords.push(current.clone());
        commitments.push(c);
        rounds.push(Round { len: current.len() });

        let beta = Fp8::from(tr.challenge_fp(b"fri/beta"));
        current = fold(&current, beta, omega);
        omega = omega.square();
    }

    // Blowup is 8 and we folded log2(n/8) times, so the last layer's degree bound is 1: every
    // value in it must be the same constant. This is the check that rejects a word of degree
    // ≥ n/8; without it a degree-20 word sails through, because folding is honest all the way
    // down and any 8 values interpolate to some polynomial.
    let first = current.first().copied().ok_or(FriError::TooShort)?;
    if current.iter().any(|v| *v != first) {
        return Err(FriError::DegreeExceeded);
    }
    let final_value = first;
    tr.absorb(b"fri/final", &final_value.to_bytes());
    let idxs = tr.challenge_indexes(b"fri/queries", queries, n as u64);

    Ok(ProverData {
        proof: Proof {
            rounds,
            roots,
            final_value,
            queries: idxs,
            n,
        },
        codewords,
        commitments,
    })
}

/// All the data one query needs: both halves of every round.
pub fn answer(pd: &ProverData, query: u64) -> Vec<Step> {
    let mut out = Vec::with_capacity(pd.proof.rounds.len());
    let mut index = query as usize;
    for (r, round) in pd.proof.rounds.iter().enumerate() {
        let half = round.len / 2;
        let sib = if index < half { index + half } else { index - half };
        let cw = &pd.codewords[r];
        out.push(Step {
            index,
            value: cw[index],
            value_opening: pd.commitments[r].open(index),
            sibling: cw[sib],
            sibling_opening: pd.commitments[r].open(sib),
        });
        index %= half;
    }
    out
}

/// Replay the prover's transcript: same shape tag, same roots in the same order, the same beta
/// challenge between each pair of roots, then the final constant. Returns the betas and the
/// query positions, which must come out of *one* pass — absorbing the roots without the
/// intervening challenges yields a different transcript and therefore different indices, which
/// is exactly the bug an earlier draft had (it surfaced as `QueryMismatch` on honest proofs).
fn replay(proof: &Proof, label: &[u8]) -> (Vec<Fp8>, Vec<u64>) {
    let mut tr = Transcript::new(label);
    shape_tag(&mut tr, proof.n);
    let mut betas = Vec::with_capacity(proof.rounds.len());
    for r in 0..proof.rounds.len() {
        tr.absorb(b"fri/root", &proof.roots[r]);
        betas.push(Fp8::from(tr.challenge_fp(b"fri/beta")));
    }
    tr.absorb(b"fri/final", &proof.final_value.to_bytes());
    let idxs = tr.challenge_indexes(b"fri/queries", proof.queries.len(), proof.n as u64);
    (betas, idxs)
}

pub fn verify(proof: &Proof, label: &[u8], answers: &[Vec<Step>]) -> Result<(), FriError> {
    let n = proof.n;
    if !n.is_power_of_two() {
        return Err(FriError::NotPowerOfTwo);
    }
    if n < FINAL_LEN * 2 {
        return Err(FriError::TooShort);
    }
    if proof.queries.len() < MIN_QUERIES {
        return Err(FriError::TooFewQueries);
    }
    if answers.len() != proof.queries.len() {
        return Err(FriError::QueryMismatch);
    }
    if proof.queries.iter().any(|q| *q >= n as u64) {
        return Err(FriError::BadShape);
    }

    // Shape: the committed lengths must be n, n/2, …, FINAL_LEN·2, and there must be exactly
    // log2(n/FINAL_LEN) of them.
    let expected_rounds = n.trailing_zeros() as usize - BLOWUP_LOG2 as usize;
    if proof.rounds.len() != expected_rounds || proof.roots.len() != proof.rounds.len() {
        return Err(FriError::BadShape);
    }
    let mut len = n;
    for round in &proof.rounds {
        if round.len != len {
            return Err(FriError::BadShape);
        }
        len /= 2;
    }
    if len != FINAL_LEN {
        return Err(FriError::BadShape);
    }

    // Queries must be exactly the ones the transcript produces.
    let (betas, idxs) = replay(proof, label);
    if idxs != proof.queries {
        return Err(FriError::QueryMismatch);
    }

    let two_inv = Fp8::from(Fp::new(2).inverse());

    // One ω per round, computed once. Deriving them inside the query loop (as the first draft
    // did) repeats the 2^32-root search 86 times and dominates verification time — on-chain it
    // would be worse than the hashing it feeds.
    let mut omegas = Vec::with_capacity(proof.rounds.len());
    let mut omega = omega_of_order(n);
    for _ in &proof.rounds {
        omegas.push(omega);
        omega = omega.square();
    }

    for (q, &start) in proof.queries.iter().enumerate() {
        let steps = &answers[q];
        if steps.len() != proof.rounds.len() {
            return Err(FriError::BadShape);
        }
        let mut index = start as usize;
        let mut value: Option<Fp8> = None;

        for (r, round) in proof.rounds.iter().enumerate() {
            let step = &steps[r];
            if step.index != index {
                return Err(FriError::BadOpening);
            }
            let half = round.len / 2;
            let sibling_index = if index < half { index + half } else { index - half };

            if Commitment::verify(&step.value_opening, index, &step.value) != proof.roots[r] {
                return Err(FriError::BadOpening);
            }
            if Commitment::verify(&step.sibling_opening, sibling_index, &step.sibling)
                != proof.roots[r]
            {
                return Err(FriError::BadOpening);
            }

            // The two halves must be the ones the previous round produced: for r > 0 the
            // claimed value has to equal the value folded in round r−1.
            if let Some(v) = value {
                if v != step.value {
                    return Err(FriError::FinalMismatch);
                }
            }

            let x_inv = omegas[r].pow_u64(index as u64).inverse();
            let even = step.value.add(step.sibling).mul(two_inv);
            let odd = step.value.sub(step.sibling).mul(two_inv).mul(x_inv);
            let next = even.add(betas[r].mul(odd));

            index %= half;
            value = Some(next);
        }

        // Every query must fold down to the same constant, which is the whole degree bound.
        let folded = value.ok_or(FriError::BadShape)?;
        if folded != proof.final_value {
            return Err(FriError::FinalMismatch);
        }
    }

    Ok(())
}

/// Size of the proof as the verifier would receive it, in bytes: no tree layers, no codewords.
pub fn encoded_size(proof: &Proof, answers: &[Vec<Step>]) -> usize {
    let mut total = 8 + 8; // n, query count
    total += 8 * proof.rounds.len(); // round lengths
    total += OUT_LEN * proof.roots.len(); // commitments
    total += FIELD_BYTES; // final constant
    total += 8 * proof.queries.len(); // query positions
    for step in answers.iter().flatten() {
        total += FIELD_BYTES; // value
        total += FIELD_BYTES; // sibling
        total += OUT_LEN * step.value_opening.len();
        total += OUT_LEN * step.sibling_opening.len();
    }
    total
}

/// What the same proof would cost if the openings were deduplicated: per round, one leaf value
/// per distinct position (64 B) and one hash per distinct internal node (64 B), instead of one
/// full path per opened position. This is an *upper bound on the saving* — the verifier would
/// have to accept a set of (position, path) pairs rather than the per-query `Step` layout — so it
/// is reported next to the measured size, never instead of it.
pub fn deduped_size(proof: &Proof, answers: &[Vec<Step>]) -> usize {
    use std::collections::BTreeSet;
    let mut total = 8 + 8 + 8 * proof.rounds.len() + OUT_LEN * proof.roots.len() + FIELD_BYTES;
    total += 8 * proof.queries.len();
    for (r, round) in proof.rounds.iter().enumerate() {
        let depth = round.len.trailing_zeros() as usize;
        let mut leaves = BTreeSet::new();
        let mut nodes: BTreeSet<(usize, usize)> = BTreeSet::new();
        for steps in answers {
            let step = &steps[r];
            let half = round.len / 2;
            let sib = if step.index < half { step.index + half } else { step.index - half };
            for p in [step.index, sib] {
                leaves.insert(p);
                let mut idx = p;
                for level in 0..depth {
                    idx /= 2;
                    nodes.insert((level, idx));
                }
            }
        }
        total += FIELD_BYTES * leaves.len();
        total += OUT_LEN * nodes.len();
    }
    total
}

/// Convenience: prove and verify in one call, for tests and for the `kat` binary.
pub fn round_trip(evals: &[Fp8], label: &[u8], queries: usize) -> bool {
    match prove(evals, label, queries) {
        Ok(pd) => {
            let answers: Vec<Vec<Step>> =
                pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
            verify(&pd.proof, label, &answers).is_ok()
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        fn fp8(&mut self) -> Fp8 {
            Fp8::from_fp4(crate::fp8::Fp4 {
                c0: crate::field::Fp2::new(self.next() % P, self.next() % P),
                c1: crate::field::Fp2::new(self.next() % P, self.next() % P),
            })
        }
    }

    fn evals_of(coeffs: &[Fp8], n: usize) -> Vec<Fp8> {
        let omega = omega_of_order(n);
        (0..n)
            .map(|i| evaluate(coeffs, omega.pow_u64(i as u64)))
            .collect()
    }

    fn honest(n: usize, deg: usize, seed: u64) -> (ProverData, Vec<Vec<Step>>) {
        let mut rng = Rng(seed);
        let coeffs: Vec<Fp8> = (0..deg).map(|_| rng.fp8()).collect();
        let evals = evals_of(&coeffs, n);
        let pd = prove(&evals, b"fri/test", MIN_QUERIES).expect("honest prover");
        let answers: Vec<Vec<Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
        (pd, answers)
    }

    #[test]
    fn root_of_unity_has_order_2_32() {
        let w = ROOT_OF_UNITY_2_32;
        assert_eq!(w.pow(1 << 31), Fp(P - 1));
        assert_eq!(w.pow(1 << 32), Fp::ONE);
        // The pinned literal must be the value the search finds, or one of them is wrong.
        assert_eq!(root_of_unity_2_32_search(), w);
        // And ω for a small domain must have exactly that order.
        let omega = omega_of_order(16);
        assert_eq!(omega.pow_u64(16), Fp8::ONE);
        assert_ne!(omega.pow_u64(8), Fp8::ONE);
    }

    #[test]
    fn deduped_size_never_exceeds_the_per_query_layout() {
        let (pd, answers) = honest(64, 8, 0xbeef_0000_1234_5678);
        let full = encoded_size(&pd.proof, &answers);
        let dedup = deduped_size(&pd.proof, &answers);
        assert!(dedup <= full, "dedup {dedup} > full {full}");
        // At n = 64 with 86 queries over 64 positions every position is opened, so the dedup
        // layout is exact: 64 leaf values, 63 internal nodes, per round.
        println!("n=64: full {full} B, dedup {dedup} B");
    }

    #[test]
    fn dft_roundtrips() {
        let mut rng = Rng(0x1234_9876_5432_1abc);
        let n = 32;
        let coeffs: Vec<Fp8> = (0..n).map(|_| rng.fp8()).collect();
        let back = interpolate(&evals_of(&coeffs, n), omega_of_order(n));
        assert_eq!(back, coeffs);
    }

    #[test]
    fn merkle_openings_verify() {
        let mut rng = Rng(0xaa55_aa55_1234_4321);
        let values: Vec<Fp8> = (0..64).map(|_| rng.fp8()).collect();
        let c = Commitment::build(&values).unwrap();
        for i in 0..values.len() {
            assert_eq!(Commitment::verify(&c.open(i), i, &values[i]), c.root);
        }
        let wrong = values[5].add(Fp8::ONE);
        assert_ne!(Commitment::verify(&c.open(5), 5, &wrong), c.root);
    }

    #[test]
    fn commitment_root_binds_every_position() {
        let mut rng = Rng(0x5151_2626_3737_4848);
        let values: Vec<Fp8> = (0..64).map(|_| rng.fp8()).collect();
        let root = Commitment::build(&values).unwrap().root;
        for i in [0usize, 1, 7, 31, 62, 63] {
            let mut edited = values.clone();
            edited[i] = edited[i].add(Fp8::ONE);
            assert_ne!(
                Commitment::build(&edited).unwrap().root,
                root,
                "leaf {i} is not bound by the root"
            );
        }
        // Swapping two neighbours must also change the root (node hashing is ordered).
        let mut swapped = values.clone();
        swapped.swap(10, 11);
        assert_ne!(Commitment::build(&swapped).unwrap().root, root);
        // A short opening reaches a different height, so it never matches the root.
        let c = Commitment::build(&values).unwrap();
        let short = &c.open(3)[..3];
        assert_ne!(Commitment::verify(short, 3, &values[3]), root);
    }

    #[test]
    fn fold_matches_coefficient_fold() {
        let mut rng = Rng(0xfeed_0000_1111_2222);
        let n = 64;
        let d = n / 8;
        let coeffs: Vec<Fp8> = (0..d).map(|_| rng.fp8()).collect();
        let beta = Fp8::from(Fp(12345));
        let folded = fold(&evals_of(&coeffs, n), beta, omega_of_order(n));

        let mut expect = vec![Fp8::ZERO; d / 2 + 1];
        for (i, c) in coeffs.iter().enumerate() {
            if i % 2 == 0 {
                expect[i / 2] = expect[i / 2].add(*c);
            } else {
                expect[i / 2] = expect[i / 2].add(beta.mul(*c));
            }
        }
        assert_eq!(folded, evals_of(&expect, n / 2));
    }

    #[test]
    fn final_layer_is_constant_for_a_honest_word() {
        // Degree 7 at n = 64 folds to a constant in log2(64/8) = 3 rounds; degree 8 does not.
        let (pd, _) = honest(64, 64 / 8, 0x0bad_c0de_0bad_c0de);
        assert_eq!(pd.proof.rounds.len(), 3);
        // Committed layers are n, n/2, n/4 = 64, 32, 16; the last one (8) is not committed,
        // it is *derived*, and `prove` refuses to continue unless it is constant.
        assert_eq!(pd.codewords.len(), 3);
        assert_eq!(pd.codewords.last().unwrap().len(), FINAL_LEN * 2);

        let mut rng = Rng(0x1234_0000_9999_0001);
        let coeffs: Vec<Fp8> = (0..9).map(|_| rng.fp8()).collect();
        assert_eq!(
            prove(&evals_of(&coeffs, 64), b"fri/test", MIN_QUERIES).err(),
            Some(FriError::DegreeExceeded),
            "degree 8 at bound 8 must be rejected at prove time"
        );
    }

    #[test]
    fn honest_proof_verifies() {
        let (pd, answers) = honest(64, 64 / 8, 0x0bad_c0de_0bad_c0de);
        assert_eq!(verify(&pd.proof, b"fri/test", &answers), Ok(()));
    }

    #[test]
    fn honest_proof_verifies_at_a_larger_domain() {
        // n = 512, degree < 64, six folds down to the constant layer.
        let (pd, answers) = honest(512, 64, 0x5a5a_1111_2222_3333);
        assert_eq!(pd.proof.rounds.len(), 6);
        assert_eq!(verify(&pd.proof, b"fri/test", &answers), Ok(()));
    }

    #[test]
    fn degree_violation_is_rejected() {
        let mut rng = Rng(0x5eed_1234_5eed_1234);
        let n = 64;
        // Degree 20 when only 8 are promised: the low-degree test must catch it.
        let coeffs: Vec<Fp8> = (0..21).map(|_| rng.fp8()).collect();
        let evals = evals_of(&coeffs, n);
        assert_eq!(
            prove(&evals, b"fri/test", MIN_QUERIES).err(),
            Some(FriError::DegreeExceeded)
        );
        assert!(!round_trip(&evals, b"fri/test", MIN_QUERIES));
    }

    #[test]
    fn tampered_leaf_is_rejected() {
        let (mut pd, _) = honest(64, 8, 0x1111_2222_3333_4444);
        let q = pd.proof.queries[0] as usize;
        pd.codewords[0][q] = pd.codewords[0][q].add(Fp8::ONE);
        let answers: Vec<Vec<Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadOpening)
        );
    }

    #[test]
    fn tampered_sibling_is_rejected() {
        let (mut pd, _) = honest(64, 8, 0x2222_1111_4444_3333);
        let q = pd.proof.queries[0] as usize;
        let half = pd.proof.rounds[0].len / 2;
        let sib = if q < half { q + half } else { q - half };
        pd.codewords[0][sib] = pd.codewords[0][sib].add(Fp8::ONE);
        let answers: Vec<Vec<Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadOpening)
        );
    }

    #[test]
    fn swapped_step_index_is_rejected() {
        let (pd, mut answers) = honest(64, 8, 0x7777_8888_9999_aaaa);
        answers[1][0].index = (answers[1][0].index + 1) % 64;
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadOpening)
        );
    }

    #[test]
    fn tampered_final_constant_is_rejected() {
        let (mut pd, answers) = honest(64, 8, 0x9999_8888_7777_6666);
        pd.proof.final_value = pd.proof.final_value.add(Fp8::ONE);
        assert!(verify(&pd.proof, b"fri/test", &answers).is_err());
    }

    #[test]
    fn dropped_query_is_rejected() {
        let (pd, answers) = honest(64, 8, 0x2222_3333_4444_5555);
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers[..MIN_QUERIES - 1]),
            Err(FriError::QueryMismatch)
        );
    }

    #[test]
    fn zero_queries_are_rejected() {
        // The hole this closes: with q = 0 the transcript produces no positions, so an empty
        // answer set would satisfy every check vacuously.
        let (mut pd, _) = honest(64, 8, 0x3333_4444_5555_6666);
        pd.proof.queries.clear();
        assert_eq!(
            verify(&pd.proof, b"fri/test", &[]),
            Err(FriError::TooFewQueries)
        );
        let mut rng = Rng(0x0000_1111_2222_3333);
        let coeffs: Vec<Fp8> = (0..8).map(|_| rng.fp8()).collect();
        assert_eq!(
            prove(&evals_of(&coeffs, 64), b"fri/test", 0).err(),
            Some(FriError::TooFewQueries)
        );
    }

    #[test]
    fn shape_replay_is_rejected() {
        let (mut pd, answers) = honest(64, 8, 0x4444_5555_6666_7777);
        pd.proof.n = 128;
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadShape)
        );

        let (mut pd, answers) = honest(64, 8, 0x4444_5555_6666_7777);
        pd.proof.rounds.push(Round { len: FINAL_LEN });
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadShape)
        );

        let (mut pd, answers) = honest(64, 8, 0x4444_5555_6666_7777);
        pd.proof.rounds[1].len = 8;
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadShape)
        );
    }

    #[test]
    fn wrong_label_is_rejected() {
        let (pd, answers) = honest(64, 8, 0x6666_7777_8888_9999);
        assert_eq!(
            verify(&pd.proof, b"fri/other", &answers),
            Err(FriError::QueryMismatch)
        );
    }

    #[test]
    fn too_short_domain_is_rejected() {
        let mut rng = Rng(0xabcd_ef01_2345_6789);
        let coeffs: Vec<Fp8> = (0..1).map(|_| rng.fp8()).collect();
        assert_eq!(
            prove(&evals_of(&coeffs, FINAL_LEN), b"fri/test", MIN_QUERIES).err(),
            Some(FriError::TooShort)
        );
    }

    #[test]
    fn queries_stay_in_range() {
        let (pd, _) = honest(1024, 128, 0x1357_9bdf_2468_ace0);
        assert!(pd.proof.queries.iter().all(|q| *q < 1024));
        assert_eq!(pd.proof.queries.len(), MIN_QUERIES);
    }

    #[test]
    fn encoded_size_is_the_wire_size() {
        let (pd, answers) = honest(512, 64, 0x0f0f_0f0f_0f0f_0f0f);
        let size = encoded_size(&pd.proof, &answers);
        println!(
            "n = 512, {} queries, {} rounds -> {} bytes",
            pd.proof.queries.len(),
            pd.proof.rounds.len(),
            size
        );
        // Measured, not estimated: 86 queries × 6 rounds × 2 openings. The paths alone are
        // 2 · 64 · (9+8+7+6+5+4) = 4992 bytes per query, so any FRI proof over 512-bit digests
        // at this query count is hundreds of kilobytes. That number is the reason the L1 gas
        // budget has to be re-examined before this verifier can go on-chain — see
        // `docs/PQ-PROFILE.md`.
        assert!(size > 100_000, "86 queries of 6-round openings cannot be small");
        assert!(size < 700_000, "size {size} exceeds the measured envelope");
    }
}
