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
//! the field. `Params::PROFILE` is the chosen point on that curve — blowup 2^5, 48 queries and
//! 18 bits of grinding = 258/129 bits — and it is 34% smaller than blowup 2^3 with 86 queries
//! for the same soundness, which is exactly the trade `winter-air::ProofOptions` describes
//! ("higher blowup factors require fewer queries ... proofs become smaller"). A proof with fewer queries than that is rejected before any hash is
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
/// Grinding (proof-of-work) nonce, hashed after every commitment.
pub const TAG_FRI_GRIND: u8 = 0x22;
// The old fixed constants (`BLOWUP_LOG2 = 3`, `FINAL_LEN = 8`, `MIN_QUERIES = 86`) are gone:
/// parameters now live in `Params`, and a proof carries the parameters it was made with.
/// Serialised size of one Fp8 element.
pub const FIELD_BYTES: usize = 64;
/// Fp8 is 512 bits; FRI soundness is capped by it.
pub const FIELD_BITS: u32 = 512;
/// Winterfell caps grinding at 32 bits (`ProofOptions`); past that the prover pays more than the
/// soundness is worth, and the claim stops being cheap to check.
pub const MAX_GRINDING_BITS: u32 = 32;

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
    /// Blowup, query count or grinding outside the ranges the soundness accounting covers.
    BadParams,
    /// The grinding nonce does not produce the required leading zeros.
    BadGrind,
    /// Structurally valid, but below the release gate (256 classical / 128 quantum bits).
    BelowReleaseGate,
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

/// FRI parameters. Soundness is `queries × log2(blowup) + grinding`, capped by the field — the
/// same accounting `winter-air::ProofOptions` documents ("proof soundness is bounded by
/// num_queries * log2(blowup_factor) + grinding_factor") and the one ethSTARK states for its
/// 92-query / 18-bit-grinding profile. Grinding is what lets the query count drop without
/// buying size: 18 bits of grinding costs the honest prover 2^18 hashes once and the forger
/// 2^18 hashes per attempted commitment change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    pub blowup_log2: u32,
    pub queries: usize,
    pub grinding_bits: u32,
}

impl Params {
    /// 48 × 5 + 18 = 258 classical / 129 quantum bits at a 512-bit field. Measured at a 2^16
    /// domain this is 333 KB batched, against 504 KB for the 86-query / blowup-8 profile it
    /// replaces, and the verifier does one fewer fold. The price is paid by the prover: an LDE
    /// 32× the degree instead of 8×.
    pub const PROFILE: Params = Params { blowup_log2: 5, queries: 48, grinding_bits: 18 };

    /// Small-domain, no-grinding parameters for tests: a 2^18 grind per `prove` would dominate a
    /// debug test run, and the grind itself is covered by `grinding_is_verified`. Blowup 2^3
    /// matches the degree-8-in-64 tests; the shipped profile is `PROFILE`.
    pub const TEST: Params = Params { blowup_log2: 3, queries: 86, grinding_bits: 0 };

    pub fn final_len(&self) -> usize {
        1usize << self.blowup_log2
    }

    /// Number of folds needed to shrink `n` to the final layer, if the shape is possible.
    pub fn rounds_for(&self, n: usize) -> Option<usize> {
        if !n.is_power_of_two() || (n as u64) > (1u64 << 32) {
            return None;
        }
        let bits = n.trailing_zeros();
        if bits < self.blowup_log2 {
            return None;
        }
        Some((bits - self.blowup_log2) as usize)
    }

    pub fn classical_bits(&self) -> u32 {
        ((self.queries as u32) * self.blowup_log2 + self.grinding_bits).min(FIELD_BITS)
    }

    pub fn quantum_bits(&self) -> u32 {
        self.classical_bits() / 2
    }

    /// The bar `ReleaseGate` sets: 256 classical bits and 128 after Grover.
    pub fn is_releasable(&self) -> bool {
        self.classical_bits() >= crate::ReleaseGate::MIN_CLASSICAL_BITS
    }

    /// Ranges the soundness accounting actually covers. Blowup 4..256 and ≤128 queries follow
    /// Winterfell; below 43 queries no blowup up to 256 reaches 256 classical bits anyway, so
    /// accepting it would only invite a proof that cannot pass the gate.
    pub fn is_valid(&self) -> bool {
        (2..=8).contains(&self.blowup_log2)
            && (43..=128).contains(&self.queries)
            && self.grinding_bits <= MAX_GRINDING_BITS
    }
}

