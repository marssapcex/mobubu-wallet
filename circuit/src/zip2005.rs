//! ZIP 2005 note derivation — the hash-only half of *Ironwood quantum recoverability*.
//!
//! Scope, stated precisely because it is easy to overclaim:
//!
//! * **Implemented here:** `pre_rcm`, `rcm`, and the reduction of `rcm` into the Pallas
//!   scalar field (`ToScalar_Orchard`), exactly as ZIP 2005 §"Specification" defines them.
//!   This is what makes the note commitment *binding* against a discrete-log-breaking
//!   adversary.
//! * **Not implemented here, and cannot be without a Pallas implementation:**
//!   `NoteCommit` (Sinsemilla), `PRF^nf` / `Extract_P` for the nullifier, and the
//!   `ivk`/`pk_d`/`rivk_ext` key derivations. Those are elliptic-curve operations, not
//!   hash operations. See `recover.rs` for how that gap is represented instead of hidden.*
//!
//! Two different personalizations live in this crate and confusing them is the classic
//! bug. Zcash derives note randomness with `PRF^expand`, i.e. BLAKE2b-512 personalised with
//! `"Zcash_ExpandSeed"` (RFC 7693 parameter block, no prefix trick). This repo's own tree
//! uses `"hcmtrail-pq-v02" || tag`. A recovery proof that used the repo personalization
//! would produce values Zcash does not, and there is a test below that pins that apart.
//!
//! Provenance of every constant: `circuit/tools/gen_zip2005_vectors.py` computes them with
//! `hashlib.blake2b`, and the tests here pin the output. Nothing is hand-typed from memory.

use crate::blake2b512::{hash_tagged, Blake2b512, OUT_LEN};

/// Zcash's `PRF^expand` personalization. Exactly 16 bytes, as BLAKE2b requires.
pub const PERSONAL_ZCASH_EXPAND: &[u8; 16] = b"Zcash_ExpandSeed";

/// The domain byte that prefixes `pre_rcm` in the 0x03 (quantum-recoverable) note format.
pub const DOMAIN_PRE_RCM: u8 = 0x0B;

/// Tag used by this crate's re-hashed recovery tree leaf, `H(ρ ‖ cm★x)`.
///
/// Chosen from the 0x30 block so it cannot collide with the existing 0x00/0x01/0x02
/// Merkle tags or the 0x10/0x20 transcript and FRI tags.
pub const TAG_RECOVERY_LEAF: u8 = 0x30;

/// Length of `pre_rcm`: `1 + 32 + 32 + 8 + 32 + 32`.
pub const PRE_RCM_LEN: usize = 137;

/// `q` — the Pallas scalar field order, little-endian 64-bit limbs.
///
/// `0x40000000000000000000000000000000224698fc0994a8dd8c46eb2100000001`.
pub const Q_PALLAS: [u64; 4] = [
    0x8c46_eb21_0000_0001,
    0x2246_98fc_0994_a8dd,
    0x0000_0000_0000_0000,
    0x4000_0000_0000_0000,
];

/// `pre_rcm = [0x0B] ‖ repr_P(g_d) ‖ repr_P(pk_d) ‖ I2LEOSP_64(v) ‖ ρ ‖ I2LEOSP_256(ψ)`.
///
/// `g_d` and `pk_d` are the 32-byte compressed encodings of the diversifier point and the
/// recipient transmission key. They are *not* validated here: this function is a byte
/// layout, and the caller is responsible for having a real encoding.
#[must_use]
pub fn pre_rcm(g_d: &[u8; 32], pk_d: &[u8; 32], v: u64, rho: &[u8; 32], psi: &[u8; 32]) -> [u8; PRE_RCM_LEN] {
    let mut out = [0u8; PRE_RCM_LEN];
    out[0] = DOMAIN_PRE_RCM;
    out[1..33].copy_from_slice(g_d);
    out[33..65].copy_from_slice(pk_d);
    out[65..73].copy_from_slice(&v.to_le_bytes());
    out[73..105].copy_from_slice(rho);
    out[105..137].copy_from_slice(psi);
    out
}

/// `rcm = ToScalar_Orchard(PRF^expand_rseed(pre_rcm))` for the 0x03 note format.
///
/// Returns the raw 64-byte BLAKE2b-512 output; the scalar reduction is [`to_scalar_orchard`]
/// so that the two steps can be pinned separately against the generator script.
#[must_use]
pub fn derive_rcm(
    rseed: &[u8; 32],
    g_d: &[u8; 32],
    pk_d: &[u8; 32],
    v: u64,
    rho: &[u8; 32],
    psi: &[u8; 32],
) -> [u8; OUT_LEN] {
    let pre = pre_rcm(g_d, pk_d, v, rho, psi);
    let mut h = Blake2b512::with_personal(PERSONAL_ZCASH_EXPAND);
    h.update(rseed);
    h.update(&pre);
    h.finalize()
}

