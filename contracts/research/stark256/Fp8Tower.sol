// SPDX-License-Identifier: MIT
pragma solidity 0.8.24;

/// @title Fp8 tower over Goldilocks
/// @notice Solidity mirror of `circuit/src/fp8.rs`. Same tower, same non-residues:
///
///   Fp  = Goldilocks, p = 2^64 - 2^32 + 1
///   Fp2 = Fp[x]/(x^2 - 7)
///   Fp4 = Fp2[y]/(y^2 - (2 + 3x))
///   Fp8 = Fp4[z]/(z^2 - y)
///
/// The point of this file is that the on-chain verifier and the Rust prover must agree on the
/// arithmetic *bit for bit*. Every constant here is a commitment: if `NONRESIDUE_FP4` changes,
/// every proof ever made is unverifiable, so `audit/solidity/Fp8Tower.t.sol` pins the values that
/// `circuit/src/fp8.rs` also pins, including a cross-checked inverse computed independently in
/// Python.
///
/// Inversion goes through the tower (conjugate divided by the norm) rather than Fermat over the
/// 512-bit field: three 64-bit exponentiations instead of one 512-bit one. The FRI verifier must
/// still avoid inverting per step — see `docs/PQ-PROFILE.md` §5b for the accumulated-omega rule.
library Fp8Tower {
    /// Goldilocks prime.
    uint64 internal constant P = 0xFFFF_FFFF_0000_0001;

    /// Non-residue of Fp2, U = 2 + 3x, verified non-square by (p^2-1)/2 exponentiation off-chain.
    uint64 internal constant NONRESIDUE_FP4_RE = 2;
    uint64 internal constant NONRESIDUE_FP4_IM = 3;

    struct Fp2 {
        uint64 re;
        uint64 im;
    }

    struct Fp4 {
        Fp2 c0;
        Fp2 c1;
    }

    struct Fp8 {
        Fp4 c0;
        Fp4 c1;
    }

    // ---------------------------------------------------------------- Fp

    function fpAdd(uint64 a, uint64 b) internal pure returns (uint64) {
        return uint64((uint256(a) + b) % P);
    }

    function fpSub(uint64 a, uint64 b) internal pure returns (uint64) {
        return uint64((uint256(a) + P - b) % P);
    }

    function fpMul(uint64 a, uint64 b) internal pure returns (uint64) {
        return uint64(mulmod(a, b, P));
    }

    function fpNeg(uint64 a) internal pure returns (uint64) {
        return a == 0 ? 0 : uint64(P - a);
    }

    /// a^(p-2), 64 squarings. Only used inside the tower inverses.
    function fpInv(uint64 a) internal pure returns (uint64) {
        require(a != 0, "Fp: inverse of zero");
        uint64 result = 1;
        uint64 base = a;
        uint256 e = uint256(P) - 2;
        while (e != 0) {
            if (e & 1 == 1) result = fpMul(result, base);
            base = fpMul(base, base);
            e >>= 1;
        }
        return result;
    }

    // ---------------------------------------------------------------- Fp2

    function fp2Add(Fp2 memory a, Fp2 memory b) internal pure returns (Fp2 memory) {
        return Fp2(fpAdd(a.re, b.re), fpAdd(a.im, b.im));
    }

    function fp2Sub(Fp2 memory a, Fp2 memory b) internal pure returns (Fp2 memory) {
        return Fp2(fpSub(a.re, b.re), fpSub(a.im, b.im));
    }

    function fp2Mul(Fp2 memory a, Fp2 memory b) internal pure returns (Fp2 memory) {
        uint64 ac = fpMul(a.re, b.re);
        uint64 bd = fpMul(a.im, b.im);
        return Fp2(
            fpAdd(ac, fpMul(7, bd)), // x^2 = 7
            fpAdd(fpMul(a.re, b.im), fpMul(a.im, b.re))
        );
    }

    function fp2Neg(Fp2 memory a) internal pure returns (Fp2 memory) {
        return Fp2(fpNeg(a.re), fpNeg(a.im));
    }

    function fp2Inv(Fp2 memory a) internal pure returns (Fp2 memory) {
        uint64 n = fpSub(fpMul(a.re, a.re), fpMul(7, fpMul(a.im, a.im)));
        uint64 ni = fpInv(n);
        return Fp2(fpMul(a.re, ni), fpNeg(fpMul(a.im, ni)));
    }

    // ---------------------------------------------------------------- Fp4

    function nonresidueFp4() internal pure returns (Fp2 memory) {
        return Fp2(NONRESIDUE_FP4_RE, NONRESIDUE_FP4_IM);
    }

    function fp4Add(Fp4 memory a, Fp4 memory b) internal pure returns (Fp4 memory) {
        return Fp4(fp2Add(a.c0, b.c0), fp2Add(a.c1, b.c1));
    }

    function fp4Sub(Fp4 memory a, Fp4 memory b) internal pure returns (Fp4 memory) {
        return Fp4(fp2Sub(a.c0, b.c0), fp2Sub(a.c1, b.c1));
    }

    function fp4Mul(Fp4 memory a, Fp4 memory b) internal pure returns (Fp4 memory) {
        Fp2 memory ac = fp2Mul(a.c0, b.c0);
        Fp2 memory bd = fp2Mul(a.c1, b.c1);
        Fp2 memory cross = fp2Add(fp2Mul(a.c0, b.c1), fp2Mul(a.c1, b.c0));
        return Fp4(fp2Add(ac, fp2Mul(bd, nonresidueFp4())), cross);
    }

    function fp4Neg(Fp4 memory a) internal pure returns (Fp4 memory) {
        return Fp4(fp2Neg(a.c0), fp2Neg(a.c1));
    }

    function fp4Norm(Fp4 memory a) internal pure returns (Fp2 memory) {
        return fp2Sub(fp2Mul(a.c0, a.c0), fp2Mul(fp2Mul(a.c1, a.c1), nonresidueFp4()));
    }

    function fp4Inv(Fp4 memory a) internal pure returns (Fp4 memory) {
        Fp2 memory ni = fp2Inv(fp4Norm(a));
        return Fp4(fp2Mul(a.c0, ni), fp2Mul(fp2Neg(a.c1), ni));
    }

    // ---------------------------------------------------------------- Fp8

    /// y itself, the non-residue of the Fp8 step: z^2 = y.
    function nonresidueFp8() internal pure returns (Fp4 memory) {
        return Fp4(Fp2(0, 0), Fp2(1, 0));
    }

    function fp8Add(Fp8 memory a, Fp8 memory b) internal pure returns (Fp8 memory) {
        return Fp8(fp4Add(a.c0, b.c0), fp4Add(a.c1, b.c1));
    }

    function fp8Sub(Fp8 memory a, Fp8 memory b) internal pure returns (Fp8 memory) {
        return Fp8(fp4Sub(a.c0, b.c0), fp4Sub(a.c1, b.c1));
    }

    function fp8Mul(Fp8 memory a, Fp8 memory b) internal pure returns (Fp8 memory) {
        Fp4 memory ac = fp4Mul(a.c0, b.c0);
        Fp4 memory bd = fp4Mul(a.c1, b.c1);
        Fp4 memory cross = fp4Add(fp4Mul(a.c0, b.c1), fp4Mul(a.c1, b.c0));
        return Fp8(fp4Add(ac, fp4Mul(bd, nonresidueFp8())), cross);
    }

    function fp8Neg(Fp8 memory a) internal pure returns (Fp8 memory) {
        return Fp8(fp4Neg(a.c0), fp4Neg(a.c1));
    }

    function fp8Conjugate(Fp8 memory a) internal pure returns (Fp8 memory) {
        return Fp8(a.c0, fp4Neg(a.c1));
    }

    function fp8Norm(Fp8 memory a) internal pure returns (Fp4 memory) {
        return fp4Sub(fp4Mul(a.c0, a.c0), fp4Mul(fp4Mul(a.c1, a.c1), nonresidueFp8()));
    }

    /// (c0 - c1 z) / (c0^2 - z^2 c1^2). The minus sign on the z part is the whole identity;
    /// dropping it still yields a field element and still "looks like" an inverse.
    function fp8Inv(Fp8 memory a) internal pure returns (Fp8 memory) {
        Fp4 memory ni = fp4Inv(fp8Norm(a));
        return Fp8(fp4Mul(a.c0, ni), fp4Mul(fp4Neg(a.c1), ni));
    }

    function fp8One() internal pure returns (Fp8 memory) {
        return Fp8(Fp4(Fp2(1, 0), Fp2(0, 0)), Fp4(Fp2(0, 0), Fp2(0, 0)));
    }

    function fp8IsZero(Fp8 memory a) internal pure returns (bool) {
        return a.c0.c0.re == 0 && a.c0.c0.im == 0 && a.c0.c1.re == 0 && a.c0.c1.im == 0
            && a.c1.c0.re == 0 && a.c1.c0.im == 0 && a.c1.c1.re == 0 && a.c1.c1.im == 0;
    }
}
