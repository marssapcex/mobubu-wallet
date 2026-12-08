//! Fields for the proof system.
//!
//! Base field: Goldilocks, p = 2^64 − 2^32 + 1 = 0xFFFF_FFFF_0000_0001.
//! Extension: Fp2 = Fp[x]/(x² − 7), 7 being a quadratic non-residue in Goldilocks.
//!
//! Why the extension matters: FRI soundness is capped by the field size, not by the
//! number of queries. A 64-bit field can never carry a 128-bit quantum claim — Grover
//! alone halves it to 32 bits. Towering up gives the capacity:
//!
//!   | field | bits | classical cap | quantum cap (Grover) |
//!   |-------|------|---------------|----------------------|
//!   | Fp    |  64  |  ~64          |  ~32                 |
//!   | Fp2   | 128  | ~128          |  ~64                 |
//!   | Fp4   | 256  | ~256          | ~128  ← minimum for the release gate |
//!   | Fp8   | 512  | ~512          | ~256  ← chosen, leaves margin for FRI noise |
//!
//! This file implements Fp and Fp2 exactly. Fp4/Fp8 are the same tower construction and
//! land in the next milestone; the target profile is Fp8 with 86 FRI queries at rate
//! 1/8 (86 × 3 = 258 bits classical ⇒ ~129 bits quantum).

/// Goldilocks prime, 2^64 − 2^32 + 1.
pub const P: u64 = 0xFFFF_FFFF_0000_0001;

/// A Goldilocks field element, always canonical (`< P`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fp(pub u64);

impl Fp {
    pub const ZERO: Fp = Fp(0);
    pub const ONE: Fp = Fp(1);

    /// Non-residue used to build Fp2.
    pub const NONRESIDUE: Fp = Fp(7);

    #[inline]
    pub fn new(v: u64) -> Self {
        Fp(v % P)
    }

    /// Reduce a 128-bit product into the field, in constant shape (no branches on data,
    /// only on carries). Same formulation as the well-audited Plonky2 `reduce128`.
    #[inline]
    pub fn reduce128(x: u128) -> u64 {
        let (x_lo, x_hi) = (x as u64, (x >> 64) as u64);
        let x_hi_hi = x_hi >> 32;
        let x_hi_lo = x_hi & 0xFFFF_FFFF;

        // 2^64 ≡ 2^32 − 1 (mod p); each correction is one EPSILON, with the sign set
        // by whether the intermediate borrowed (negative) or carried (≥ 2^64).
        const EPSILON: u64 = 0xFFFF_FFFF;
        let (mut t0, borrow) = x_lo.overflowing_sub(x_hi_hi);
        if borrow {
            t0 = t0.wrapping_sub(EPSILON);
        }
        let t1 = x_hi_lo * EPSILON;
        let (mut t2, carry) = t0.overflowing_add(t1);
        if carry {
            t2 = t2.wrapping_add(EPSILON);
        }
        // The corrections above keep the value congruent; one compare makes it canonical
        // so that a field element has exactly one byte encoding.
        if t2 >= P {
            t2 - P
        } else {
            t2
        }
    }

    #[inline]
    pub fn add(self, rhs: Self) -> Self {
        // a + b < 2p, so at most one correction. When the u64 add carries we have
        // s + 2^64 ≡ s + EPSILON (mod p), and s + EPSILON cannot overflow again because
        // a carry implies s < p.
        let (s, carry) = self.0.overflowing_add(rhs.0);
        let s = if carry { s.wrapping_add(0xFFFF_FFFF) } else { s };
        Fp(if s >= P { s - P } else { s })
    }

    #[inline]
    pub fn sub(self, rhs: Self) -> Self {
        let (diff, borrow) = self.0.overflowing_sub(rhs.0);
        Fp(if borrow { diff.wrapping_add(P) } else { diff })
    }

    #[inline]
    pub fn mul(self, rhs: Self) -> Self {
        Fp(Self::reduce128(self.0 as u128 * rhs.0 as u128))
    }

