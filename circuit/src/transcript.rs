//! Fiat–Shamir transcript on BLAKE2b-512.
//!
//! Every challenge the verifier needs is derived by hashing (domain tag, running
//! digest, message). There is no sponge over the proof field and no Poseidon: the
//! transcript must inherit BLAKE2b-512's 256-bit collision resistance, because a
//! challenge collision is a soundness break, not a performance detail.
//!
//! The running digest is 64 bytes, so `challenge_fp` sampling is rejection-based over
//! the 64-bit Goldilocks prime (rejection rate ≈ 2^-32, negligible) and
//! `challenge_fp2` consumes two limbs. Both are bound to the digest state, so a prover
//! cannot grind one challenge without changing all later ones.

use crate::blake2b512::{hash_tagged, Blake2b512, OUT_LEN};
use crate::field::{Fp, Fp2, P};

pub const TAG_TRANSCRIPT: u8 = 0x10;

pub struct Transcript {
    state: [u8; OUT_LEN],
    counter: u64,
}

impl Transcript {
    /// Start a transcript bound to a protocol label, so two protocols can never share
    /// challenges even when their byte streams coincide by accident.
    pub fn new(label: &[u8]) -> Self {
        let mut h = Blake2b512::new();
        h.update(&[TAG_TRANSCRIPT]);
        h.update(&(label.len() as u64).to_le_bytes());
        h.update(label);
        Self { state: h.finalize(), counter: 0 }
    }

    /// Absorb a labelled message.
    pub fn absorb(&mut self, label: &[u8], data: &[u8]) {
        let mut h = Blake2b512::new();
        h.update(&[TAG_TRANSCRIPT]);
        h.update(&self.state);
        h.update(&(label.len() as u64).to_le_bytes());
        h.update(label);
        h.update(&(data.len() as u64).to_le_bytes());
        h.update(data);
        self.state = h.finalize();
        self.counter = 0;
    }

    fn squeeze_block(&mut self) -> [u8; OUT_LEN] {
        let mut h = Blake2b512::new();
        h.update(&[TAG_TRANSCRIPT]);
        h.update(&self.state);
        h.update(&self.counter.to_le_bytes());
        self.counter += 1;
        h.finalize()
    }

    /// Uniform-ish field element, rejection sampled.
    pub fn challenge_fp(&mut self, label: &[u8]) -> Fp {
        self.absorb(label, &[]);
        loop {
            let block = self.squeeze_block();
            let mut word = [0u8; 8];
            word.copy_from_slice(&block[..8]);
            if let Some(v) = Fp::from_bytes_le(word) {
                return v;
            }
        }
    }

    /// Square-root-free way to pick an extension element: two independent limbs.
    pub fn challenge_fp2(&mut self, label: &[u8]) -> Fp2 {
        let re = self.challenge_fp(label);
        let im = self.challenge_fp(label);
        Fp2 { re, im }
    }

    /// Derived randomness for FRI query positions, biased to `[0, max)` by rejection so
    /// the distribution is exactly uniform and not "uniform enough".
    pub fn challenge_indexes(&mut self, label: &[u8], count: usize, max: u64) -> Vec<u64> {
        assert!(max > 0, "empty index space");
        self.absorb(label, &(count as u64).to_le_bytes());
        let mut out = Vec::with_capacity(count);
        let zone = u64::MAX - (u64::MAX % max);
        while out.len() < count {
            let block = self.squeeze_block();
            for chunk in block.chunks_exact(8) {
                let mut word = [0u8; 8];
                word.copy_from_slice(chunk);
                let v = u64::from_le_bytes(word);
                if v < zone && out.len() < count {
                    out.push(v % max);
                }
            }
        }
        out
    }

    /// Current digest, for binding a transcript into a commitment or a log line.
    pub fn digest(&self) -> [u8; OUT_LEN] {
        hash_tagged(0x11, &self.state)
    }
}

/// Fp is 64 bits wide, so this is only a sanity helper used by tests.
pub const FIELD_BITS: u32 = 64;
pub const _ORDER_CHECK: u64 = P;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_label_same_challenges() {
        let a = Transcript::new(b"hcmtrail/withdraw/v1").challenge_fp(b"theta");
        let b = Transcript::new(b"hcmtrail/withdraw/v1").challenge_fp(b"theta");
        assert_eq!(a, b);
    }

    #[test]
    fn label_separates_protocols() {
        let a = Transcript::new(b"hcmtrail/withdraw/v1").challenge_fp(b"theta");
        let b = Transcript::new(b"hcmtrail/withdraw/v2").challenge_fp(b"theta");
        assert_ne!(a, b);
    }

    #[test]
    fn absorb_changes_every_later_challenge() {
        let mut t1 = Transcript::new(b"label");
        let mut t2 = Transcript::new(b"label");
        t2.absorb(b"proof", b"one byte");
        assert_ne!(t1.challenge_fp(b"a"), t2.challenge_fp(b"a"));
    }

    #[test]
    fn challenges_are_repeatable_and_distinct() {
        let mut t = Transcript::new(b"label");
        let a = t.challenge_fp(b"a");
        let b = t.challenge_fp(b"a");
        assert_ne!(a, b, "two squeezes must not repeat");
        assert!(!a.is_zero());
    }

    #[test]
    fn indexes_are_in_range_and_deterministic() {
        let mut t1 = Transcript::new(b"fri");
        let mut t2 = Transcript::new(b"fri");
        let a = t1.challenge_indexes(b"queries", 86, 1024);
        let b = t2.challenge_indexes(b"queries", 86, 1024);
        assert_eq!(a, b);
        assert_eq!(a.len(), 86);
        assert!(a.iter().all(|v| *v < 1024));
    }

    #[test]
    fn fp2_challenge_has_both_limbs() {
        let mut t = Transcript::new(b"label");
        let c = t.challenge_fp2(b"zeta");
        // Probability of one limb being zero is 2^-64; this is a smoke test, not proof.
        assert!(!(c.is_zero()));
    }
}
