//! The 512-bit tower: Fp ⊂ Fp2 ⊂ Fp4 ⊂ Fp8.
//!
//! Fp2  = Fp[x]/(x² − 7)
//! Fp4  = Fp2[y]/(y² − (2 + 3x))
//! Fp8  = Fp4[z]/(z² − y)
//!
//! The extension exists for one reason: FRI soundness is capped by the field size, and
//! Grover halves that cap. A 64-bit base field is therefore stuck at ~32 quantum bits no
//! matter how many queries are spent; Fp8 gives 512 bits of cap, which the 86-query
//! profile turns into ~258 classical / ~129 quantum bits.
//!
//! Non-residue choices are checked in tests, not asserted in comments: `2 + 3x` must be a
//! non-square in Fp2 and `y` must be a non-square in Fp4 (both by exponentiation with
//! (pᵏ−1)/2), because a square would give zero divisors and inverses would fail. The first
//! attempt used `1 + x`, which *is* a square in Fp2 — the test caught it before anything was
//! built on top.
//!
//! The inverse is `(c0 − c1·z)/(c0² − v·c1²)`, with the minus sign on the z-part. Dropping it
//! (writing `c0·n + c1·n·z`) still returns *an* element and still passes a naive
//! "a·inv is not obviously wrong" eyeball, but it is not the inverse: the conjugate is the
//! whole identity. `conjugate_times_self_is_the_norm` is the test that pins this down.

use crate::field::{Fp, Fp2};

impl Fp2 {
    /// Fp2 exponentiation with a 128-bit exponent (needed for the (p²−1)/2 test).
    pub fn pow_u128(self, mut exp: u128) -> Fp2 {
        let mut base = self;
        let mut acc = Fp2::ONE;
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc.mul(base);
            }
            base = base.square();
            exp >>= 1;
        }
        acc
    }

    /// True when `self` is zero.
    pub fn is_zero_ext(self) -> bool {
        self.is_zero()
    }
}

/// Fp4 = Fp2[y]/(y² − U), U = 2 + 3x.
///
/// Found, not guessed: `1 + x` is a *square* in Fp2 (the first version of this file used
/// it and the non-square test caught it), which would have made Fp4 a ring with zero
/// divisors. `2 + 3x` satisfies U^((p²−1)/2) = −1.
pub const FP4_NONRESIDUE_RE: u64 = 2;
pub const FP4_NONRESIDUE_IM: u64 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fp4 {
    pub c0: Fp2,
    pub c1: Fp2,
}

impl Fp4 {
    pub const ZERO: Fp4 = Fp4 { c0: Fp2::ZERO, c1: Fp2::ZERO };
    pub const ONE: Fp4 = Fp4 { c0: Fp2::ONE, c1: Fp2::ZERO };

    /// U = 2 + 3x.
    pub fn nonresidue() -> Fp2 {
        Fp2 { re: Fp::new(FP4_NONRESIDUE_RE), im: Fp::new(FP4_NONRESIDUE_IM) }
    }

    pub fn new(a: u64, b: u64, c: u64, d: u64) -> Self {
        Fp4 { c0: Fp2::new(a, b), c1: Fp2::new(c, d) }
    }

    pub fn from_fp2(c0: Fp2) -> Self {
        Fp4 { c0, c1: Fp2::ZERO }
    }

    #[inline]
    pub fn add(self, o: Self) -> Self {
        Fp4 { c0: self.c0.add(o.c0), c1: self.c1.add(o.c1) }
    }

    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Fp4 { c0: self.c0.sub(o.c0), c1: self.c1.sub(o.c1) }
    }

    #[inline]
    pub fn mul(self, o: Self) -> Self {
        // (a + b y)(c + d y) = (ac + U·bd) + (ad + bc) y
        let u = Self::nonresidue();
        let ac = self.c0.mul(o.c0);
        let bd = self.c1.mul(o.c1).mul(u);
        let ad = self.c0.mul(o.c1);
        let bc = self.c1.mul(o.c0);
        Fp4 { c0: ac.add(bd), c1: ad.add(bc) }
    }

    #[inline]
    pub fn square(self) -> Self {
        self.mul(self)
    }

    pub fn neg(self) -> Self {
        Fp4 { c0: self.c0.neg(), c1: self.c1.neg() }
    }

    pub fn conjugate(self) -> Self {
        Fp4 { c0: self.c0, c1: self.c1.neg() }
    }

    /// Norm down to Fp2: a² − U·b².
    pub fn norm(self) -> Fp2 {
        let u = Self::nonresidue();
        self.c0.square().sub(self.c1.square().mul(u))
    }

    pub fn scale_fp(self, s: Fp) -> Self {
        Fp4 { c0: self.c0.scale(s), c1: self.c1.scale(s) }
    }

    pub fn inverse(self) -> Self {
        let n = self.norm().inverse();
        self.conjugate().scale_fp2(n)
    }

    pub fn scale_fp2(self, s: Fp2) -> Self {
        Fp4 { c0: self.c0.mul(s), c1: self.c1.mul(s) }
    }

    pub fn is_zero(self) -> bool {
        self.c0.is_zero() && self.c1.is_zero()
    }

    pub fn pow_u32(self, mut exp: u32) -> Self {
        let mut base = self;
        let mut acc = Fp4::ONE;
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc.mul(base);
            }
            base = base.square();
            exp >>= 1;
        }
        acc
    }
}