    #[inline]
    pub fn neg(self) -> Self {
        Fp(if self.0 == 0 { 0 } else { P - self.0 })
    }

    #[inline]
    pub fn square(self) -> Self {
        self.mul(self)
    }

    /// Exponentiation by square-and-multiply. Not constant-time in the exponent; the
    /// exponent is always public (p−2 or a challenge we publish), never a secret.
    pub fn pow(self, mut exp: u64) -> Self {
        let mut base = self;
        let mut acc = Fp::ONE;
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc.mul(base);
            }
            base = base.square();
            exp >>= 1;
        }
        acc
    }

    /// Multiplicative inverse via Fermat. Returns ZERO for zero, which callers must
    /// check themselves — silently returning zero is safer than panicking in a prover.
    pub fn inverse(self) -> Self {
        if self.0 == 0 {
            return Fp::ZERO;
        }
        self.pow(P - 2)
    }

    /// Legendre symbol: +1 square, −1 non-square, 0 zero.
    pub fn legendre(self) -> i8 {
        if self.0 == 0 {
            return 0;
        }
        match self.pow((P - 1) / 2).0 {
            1 => 1,
            v if v == P - 1 => -1,
            _ => 0, // unreachable for a prime, kept for defensive completeness
        }
    }

    #[inline]
    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub fn to_bytes_le(self) -> [u8; 8] {
        self.0.to_le_bytes()
    }

    /// Interpret 8 bytes as a field element. Values ≥ P are rejected rather than
    /// reduced, so a non-canonical encoding can never be smuggled into a transcript.
    pub fn from_bytes_le(bytes: [u8; 8]) -> Option<Self> {
        let v = u64::from_le_bytes(bytes);
        if v >= P {
            None
        } else {
            Some(Fp(v))
        }
    }
}

/// Fp2 = Fp[x]/(x² − 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fp2 {
    pub re: Fp,
    pub im: Fp,
}

impl Fp2 {
    pub const ZERO: Fp2 = Fp2 { re: Fp::ZERO, im: Fp::ZERO };
    pub const ONE: Fp2 = Fp2 { re: Fp::ONE, im: Fp::ZERO };

    pub fn new(re: u64, im: u64) -> Self {
        Fp2 { re: Fp::new(re), im: Fp::new(im) }
    }

    #[inline]
    pub fn add(self, rhs: Self) -> Self {
        Fp2 { re: self.re.add(rhs.re), im: self.im.add(rhs.im) }
    }

    #[inline]
    pub fn sub(self, rhs: Self) -> Self {
        Fp2 { re: self.re.sub(rhs.re), im: self.im.sub(rhs.im) }
    }

    #[inline]
    pub fn mul(self, rhs: Self) -> Self {
        // (a + b x)(c + d x) = (ac + 7bd) + (ad + bc) x
        let ac = self.re.mul(rhs.re);
        let bd = self.im.mul(rhs.im);
        let ad = self.re.mul(rhs.im);
        let bc = self.im.mul(rhs.re);
        Fp2 {
            re: ac.add(bd.mul(Fp::NONRESIDUE)),
            im: ad.add(bc),
        }
    }

    #[inline]
    pub fn square(self) -> Self {
        self.mul(self)
    }

    pub fn neg(self) -> Self {
        Fp2 { re: self.re.neg(), im: self.im.neg() }
    }

    #[inline]
    pub fn conjugate(self) -> Self {
        Fp2 { re: self.re, im: self.im.neg() }
    }

    /// Norm to Fp: a² − 7b².
    pub fn norm(self) -> Fp {
        self.re.square().sub(self.im.square().mul(Fp::NONRESIDUE))
    }

    pub fn inverse(self) -> Self {
        let norm_inv = self.norm().inverse();
        self.conjugate().scale(norm_inv)
    }

    pub fn scale(self, s: Fp) -> Self {
        Fp2 { re: self.re.mul(s), im: self.im.mul(s) }
    }

