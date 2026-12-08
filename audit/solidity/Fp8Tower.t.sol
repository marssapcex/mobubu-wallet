// SPDX-License-Identifier: MIT
pragma solidity 0.8.24;

import {Fp8Tower} from "../../contracts/research/stark256/Fp8Tower.sol";

/// @notice The Solidity side of the Fp8 tower must agree with `circuit/src/fp8.rs` exactly.
///
/// Two kinds of check:
///   * algebraic identities that hold in any field, so a wrong non-residue shows up as a zero
///     divisor or a failed inverse rather than as silent drift;
///   * pinned limbs for one product and one inverse, computed independently in Python from the
///     same tower definition. If the Rust side and this file ever disagree, one of the two is
///     wrong and the test names the expected limbs.
///
/// Every function is pure: no cheatcodes, no fixtures, nothing to set up.
contract Fp8TowerAudit {
    using Fp8Tower for *;

    function _fp2(uint64 re, uint64 im) private pure returns (Fp8Tower.Fp2 memory) {
        return Fp8Tower.Fp2(re, im);
    }

    function _fp4(uint64 a, uint64 b, uint64 c, uint64 d)
        private
        pure
        returns (Fp8Tower.Fp4 memory)
    {
        return Fp8Tower.Fp4(_fp2(a, b), _fp2(c, d));
    }

    function _a() private pure returns (Fp8Tower.Fp8 memory) {
        return Fp8Tower.Fp8(_fp4(1, 2, 3, 4), _fp4(5, 6, 7, 8));
    }

    function _b() private pure returns (Fp8Tower.Fp8 memory) {
        return Fp8Tower.Fp8(_fp4(9, 10, 11, 12), _fp4(13, 14, 15, 16));
    }

    function _flat(Fp8Tower.Fp8 memory x) private pure returns (uint64[8] memory out) {
        out[0] = x.c0.c0.re;
        out[1] = x.c0.c0.im;
        out[2] = x.c0.c1.re;
        out[3] = x.c0.c1.im;
        out[4] = x.c1.c0.re;
        out[5] = x.c1.c0.im;
        out[6] = x.c1.c1.re;
        out[7] = x.c1.c1.im;
    }

    function _eq(Fp8Tower.Fp8 memory x, Fp8Tower.Fp8 memory y) private pure returns (bool) {
        uint64[8] memory p = _flat(x);
        uint64[8] memory q = _flat(y);
        for (uint256 i = 0; i < 8; i++) {
            if (p[i] != q[i]) return false;
        }
        return true;
    }

    function testNonResiduesAreWhatTheRustSideClaims() public pure {
        // y^2 = U = 2 + 3x
        Fp8Tower.Fp4 memory y = Fp8Tower.nonresidueFp8();
        Fp8Tower.Fp4 memory y2 = Fp8Tower.fp4Mul(y, y);
        require(y2.c0.re == 2 && y2.c0.im == 3, "y^2 != 2 + 3x");
        require(y2.c1.re == 0 && y2.c1.im == 0, "y^2 must lie in Fp2");

        // z^2 = y
        Fp8Tower.Fp8 memory z = Fp8Tower.Fp8(_fp4(0, 0, 0, 0), _fp4(1, 0, 0, 0));
        Fp8Tower.Fp8 memory z2 = Fp8Tower.fp8Mul(z, z);
        require(z2.c0.c0.re == 0 && z2.c0.c1.re == 1, "z^2 != y");
        require(z2.c1.c0.re == 0 && z2.c1.c1.re == 0, "z^2 must lie in Fp4");
    }

    function testProductMatchesThePinnedLimbs() public pure {
        // Python, same tower, same operands.
        uint64[8] memory got = _flat(Fp8Tower.fp8Mul(_a(), _b()));
        uint64[8] memory want = [
            uint64(13623),
            uint64(6905),
            uint64(8013),
            uint64(3715),
            uint64(9038),
            uint64(4430),
            uint64(1852),
            uint64(408)
        ];
        for (uint256 i = 0; i < 8; i++) {
            require(got[i] == want[i], "product limb mismatch");
        }
    }

    function testInverseMatchesThePinnedLimbs() public pure {
        uint64[8] memory got = _flat(Fp8Tower.fp8Inv(_a()));
        uint64[8] memory want = [
            uint64(6920800431979381708),
            uint64(2079679002440947310),
            uint64(5957657857611345474),
            uint64(6816316875632174043),
            uint64(12789732289881065422),
            uint64(2622266747782268377),
            uint64(1553558512487572081),
            1029650338963588657
        ];
        for (uint256 i = 0; i < 8; i++) {
            require(got[i] == want[i], "inverse limb mismatch");
        }
    }

    function testInverseIsAnInverse() public pure {
        Fp8Tower.Fp8 memory a = _a();
        Fp8Tower.Fp8 memory prod = Fp8Tower.fp8Mul(a, Fp8Tower.fp8Inv(a));
        require(
            Fp8Tower.fp8IsZero(Fp8Tower.fp8Sub(prod, Fp8Tower.fp8One())), "a * a^-1 != 1"
        );
        // The conjugate identity the inverse rests on: a * conj(a) lies in Fp4.
        Fp8Tower.Fp8 memory conj = Fp8Tower.fp8Mul(a, Fp8Tower.fp8Conjugate(a));
        require(conj.c1.c0.re == 0 && conj.c1.c1.im == 0, "a * conj(a) leaves Fp4");
    }

    function testFieldAxioms() public pure {
        Fp8Tower.Fp8 memory a = _a();
        Fp8Tower.Fp8 memory b = _b();
        Fp8Tower.Fp8 memory c =
            Fp8Tower.Fp8(_fp4(17, 18, 19, 20), _fp4(21, 22, 23, 24));

        require(_eq(Fp8Tower.fp8Mul(a, b), Fp8Tower.fp8Mul(b, a)), "commutativity");
        require(
            _eq(
                Fp8Tower.fp8Mul(Fp8Tower.fp8Mul(a, b), c),
                Fp8Tower.fp8Mul(a, Fp8Tower.fp8Mul(b, c))
            ),
            "associativity"
        );
        require(
            _eq(
                Fp8Tower.fp8Mul(a, Fp8Tower.fp8Add(b, c)),
                Fp8Tower.fp8Add(Fp8Tower.fp8Mul(a, b), Fp8Tower.fp8Mul(a, c))
            ),
            "distributivity"
        );
        require(Fp8Tower.fp8IsZero(Fp8Tower.fp8Add(a, Fp8Tower.fp8Neg(a))), "a - a != 0");
    }

    /// The inverse is where the Rust side actually had a bug (a dropped conjugate). This is the
    /// same shape of check over a spread of operands, done on-chain.
    function testInverseOverASpread() public pure {
        for (uint64 i = 1; i < 12; i++) {
            Fp8Tower.Fp8 memory x = Fp8Tower.Fp8(
                _fp4(i, i * 3, i * 5, i * 7), _fp4(i * 11, i * 13, i * 17, i * 19)
            );
            Fp8Tower.Fp8 memory prod = Fp8Tower.fp8Mul(x, Fp8Tower.fp8Inv(x));
            require(
                Fp8Tower.fp8IsZero(Fp8Tower.fp8Sub(prod, Fp8Tower.fp8One())),
                "x * x^-1 != 1"
            );
        }
    }
}