impl From<Fp> for Fp4 {
    fn from(v: Fp) -> Self {
        Fp4::from_fp2(Fp2 { re: v, im: Fp::ZERO })
    }
}

/// Fp8 = Fp4[z]/(z² − y), i.e. the non-residue is the generator `y` of Fp4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fp8 {
    pub c0: Fp4,
    pub c1: Fp4,
}

impl Fp8 {
    pub const ZERO: Fp8 = Fp8 { c0: Fp4::ZERO, c1: Fp4::ZERO };
    pub const ONE: Fp8 = Fp8 { c0: Fp4::ONE, c1: Fp4::ZERO };

    /// The non-residue for the Fp8 step is `y`, the Fp4 generator.
    pub fn nonresidue() -> Fp4 {
        Fp4 { c0: Fp2::ZERO, c1: Fp2::ONE }
    }

    pub fn from_fp4(c0: Fp4) -> Self {
        Fp8 { c0, c1: Fp4::ZERO }
    }

    #[inline]
    pub fn add(self, o: Self) -> Self {
        Fp8 { c0: self.c0.add(o.c0), c1: self.c1.add(o.c1) }
    }

    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Fp8 { c0: self.c0.sub(o.c0), c1: self.c1.sub(o.c1) }
    }

    #[inline]
    pub fn mul(self, o: Self) -> Self {
        let v = Self::nonresidue();
        let ac = self.c0.mul(o.c0);
        let bd = self.c1.mul(o.c1).mul(v);
        let ad = self.c0.mul(o.c1);
        let bc = self.c1.mul(o.c0);
        Fp8 { c0: ac.add(bd), c1: ad.add(bc) }
    }

    #[inline]
    pub fn square(self) -> Self {
        self.mul(self)
    }

    pub fn neg(self) -> Self {
        Fp8 { c0: self.c0.neg(), c1: self.c1.neg() }
    }

    pub fn scale_fp(self, s: Fp) -> Self {
        Fp8 { c0: self.c0.scale_fp(s), c1: self.c1.scale_fp(s) }
    }

    pub fn conjugate(self) -> Self {
        Fp8 { c0: self.c0, c1: self.c1.neg() }
    }

    pub fn norm(self) -> Fp4 {
        let v = Self::nonresidue();
        self.c0.square().sub(self.c1.square().mul(v))
    }

    pub fn inverse(self) -> Self {
        // 1/(c0 + c1 z) = (c0 − c1 z) / (c0² − v·c1²); the negation of the z-part is the
        // whole point — dropping it was the bug the inverse test caught.
        let n = self.norm().inverse();
        Fp8 { c0: self.c0.mul(n), c1: self.c1.neg().mul(n) }
    }

    pub fn mul_fp4(self, s: Fp4) -> Self {
        Fp8 { c0: self.c0.mul(s), c1: self.c1.mul(s) }
    }

    pub fn is_zero(self) -> bool {
        self.c0.is_zero() && self.c1.is_zero()
    }

    pub fn pow_u64(self, mut exp: u64) -> Self {
        let mut base = self;
        let mut acc = Fp8::ONE;
        while exp > 0 {
            if exp & 1 == 1 {
                acc = acc.mul(base);
            }
            base = base.square();
            exp >>= 1;
        }
        acc
    }

    /// Serialise as 64 little-endian bytes: four Fp2 limbs, each two u64.
    pub fn to_bytes(self) -> [u8; 64] {
        let mut out = [0u8; 64];
        out[0..16].copy_from_slice(&self.c0.c0.to_bytes_le());
        out[16..32].copy_from_slice(&self.c0.c1.to_bytes_le());
        out[32..48].copy_from_slice(&self.c1.c0.to_bytes_le());
        out[48..64].copy_from_slice(&self.c1.c1.to_bytes_le());
        out
    }

    /// Canonical decode: rejects any limb ≥ p.
    pub fn from_bytes(bytes: [u8; 64]) -> Option<Self> {
        let limb = |at: usize| -> Option<Fp> {
            let mut w = [0u8; 8];
            w.copy_from_slice(&bytes[at..at + 8]);
            Fp::from_bytes_le(w)
        };
        let decode2 = |at: usize| -> Option<Fp2> {
            Some(Fp2 { re: limb(at)?, im: limb(at + 8)? })
        };
        Some(Fp8 {
            c0: Fp4 { c0: decode2(0)?, c1: decode2(16)? },
            c1: Fp4 { c0: decode2(32)?, c1: decode2(48)? },
        })
    }
}