    pub fn pow(self, exp: u64) -> Self {
        let mut base = self;
        let mut acc = Fp2::ONE;
        let mut e = exp;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc.mul(base);
            }
            base = base.square();
            e >>= 1;
        }
        acc
    }

    pub fn is_zero(self) -> bool {
        self.re.is_zero() && self.im.is_zero()
    }

    pub fn to_bytes_le(self) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&self.re.to_bytes_le());
        out[8..].copy_from_slice(&self.im.to_bytes_le());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Deterministic xorshift so the tests do not pull in a rand crate.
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
    }

    #[test]
    fn reduce_matches_wide_modulus() {
        let mut rng = Rng(0x1234_5678_9abc_def0);
        for _ in 0..10_000 {
            let a = rng.next() % P;
            let b = rng.next() % P;
            let want = ((a as u128 * b as u128) % P as u128) as u64;
            assert_eq!(Fp::reduce128(a as u128 * b as u128), want);
        }
        // Extremes.
        let m = Fp(P - 1);
        assert_eq!(m.mul(m), Fp(1));
        assert_eq!(Fp::reduce128(0), 0);
        assert_eq!(Fp::reduce128(u128::MAX), ((u128::MAX % P as u128) as u64));
    }

    #[test]
    fn arithmetic_identities() {
        let mut rng = Rng(0xdead_beef_cafe_babe);
        for _ in 0..2000 {
            let a = Fp(rng.next() % P);
            let b = Fp(rng.next() % P);
            let c = Fp(rng.next() % P);
            assert_eq!(a.add(b), b.add(a));
            assert_eq!(a.mul(b), b.mul(a));
            assert_eq!(a.mul(b.add(c)), a.mul(b).add(a.mul(c)));
            assert_eq!(a.sub(b).add(b), a);
            if !a.is_zero() {
                assert_eq!(a.mul(a.inverse()), Fp::ONE);
            }
        }
    }

    #[test]
    fn canonical_encoding_is_enforced() {
        assert!(Fp::from_bytes_le(P.to_le_bytes()).is_none());
        assert!(Fp::from_bytes_le(0u64.to_le_bytes()).is_some());
        assert!(Fp::from_bytes_le((P - 1).to_le_bytes()).is_some());
    }

    #[test]
    fn seven_is_a_non_residue() {
        assert_eq!(Fp::NONRESIDUE.legendre(), -1, "Fp2 would not be a field");
        // 1 is a residue, sanity-checking the same code path.
        assert_eq!(Fp::ONE.legendre(), 1);
    }

    #[test]
    fn fp2_is_a_field() {
        let mut rng = Rng(0x0123_4567_89ab_cdef);
        for _ in 0..2000 {
            let a = Fp2::new(rng.next() % P, rng.next() % P);
            let b = Fp2::new(rng.next() % P, rng.next() % P);
            let c = Fp2::new(rng.next() % P, rng.next() % P);
            assert_eq!(a.mul(b), b.mul(a));
            assert_eq!(a.mul(b.add(c)), a.mul(b).add(a.mul(c)));
            assert_eq!(a.square(), a.mul(a));
            if !a.is_zero() {
                assert_eq!(a.mul(a.inverse()), Fp2::ONE);
            }
        }
        // Frobenius-ish sanity: a^(p²−1) = 1 for non-zero a is too slow to test fully;
        // the norm is the cheap equivalent.
        // a · ā = N(a) ∈ Fp, i.e. the imaginary part vanishes.
        let a = Fp2::new(3, 5);
        let norm_product = a.mul(a.conjugate());
        assert_eq!(norm_product.im, Fp::ZERO);
        assert_eq!(norm_product.re, a.norm());
    }

    #[test]
    fn fp2_pow_matches_repeated_mul() {
        let a = Fp2::new(0xFFFF_FFFF, 0x1234_5678_9abc_def0 % P);
        let mut acc = Fp2::ONE;
        for _ in 0..37 {
            acc = acc.mul(a);
        }
        assert_eq!(a.pow(37), acc);
    }
}