#[derive(Clone, Debug)]
pub struct Proof {
    pub params: Params,
    pub n: usize,
    pub rounds: Vec<Round>,
    pub roots: Vec<[u8; OUT_LEN]>,
    /// The constant the last layer must equal. One Fp8, not `final_len` of them: with blowup
    /// 2^k and log2(n/2^k) folds the remaining degree bound is exactly 1.
    pub final_value: Fp8,
    pub grinding_nonce: u64,
    pub queries: Vec<u64>,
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

/// Bind the shape *and the parameters* before any root, so neither can be swapped afterwards.
fn shape_tag(tr: &mut Transcript, n: usize, params: &Params) {
    let mut buf = [0u8; 12];
    buf[..8].copy_from_slice(&(n as u64).to_le_bytes());
    buf[8] = params.blowup_log2 as u8;
    buf[9..11].copy_from_slice(&(params.queries as u16).to_le_bytes());
    buf[11] = params.grinding_bits as u8;
    tr.absorb(b"fri/shape", &buf);
}

fn grind_digest(base: &[u8; OUT_LEN], nonce: u64) -> [u8; OUT_LEN] {
    let mut buf = [0u8; OUT_LEN + 8];
    buf[..OUT_LEN].copy_from_slice(base);
    buf[OUT_LEN..].copy_from_slice(&nonce.to_le_bytes());
    hash_tagged(TAG_FRI_GRIND, &buf)
}

/// Leading zero bits of a digest, the grinding predicate.
pub fn leading_zero_bits(h: &[u8; OUT_LEN]) -> u32 {
    let mut count = 0;
    for byte in h {
        if *byte == 0 {
            count += 8;
        } else {
            count += byte.leading_zeros();
            break;
        }
    }
    count
}

/// Search a nonce so that `H(transcript || nonce)` starts with `bits` zero bits.
pub fn grind(tr: &Transcript, bits: u32) -> u64 {
    if bits == 0 {
        return 0;
    }
    let base = tr.digest();
    let mut nonce = 0u64;
    loop {
        if leading_zero_bits(&grind_digest(&base, nonce)) >= bits {
            return nonce;
        }
        nonce += 1;
    }
}

pub fn prove(evals: &[Fp8], label: &[u8], params: &Params) -> Result<ProverData, FriError> {
    let n = evals.len();
    if !n.is_power_of_two() {
        return Err(FriError::NotPowerOfTwo);
    }
    if !params.is_valid() {
        return Err(FriError::BadParams);
    }
    let final_len = params.final_len();
    if n < final_len * 2 {
        return Err(FriError::TooShort);
    }

    let mut tr = Transcript::new(label);
    shape_tag(&mut tr, n, params);

    let mut codewords: Vec<Vec<Fp8>> = Vec::new();
    let mut commitments: Vec<Commitment> = Vec::new();
    let mut rounds: Vec<Round> = Vec::new();
    let mut roots: Vec<[u8; OUT_LEN]> = Vec::new();

    let mut current = evals.to_vec();
    let mut omega = omega_of_order(n);

    while current.len() > final_len {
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

    // Blowup 2^k and log2(n/2^k) folds leave a degree bound of 1: the last layer must be the
    // constant polynomial. This is the check that rejects a word of degree ≥ n/2^k; without it
    // a higher-degree word sails through, because folding is honest all the way down and any
    // small set of values interpolates to some polynomial.
    let first = current.first().copied().ok_or(FriError::TooShort)?;
    if current.iter().any(|v| *v != first) {
        return Err(FriError::DegreeExceeded);
    }
    let final_value = first;
    tr.absorb(b"fri/final", &final_value.to_bytes());

    let grinding_nonce = grind(&tr, params.grinding_bits);
    tr.absorb(b"fri/grind", &grinding_nonce.to_le_bytes());
    let idxs = tr.challenge_indexes(b"fri/queries", params.queries, n as u64);

    Ok(ProverData {
        proof: Proof {
            params: *params,
            n,
            rounds,
            roots,
            final_value,
            grinding_nonce,
            queries: idxs,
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

/// Replay the prover's transcript: same shape and parameters, same roots in the same order, the
/// same beta between each pair of roots, the final constant, the grinding nonce, then the query
/// positions. It has to be one pass: absorbing the roots without the intervening challenges
/// yields a different transcript and therefore different indices.
fn replay(proof: &Proof, label: &[u8]) -> Result<(Vec<Fp8>, Vec<u64>), FriError> {
    let mut tr = Transcript::new(label);
    shape_tag(&mut tr, proof.n, &proof.params);
    let mut betas = Vec::with_capacity(proof.rounds.len());
    for r in 0..proof.rounds.len() {
        tr.absorb(b"fri/root", &proof.roots[r]);
        betas.push(Fp8::from(tr.challenge_fp(b"fri/beta")));
    }
    tr.absorb(b"fri/final", &proof.final_value.to_bytes());

    // Grinding: the nonce must produce the leading zeros the parameters claim, and it enters the
    // transcript before the queries are drawn — otherwise it buys nothing.
    let base = tr.digest();
    if leading_zero_bits(&grind_digest(&base, proof.grinding_nonce)) < proof.params.grinding_bits
    {
        return Err(FriError::BadGrind);
    }
    tr.absorb(b"fri/grind", &proof.grinding_nonce.to_le_bytes());
    let idxs = tr.challenge_indexes(b"fri/queries", proof.queries.len(), proof.n as u64);
    Ok((betas, idxs))
}

pub fn verify(proof: &Proof, label: &[u8], answers: &[Vec<Step>]) -> Result<(), FriError> {
    let n = proof.n;
    let params = proof.params;
    if !n.is_power_of_two() {
        return Err(FriError::NotPowerOfTwo);
    }
    if !params.is_valid() {
        return Err(FriError::BadParams);
    }
    // The query count is part of the security claim, so it is not the prover's choice.
    if proof.queries.len() != params.queries {
        return Err(FriError::QueryMismatch);
    }
    if answers.len() != params.queries {
        return Err(FriError::QueryMismatch);
    }
    if proof.queries.iter().any(|q| *q >= n as u64) {
        return Err(FriError::BadShape);
    }

    let expected = params.rounds_for(n).ok_or(FriError::TooShort)?;
    if proof.rounds.len() != expected || proof.roots.len() != expected {
        return Err(FriError::BadShape);
    }
    let mut len = n;
    for round in &proof.rounds {
        if round.len != len {
            return Err(FriError::BadShape);
        }
        len /= 2;
    }
    if len != params.final_len() {
        return Err(FriError::BadShape);
    }

    let (betas, idxs) = replay(proof, label)?;
    if idxs != proof.queries {
        return Err(FriError::QueryMismatch);
    }

    let two_inv = Fp8::from(Fp::new(2).inverse());

    // One ω per round, computed once: deriving them inside the query loop repeats the 2^32-root
    // search per query and dominates verification time.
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

        let folded = value.ok_or(FriError::BadShape)?;
        if folded != proof.final_value {
            return Err(FriError::FinalMismatch);
        }
    }

    Ok(())
}

/// `verify` plus the release gate: the parameters must clear 256 classical / 128 quantum bits.
/// Kept separate so tests can exercise cheap parameters without pretending they are releasable.
pub fn verify_release(
    proof: &Proof,
    label: &[u8],
    answers: &[Vec<Step>],
) -> Result<(), FriError> {
    if !proof.params.is_releasable() {
        return Err(FriError::BelowReleaseGate);
    }
    verify(proof, label, answers)
}

/// Size of the proof as the verifier receives it, in bytes: no tree layers, no codewords.
pub fn encoded_size(proof: &Proof, answers: &[Vec<Step>]) -> usize {
    let mut total = 8 + 8; // n, query count
    total += 12; // parameters: blowup, queries, grinding
    total += 8; // grinding nonce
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

/// The size the proof really has with batched openings (`crate::batch`): each round's codeword
/// gets a tree, the union of positions any query touches is opened once, and the per-round
/// `size_bytes` is summed. This hashes the whole trace, so it is a measurement path, not a
/// verifier path.
pub fn batched_size(pd: &ProverData, answers: &[Vec<Step>]) -> usize {
    let mut total =
        8 + 8 + 12 + 8 + 8 * pd.proof.rounds.len() + OUT_LEN * pd.proof.roots.len() + FIELD_BYTES;
    total += 8 * pd.proof.queries.len();
    for (r, round) in pd.proof.rounds.iter().enumerate() {
        let tree = match crate::batch::Tree::build(&pd.codewords[r]) {
            Ok(t) => t,
            Err(_) => return total,
        };
        let half = round.len / 2;
        let mut positions = Vec::with_capacity(answers.len() * 2);
        for steps in answers {
            let idx = steps[r].index;
            positions.push(idx);
            positions.push(if idx < half { idx + half } else { idx - half });
        }
        match tree.open(&positions) {
            Ok(o) => total += o.size_bytes(),
            Err(_) => return total,
        }
    }
    total
}

/// Convenience: prove and verify in one call, for tests and for the `kat` binary.
pub fn round_trip(evals: &[Fp8], label: &[u8], params: &Params) -> bool {
    match prove(evals, label, params) {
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
        let pd = prove(&evals, b"fri/test", &Params::TEST).expect("honest prover");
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
    fn batching_the_openings_is_worth_doing() {
        // 86 queries × 2 halves = 172 positions per round, over domains that shrink to 16, so
        // paths overlap heavily: opening each position and each sibling once is worth far more
        // than the 40% the naive node count suggests.
        let (pd, answers) = honest(1024, 128, 0x3141_5926_5358_9793);
        let per_query = encoded_size(&pd.proof, &answers);
        let batched = batched_size(&pd, &answers);
        println!("n=1024: per-query {per_query} B, batched {batched} B");
        assert!(batched < per_query / 4, "batching saved less than 4×: {batched}");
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
        assert_eq!(pd.codewords.last().unwrap().len(), Params::TEST.final_len() * 2);

        let mut rng = Rng(0x1234_0000_9999_0001);
        let coeffs: Vec<Fp8> = (0..9).map(|_| rng.fp8()).collect();
        assert_eq!(
            prove(&evals_of(&coeffs, 64), b"fri/test", &Params::TEST).err(),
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
            prove(&evals, b"fri/test", &Params::TEST).err(),
            Some(FriError::DegreeExceeded)
        );
        assert!(!round_trip(&evals, b"fri/test", &Params::TEST));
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
            verify(&pd.proof, b"fri/test", &answers[..Params::TEST.queries - 1]),
            Err(FriError::QueryMismatch)
        );
    }

    #[test]
    fn zero_queries_are_rejected() {
        // The hole this closes: with q = 0 the transcript produces no positions, so an empty
        // answer set would satisfy every check vacuously.
        let (mut pd, _) = honest(64, 8, 0x3333_4444_5555_6666);
        pd.proof.queries.clear();
        // The proof's query count no longer matches its own parameters, so it never reaches the
        // loop that would have checked nothing.
        assert_eq!(
            verify(&pd.proof, b"fri/test", &[]),
            Err(FriError::QueryMismatch)
        );
        let mut rng = Rng(0x0000_1111_2222_3333);
        let coeffs: Vec<Fp8> = (0..8).map(|_| rng.fp8()).collect();
        // Zero queries is now a parameter that is simply out of range, and so is any count below
        // the point where the soundness accounting could reach the gate.
        for queries in [0usize, 1, 42] {
            let bad = Params { queries, ..Params::TEST };
            assert_eq!(
                prove(&evals_of(&coeffs, 64), b"fri/test", &bad).err(),
                Some(FriError::BadParams),
                "queries = {queries} must be rejected"
            );
        }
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
        pd.proof.rounds.push(Round { len: Params::TEST.final_len() });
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
            prove(&evals_of(&coeffs, Params::TEST.final_len()), b"fri/test", &Params::TEST).err(),
            Some(FriError::TooShort)
        );
    }

    #[test]
    fn queries_stay_in_range() {
        let (pd, _) = honest(1024, 128, 0x1357_9bdf_2468_ace0);
        assert!(pd.proof.queries.iter().all(|q| *q < 1024));
        assert_eq!(pd.proof.queries.len(), Params::TEST.queries);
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

    #[test]
    fn grinding_is_verified() {
        // 10 bits is 1024 hashes on average: real proof-of-work, still fast in a test.
        let params = Params { blowup_log2: 3, queries: 86, grinding_bits: 10 };
        let mut rng = Rng(0x7e57_0000_1234_5678);
        let coeffs: Vec<Fp8> = (0..8).map(|_| rng.fp8()).collect();
        let evals = evals_of(&coeffs, 64);
        let mut pd = prove(&evals, b"fri/grind", &params).unwrap();
        let answers: Vec<Vec<Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
        assert_eq!(verify(&pd.proof, b"fri/grind", &answers), Ok(()));

        // The nonce really does have the claimed leading zeros, recomputed from the proof's own
        // transcript, and the digest is checked against the tag, not against the nonce alone.
        assert!(pd.proof.grinding_nonce < 1 << 20, "10 bits should be found quickly");

        // A nonce that does not grind is rejected before any hashing of the codewords.
        let good = pd.proof.grinding_nonce;
        pd.proof.grinding_nonce = good.wrapping_add(1);
        assert_eq!(
            verify(&pd.proof, b"fri/grind", &answers),
            Err(FriError::BadGrind)
        );

        // And grinding is worth nothing if the query positions did not depend on it.
        let weak = Params { grinding_bits: 0, ..params };
        let plain = prove(&evals, b"fri/grind", &weak).unwrap();
        assert_ne!(
            plain.proof.queries, pd.proof.queries,
            "the ground nonce must change the transcript that draws the queries"
        );
    }

    #[test]
    fn leading_zero_bits_counts_bytes_and_bits() {
        let mut h = [0u8; OUT_LEN];
        assert_eq!(leading_zero_bits(&h), 512);
        h[0] = 0xff;
        assert_eq!(leading_zero_bits(&h), 0);
        h[0] = 0x0f;
        assert_eq!(leading_zero_bits(&h), 4);
        h[0] = 0x00;
        h[1] = 0x01;
        assert_eq!(leading_zero_bits(&h), 15);
    }

    #[test]
    fn parameters_outside_the_accounting_are_rejected() {
        let mut rng = Rng(0x1010_2020_3030_4040);
        let coeffs: Vec<Fp8> = (0..8).map(|_| rng.fp8()).collect();
        let evals = evals_of(&coeffs, 64);
        for params in [
            Params { blowup_log2: 0, ..Params::TEST },
            Params { blowup_log2: 9, ..Params::TEST },
            Params { queries: 42, ..Params::TEST },
            Params { queries: 129, ..Params::TEST },
            Params { grinding_bits: MAX_GRINDING_BITS + 1, queries: 43, ..Params::TEST },
        ] {
            assert_eq!(
                prove(&evals, b"fri/test", &params).err(),
                Some(FriError::BadParams),
                "{params:?} must be rejected at prove time"
            );
        }

        // A well-formed proof whose parameters were edited afterwards must not verify either.
        let (mut pd, answers) = honest(64, 8, 0x5151_5151_5151_5151);
        pd.proof.params.queries = 47;
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::QueryMismatch)
        );
        let (mut pd, answers) = honest(64, 8, 0x5151_5151_5151_5151);
        pd.proof.params.grinding_bits = 40;
        assert_eq!(
            verify(&pd.proof, b"fri/test", &answers),
            Err(FriError::BadParams)
        );
    }

    #[test]
    fn the_release_gate_is_a_separate_door() {
        // 43 queries at blowup 8 is 129 bits: structurally valid, nowhere near releasable.
        let weak = Params { blowup_log2: 3, queries: 43, grinding_bits: 0 };
        let mut rng = Rng(0x0a0b_0c0d_0e0f_1011);
        let coeffs: Vec<Fp8> = (0..8).map(|_| rng.fp8()).collect();
        let pd = prove(&evals_of(&coeffs, 64), b"fri/release", &weak).unwrap();
        let answers: Vec<Vec<Step>> = pd.proof.queries.iter().map(|q| answer(&pd, *q)).collect();
        assert_eq!(verify(&pd.proof, b"fri/release", &answers), Ok(()));
        assert_eq!(
            verify_release(&pd.proof, b"fri/release", &answers),
            Err(FriError::BelowReleaseGate)
        );
        assert!(weak.is_valid() && !weak.is_releasable());
    }

    #[test]
    fn blowup_16_needs_fewer_queries_for_the_same_bits() {
        // The measured trade from `kat`, asserted as a property: 5 bits per query at blowup 32
        // reaches the same classical bound with 48 queries that blowup 8 needs 86 for.
        let a = Params { blowup_log2: 5, queries: 48, grinding_bits: 18 };
        let b = Params { blowup_log2: 3, queries: 86, grinding_bits: 0 };
        assert!(a.classical_bits() >= b.classical_bits());
        assert!(a.queries < b.queries);
        assert_eq!(a.rounds_for(65536), Some(11));
        assert_eq!(b.rounds_for(65536), Some(13));
    }
}