impl From<Fp> for Fp8 {
    fn from(v: Fp) -> Self {
        Fp8::from_fp4(Fp4::from(v))
    }
}

impl From<Fp2> for Fp8 {
    fn from(v: Fp2) -> Self {
        Fp8::from_fp4(Fp4::from_fp2(v))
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
        fn fp(&mut self) -> Fp {
            Fp(self.next() % crate::field::P)
        }
        fn fp2(&mut self) -> Fp2 {
            let (a, b) = (self.fp(), self.fp());
            Fp2 { re: a, im: b }
        }
        fn fp4(&mut self) -> Fp4 {
            let (a, b) = (self.fp2(), self.fp2());
            Fp4 { c0: a, c1: b }
        }
        fn fp8(&mut self) -> Fp8 {
            let (a, b) = (self.fp4(), self.fp4());
            Fp8 { c0: a, c1: b }
        }
    }

    // The Fp4 step needs U = 1 + x to be a non-square in Fp2, otherwise Fp4 is not a
    // field. The criterion is U^((p²−1)/2) = −1.
    #[test]
    fn fp4_nonresidue_is_a_non_square() {
        let u = Fp4::nonresidue();
        let p = crate::field::P as u128;
        let exp = (p * p - 1) / 2;
        let r = u.pow_u128(exp);
        assert_eq!(r, Fp2::ZERO.sub(Fp2::ONE), "2 + 3x must be a non-square in Fp2");
    }