/// Leaf of the re-hashed commitment tree: `H_tag(0x30, ρ ‖ cm★x)`.
///
/// ZIP 2005 suggests folding `ρ` into the leaf when the tree is rebuilt, "it just removes
/// potential complications due to duplicate commitments for the same note". The result is
/// committed by the depth-32 tree in `merkle.rs` exactly like any other leaf input, so the
/// leaf of that tree is `H_tag(0x00, H_tag(0x30, ρ ‖ cm★x))` — a hash all the way down, which is
/// the whole point.
#[must_use]
pub fn recovery_leaf_data(rho: &[u8; 32], cm: &[u8; 32]) -> [u8; OUT_LEN] {
    let mut buf = [0u8; 64];
    buf[..32].copy_from_slice(rho);
    buf[32..].copy_from_slice(cm);
    hash_tagged(TAG_RECOVERY_LEAF, &buf)
}

/// `ToScalar_Orchard`: interpret 64 little-endian bytes as an integer and reduce mod `q`.
///
/// Bit-at-a-time double-and-reduce. `r < q < 2^255` before each shift, so `2r + bit < 2^256`
/// cannot overflow the four limbs, and `2r + bit < 2q` means a single conditional subtraction
/// per step is exact — no Barrett constant to get wrong, and each step is auditable by eye.
/// 512 iterations of four-limb arithmetic; it is not on any hot path.
#[must_use]
pub fn to_scalar_orchard(digest: &[u8; OUT_LEN]) -> [u64; 4] {
    let mut r = [0u64; 4];
    for bit_index in (0..512).rev() {
        let bit = u64::from((digest[bit_index / 8] >> (bit_index % 8)) & 1);
        let mut carry = bit;
        for limb in &mut r {
            let next = *limb >> 63;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
        debug_assert_eq!(carry, 0, "2r+bit must stay below 2^256");
        if ge(&r, &Q_PALLAS) {
            sub_assign(&mut r, &Q_PALLAS);
        }
    }
    r
}

/// `a >= b` for little-endian 64-bit limb arrays of equal length.
fn ge(a: &[u64; 4], b: &[u64; 4]) -> bool {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// `a -= b`, wrapping; only called when `a >= b`.
fn sub_assign(a: &mut [u64; 4], b: &[u64; 4]) {
    let mut borrow = 0u64;
    for i in 0..4 {
        let (d1, b1) = a[i].overflowing_sub(b[i]);
        let (d2, b2) = d1.overflowing_sub(borrow);
        a[i] = d2;
        borrow = u64::from(b1 | b2);
    }
    debug_assert_eq!(borrow, 0, "subtraction underflow");
}

#[cfg(test)]
mod tests {
    use super::*;

    // Generated by `python3 circuit/tools/gen_zip2005_vectors.py`. Re-run that script and
    // diff before changing any of these.
    const ANCHOR_DIGEST: &str =
        "882e9656611c8b1a3ed622321ee8a9d1533e2a3c7822852c42b8afc996f57383\
         fae3e82de366842451ec6ad2c7c2ce31913433e8049c91e82827a550140119bc";
    const ANCHOR_SCALAR: &str = "227c1dfc87eb700f5201b541156cbd3a7dbee199048bad0f37cbb082d0e556d0";
    const ALL_ONES_SCALAR: &str = "096d41af7ccfdaa97fae231004ccf59067bb433d891a16e3fc9678ff0000000e";

    fn hex32(fill: u8) -> [u8; 32] {
        [fill; 32]
    }

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Big-endian hex, matching Python's `hex(int)` output that the generator prints.
    /// Limb order and byte order are the two places this can silently go wrong, so the
    /// two tests below pin both.
    fn limbs_to_hex(limbs: &[u64; 4]) -> String {
        let mut bytes = [0u8; 32];
        for (i, limb) in limbs.iter().enumerate() {
            bytes[i * 8..(i + 1) * 8].copy_from_slice(&limb.to_le_bytes());
        }
        bytes.reverse();
        to_hex(&bytes)
    }

    #[test]
    fn q_pallas_limbs_match_the_published_modulus() {
        // Written out the other way round to catch a limb-order mistake, which is the
        // failure mode that silently makes every reduction wrong.
        assert_eq!(
            to_hex(&Q_PALLAS.iter().rev().flat_map(|l| l.to_be_bytes()).collect::<Vec<_>>()),
            "40000000000000000000000000000000224698fc0994a8dd8c46eb2100000001"
        );
    }

    #[test]
    fn pre_rcm_layout_is_the_zip_layout() {
        let pre = pre_rcm(&hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44));
        assert_eq!(pre.len(), PRE_RCM_LEN);
        assert_eq!(pre[0], DOMAIN_PRE_RCM);
        assert_eq!(&pre[1..33], &hex32(0x11));
        assert_eq!(&pre[65..73], &1000u64.to_le_bytes());
        assert_eq!(&pre[105..137], &hex32(0x44));
    }

    #[test]
    fn rcm_anchor_matches_hashlib() {
        let rseed: [u8; 32] = core::array::from_fn(|i| i as u8);
        let digest = derive_rcm(&rseed, &hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44));
        assert_eq!(to_hex(&digest), ANCHOR_DIGEST);
        assert_eq!(limbs_to_hex(&to_scalar_orchard(&digest)), ANCHOR_SCALAR);
    }

    #[test]
    fn to_scalar_edges() {
        assert_eq!(to_scalar_orchard(&[0u8; OUT_LEN]), [0u64; 4]);
        assert_eq!(limbs_to_hex(&to_scalar_orchard(&[0xff; OUT_LEN])), ALL_ONES_SCALAR);

        // q itself must reduce to zero, and q-1 must survive untouched.
        let mut q_bytes = [0u8; OUT_LEN];
        for (i, limb) in Q_PALLAS.iter().enumerate() {
            q_bytes[i * 8..(i + 1) * 8].copy_from_slice(&limb.to_le_bytes());
        }
        assert_eq!(to_scalar_orchard(&q_bytes), [0u64; 4]);

        let mut q_minus_one = q_bytes;
        q_minus_one[0] -= 1;
        assert_eq!(to_scalar_orchard(&q_minus_one), {
            let mut expected = Q_PALLAS;
            expected[0] -= 1;
            expected
        });
    }

    #[test]
    fn every_field_changes_rcm() {
        let rseed = hex32(0x01);
        let base = derive_rcm(&rseed, &hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44));

        let variants = [
            derive_rcm(&hex32(0x02), &hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44)),
            derive_rcm(&rseed, &hex32(0x12), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44)),
            derive_rcm(&rseed, &hex32(0x11), &hex32(0x23), 1000, &hex32(0x33), &hex32(0x44)),
            derive_rcm(&rseed, &hex32(0x11), &hex32(0x22), 1001, &hex32(0x33), &hex32(0x44)),
            derive_rcm(&rseed, &hex32(0x11), &hex32(0x22), 1000, &hex32(0x34), &hex32(0x44)),
            derive_rcm(&rseed, &hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x45)),
        ];
        for (i, variant) in variants.iter().enumerate() {
            assert_ne!(&base, variant, "field {i} does not affect rcm");
        }
    }

    #[test]
    fn zcash_personalization_is_not_the_repo_personalization() {
        // The bug this guards: hashing the same bytes with `hcmtrail-pq-v02`|tag instead of
        // `Zcash_ExpandSeed` produces a 64-byte value that looks perfectly plausible.
        let rseed = hex32(0x01);
        let pre = pre_rcm(&hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44));
        let mut wrong = Blake2b512::with_personal(&crate::blake2b512::tagged_personal(DOMAIN_PRE_RCM));
        wrong.update(&rseed);
        wrong.update(&pre);
        let wrong = wrong.finalize();
        let right = derive_rcm(&rseed, &hex32(0x11), &hex32(0x22), 1000, &hex32(0x33), &hex32(0x44));
        assert_ne!(right, wrong);
    }

    #[test]
    fn recovery_leaf_binds_rho_and_cm() {
        let a = recovery_leaf_data(&hex32(0x33), &hex32(0x01));
        let b = recovery_leaf_data(&hex32(0x34), &hex32(0x01));
        let c = recovery_leaf_data(&hex32(0x33), &hex32(0x02));
        let d = recovery_leaf_data(&hex32(0x01), &hex32(0x33));
        assert_ne!(a, b);
        assert_ne!(a, c);
        // Order matters: (ρ, cm) must not hash the same as (cm, ρ).
        assert_ne!(a, d);
    }
}