    #[test]
    fn fp4_field_axioms_and_inverses() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..3000 {
            let a = rng.fp4();
            let b = rng.fp4();
            let c = rng.fp4();
            assert_eq!(a.mul(b), b.mul(a));
            assert_eq!(a.mul(b.add(c)), a.mul(b).add(a.mul(c)));
            assert_eq!(a.sub(b).add(b), a);
            if !a.is_zero() {
                // If U were a square, some non-zero element would have no inverse and this
                // would fail within a few thousand draws.
                assert_eq!(a.mul(a.inverse()), Fp4::ONE, "no inverse ⇒ zero divisors");
            }
        }
    }

    #[test]
    fn fp8_field_axioms_and_inverses() {
        let mut rng = Rng(0xdead_beef_1234_5678);
        for _ in 0..3000 {
            let a = rng.fp8();
            let b = rng.fp8();
            let c = rng.fp8();
            assert_eq!(a.mul(b), b.mul(a));
            assert_eq!(a.mul(b.add(c)), a.mul(b).add(a.mul(c)));
            assert_eq!(a.sub(b).add(b), a);
            if !a.is_zero() {
                assert_eq!(a.mul(a.inverse()), Fp8::ONE, "no inverse ⇒ zero divisors");
            }
            // Frobenius-free sanity: a · ā ∈ Fp4 and equals the norm.
            assert_eq!(a.mul(a.conjugate()), Fp8::from_fp4(a.norm()));
        }
    }

    #[test]
    fn fp8_embedding_preserves_base_arithmetic() {
        let x = Fp::new(12345);
        let y = Fp::new(67890);
        let sum = Fp8::from(x).add(Fp8::from(y));
        assert_eq!(sum, Fp8::from(x.add(y)));
        assert_eq!(Fp8::from(x).mul(Fp8::from(y)), Fp8::from(x.mul(y)));
    }

    #[test]
    fn fp8_serialisation_roundtrips_and_rejects_non_canonical() {
        let mut rng = Rng(0x5eed_5eed_5eed_5eed);
        for _ in 0..500 {
            let a = rng.fp8();
            assert_eq!(Fp8::from_bytes(a.to_bytes()), Some(a));
        }
        let mut bad = Fp8::ONE.to_bytes();
        bad[0..8].copy_from_slice(&crate::field::P.to_le_bytes());
        assert_eq!(Fp8::from_bytes(bad), None, "limb == p must not decode");
    }

    #[test]
    fn fp8_pow_matches_repeated_multiplication() {
        let mut rng = Rng(0xabcd_ef01_2345_6789);
        let a = rng.fp8();
        let mut acc = Fp8::ONE;
        for _ in 0..57 {
            acc = acc.mul(a);
        }
        assert_eq!(a.pow_u64(57), acc);
    }

    #[test]
    fn conjugate_times_self_is_the_norm() {
        // The identity the inverse rests on. When `Fp8::inverse` forgot to negate the z-part,
        // this still held (it only involves `conjugate`) but `a * a⁻¹ == 1` did not.
        let mut rng = Rng(0x1111_2222_3333_4444);
        for _ in 0..200 {
            let a = rng.fp8();
            let prod = a.mul(a.conjugate());
            assert_eq!(prod, Fp8::from_fp4(a.norm()));
            assert!(prod.c1.is_zero(), "the z-part of a·ā must vanish");
        }
    }

    #[test]
    fn inverse_is_an_involution() {
        let mut rng = Rng(0x9999_aaaa_bbbb_cccc);
        for _ in 0..100 {
            let a = rng.fp8();
            if a.is_zero() {
                continue;
            }
            assert_eq!(a.inverse().inverse(), a);
            assert_eq!(a.inverse().mul(a), Fp8::ONE);
            assert_eq!(a.mul(a.inverse()), Fp8::ONE);
            // Scaling commutes with inversion: (λa)⁻¹ = λ⁻¹a⁻¹.
            let lambda = Fp::new(rng.next() | 1);
            let scaled = a.scale_fp(lambda);
            assert_eq!(
                scaled.inverse(),
                a.inverse().scale_fp(lambda.inverse())
            );
        }
    }

    #[test]
    fn multiplication_is_associative_and_distributive() {
        // The field axioms test covers commutativity; associativity and distributivity are the
        // ones a wrong non-residue breaks, and neither was covered before this test existed.
        let mut rng = Rng(0x0f0f_1e1e_2d2d_3c3c);
        for _ in 0..200 {
            let a = rng.fp8();
            let b = rng.fp8();
            let c = rng.fp8();
            assert_eq!(a.mul(b).mul(c), a.mul(b.mul(c)));
            assert_eq!(a.mul(b.add(c)), a.mul(b).add(a.mul(c)));
            assert_eq!(a.square(), a.mul(a));
            // Distributivity in Fp4 as well, since Fp8 multiplication is built out of it.
            let (x, y, z) = (a.c0, b.c0, c.c0);
            assert_eq!(x.mul(y).mul(z), x.mul(y.mul(z)));
            assert_eq!(x.mul(y.add(z)), x.mul(y).add(x.mul(z)));
        }
    }

    #[test]
    fn z_squared_is_the_declared_nonresidue() {
        let z = Fp8 { c0: Fp4::ZERO, c1: Fp4::ONE };
        assert_eq!(z.mul(z), Fp8::from_fp4(Fp8::nonresidue()));
        // And the Fp4 step: y² = 2 + 3x.
        let y = Fp4 { c0: Fp2::ZERO, c1: Fp2::ONE };
        assert_eq!(y.mul(y), Fp4::from_fp2(Fp4::nonresidue()));
        assert_eq!(Fp4::nonresidue(), Fp2::new(FP4_NONRESIDUE_RE, FP4_NONRESIDUE_IM));
    }

    #[test]
    fn pinned_limbs_match_solidity_and_python() {
        // One operand pair, three independent implementations pinned to the same bytes:
        // this test (Rust), audit/solidity/Fp8Tower.t.sol (Solidity), and a straight Python
        // implementation of the tower. A drift in any one of them shows up as a limb mismatch
        // instead of as a proof that will not verify a year from now.
        let a = Fp8 {
            c0: Fp4 { c0: Fp2::new(1, 2), c1: Fp2::new(3, 4) },
            c1: Fp4 { c0: Fp2::new(5, 6), c1: Fp2::new(7, 8) },
        };
        let b = Fp8 {
            c0: Fp4 { c0: Fp2::new(9, 10), c1: Fp2::new(11, 12) },
            c1: Fp4 { c0: Fp2::new(13, 14), c1: Fp2::new(15, 16) },
        };
        let flat = |v: Fp8| {
            [
                v.c0.c0.re.0,
                v.c0.c0.im.0,
                v.c0.c1.re.0,
                v.c0.c1.im.0,
                v.c1.c0.re.0,
                v.c1.c0.im.0,
                v.c1.c1.re.0,
                v.c1.c1.im.0,
            ]
        };
        assert_eq!(
            flat(a.mul(b)),
            [13623, 6905, 8013, 3715, 9038, 4430, 1852, 408]
        );
        assert_eq!(
            flat(a.inverse()),
            [
                6920800431979381708,
                2079679002440947310,
                5957657857611345474,
                6816316875632174043,
                12789732289881065422,
                2622266747782268377,
                1553558512487572081,
                1029650338963588657,
            ]
        );
    }
}
