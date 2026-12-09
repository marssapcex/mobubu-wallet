//! Canonical wire encoding for the ZIP 2005 recovery statement.
//!
//! A statement that cannot be serialised unambiguously cannot be audited, and two
//! implementations that disagree about byte order will disagree about the transcript and
//! therefore about the proof. So the encoding is fixed here, once, with golden tests, and
//! everything else — the CLI, the vector checker, and the AIR that does not exist yet —
//! reads and writes through these functions.
//!
//! Layout, all integers little-endian (matching `I2LEOSP` in the Zcash spec):
//!
//! ```text
//! public inputs, 128 bytes, fixed length
//!   0..64    anchor          (BLAKE2b-512 digest, our re-hashed tree root)
//!   64..96   rk
//!   96..128  nf
//!
//! witness, 2354 bytes at depth 32
//!   0        version, = 1
//!   1..33    rseed
//!   33..65   g_d
//!   65..97   pk_d
//!   97..105  v
//!   105..137 rho
//!   137..169 psi
//!   169..233 rcm
//!   233..265 cm
//!   265..273 index
//!   273      depth, must be 32
//!   274..    depth × (sibling[64] ‖ direction[1]), bottom-up
//! ```
//!
//! There is no field-tagging and no optional field: a decoder that accepts a short, long or
//! differently-ordered document is a decoder that accepts two different statements for the
//! same bytes. Both decoders are exact-length and reject trailing data.
//!
//! Two digests bind the encoding, under tags chosen so they cannot collide with the tree
//! (`0x00`/`0x01`/`0x02`), the recovery leaf (`0x30`) or the transcript/FRI tags
//! (`0x10`/`0x20`):
//!
//! * `statement_digest` = `H_tag(0x31, public inputs)` — the value a proof must commit to.
//! * `witness_commitment` = `H_tag(0x32, witness)` — lets a prover bind to a witness without
//!   revealing it, and lets a test prove that a one-byte change really did change something.
//!
//! `H_tag(t, x)` is BLAKE2b-512 with the 16-byte personalization `"hcmtrail-pq-v02" ‖ t`, i.e.
//! the tag lives in the **parameter block**, not at the front of the message; see
//! `blake2b512::hash_tagged`. An earlier revision of these comments wrote `H(0x31 ‖ x)`, which
//! would put the tag in the message; the two are different functions, and only the
//! personalization form matches the pinned vectors.

use crate::blake2b512::{hash_tagged, OUT_LEN};
use crate::merkle::{Digest, DEPTH};
use crate::recover::{PublicInputs, Witness};

/// Tag for `H(public inputs)`.
pub const TAG_STATEMENT: u8 = 0x31;
/// Tag for `H(witness)`, a hiding-free commitment used for binding and testing only.
pub const TAG_WITNESS: u8 = 0x32;

/// Encoded length of [`PublicInputs`]: `64 + 32 + 32`.
pub const PUBLIC_INPUTS_LEN: usize = 128;
/// Bytes before the path: version + six fields + rcm + cm + index + depth.
pub const WITNESS_HEADER_LEN: usize = 274;
/// Encoded length of one path element: sibling digest plus its direction bit.
pub const PATH_ELEMENT_LEN: usize = OUT_LEN + 1;
/// Encoded length of a [`Witness`] at [`DEPTH`].
pub const WITNESS_LEN: usize = WITNESS_HEADER_LEN + DEPTH * PATH_ELEMENT_LEN;

/// Wire format version. Bumping this changes no hash on its own, but a decoder that accepts
/// two versions accepts two statements for one proof.
pub const WIRE_VERSION: u8 = 1;

/// Why a byte string is not a valid encoding of a statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    /// The version byte is not [`WIRE_VERSION`].
    BadVersion(u8),
    /// The depth byte is not [`DEPTH`].
    BadDepth(u8),
    /// An input was the wrong length: `(expected, got)`.
    Length { expected: usize, got: usize },
    /// A direction byte was neither 0 nor 1. Storing `bool` as `0xff` would be a second
    /// encoding of the same path, and a proof system must not have two encodings of one
    /// statement.
    BadDirection(u8),
    /// Hex input with an odd length or a non-hex character, at byte offset `at`.
    BadHex { at: usize },
    /// `index` does not fit in a tree of depth 32. Without this, one statement has 2^32
    /// encodings: the top half of the `u64` index is read by nothing.
    IndexOutOfRange(u64),
}

impl core::fmt::Display for WireError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BadVersion(v) => write!(f, "unknown wire version {v}"),
            Self::BadDepth(d) => write!(f, "depth {d} is not {DEPTH}"),
            Self::Length { expected, got } => write!(f, "expected {expected} bytes, got {got}"),
            Self::BadDirection(b) => write!(f, "direction byte {b:#04x} is not 0 or 1"),
            Self::BadHex { at } => write!(f, "bad hex at byte offset {at}"),
            Self::IndexOutOfRange(index) => {
                write!(f, "index {index} does not fit in a depth-{DEPTH} tree")
            }
        }
    }
}

impl std::error::Error for WireError {}

/// Canonical bytes of the public inputs.
#[must_use]
pub fn encode_public_inputs(pi: &PublicInputs) -> [u8; PUBLIC_INPUTS_LEN] {
    let mut out = [0u8; PUBLIC_INPUTS_LEN];
    out[..OUT_LEN].copy_from_slice(&pi.anchor);
    out[OUT_LEN..OUT_LEN + 32].copy_from_slice(&pi.rk);
    out[OUT_LEN + 32..].copy_from_slice(&pi.nf);
    out
}

/// Decode [`PublicInputs`], rejecting anything that is not exactly [`PUBLIC_INPUTS_LEN`].
pub fn decode_public_inputs(bytes: &[u8]) -> Result<PublicInputs, WireError> {
    if bytes.len() != PUBLIC_INPUTS_LEN {
        return Err(WireError::Length { expected: PUBLIC_INPUTS_LEN, got: bytes.len() });
    }
    let mut anchor = [0u8; OUT_LEN];
    anchor.copy_from_slice(&bytes[..OUT_LEN]);
    let mut rk = [0u8; 32];
    rk.copy_from_slice(&bytes[OUT_LEN..OUT_LEN + 32]);
    let mut nf = [0u8; 32];
    nf.copy_from_slice(&bytes[OUT_LEN + 32..]);
    Ok(PublicInputs { anchor, rk, nf })
}

/// `H_tag(0x31, public inputs)`. This is what a proof commits to; it is not an anchor.
#[must_use]
pub fn statement_digest(pi: &PublicInputs) -> Digest {
    hash_tagged(TAG_STATEMENT, &encode_public_inputs(pi))
}

/// Canonical bytes of the witness.
#[must_use]
pub fn encode_witness(w: &Witness) -> Vec<u8> {
    let mut out = Vec::with_capacity(WITNESS_LEN);
    out.push(WIRE_VERSION);
    out.extend_from_slice(&w.rseed);
    out.extend_from_slice(&w.g_d);
    out.extend_from_slice(&w.pk_d);
    out.extend_from_slice(&w.v.to_le_bytes());
    out.extend_from_slice(&w.rho);
    out.extend_from_slice(&w.psi);
    out.extend_from_slice(&w.rcm);
    out.extend_from_slice(&w.cm);
    out.extend_from_slice(&(w.index as u64).to_le_bytes());
    out.push(w.path.len() as u8);
    for (sibling, is_right) in &w.path {
        out.extend_from_slice(sibling);
        out.push(u8::from(*is_right));
    }
    out
}

/// Decode a witness. Strict: version, depth, direction bytes and total length are all
/// checked, so one statement has exactly one encoding.
pub fn decode_witness(bytes: &[u8]) -> Result<Witness, WireError> {
    if bytes.len() < WITNESS_HEADER_LEN {
        return Err(WireError::Length { expected: WITNESS_HEADER_LEN, got: bytes.len() });
    }
    if bytes[0] != WIRE_VERSION {
        return Err(WireError::BadVersion(bytes[0]));
    }
    let depth = bytes[WITNESS_HEADER_LEN - 1];
    if usize::from(depth) != DEPTH {
        return Err(WireError::BadDepth(depth));
    }
    let expected = WITNESS_HEADER_LEN + DEPTH * PATH_ELEMENT_LEN;
    if bytes.len() != expected {
        return Err(WireError::Length { expected, got: bytes.len() });
    }

    let mut cursor = 1usize;
    let take32 = |cursor: &mut usize| {
        let mut out = [0u8; 32];
        out.copy_from_slice(&bytes[*cursor..*cursor + 32]);
        *cursor += 32;
        out
    };
    let rseed = take32(&mut cursor);
    let g_d = take32(&mut cursor);
    let pk_d = take32(&mut cursor);
    let mut v_bytes = [0u8; 8];
    v_bytes.copy_from_slice(&bytes[cursor..cursor + 8]);
    let v = u64::from_le_bytes(v_bytes);
    cursor += 8;
    let rho = take32(&mut cursor);
    let psi = take32(&mut cursor);
    let mut rcm = [0u8; OUT_LEN];
    rcm.copy_from_slice(&bytes[cursor..cursor + OUT_LEN]);
    cursor += OUT_LEN;
    let cm = take32(&mut cursor);
    let mut index_bytes = [0u8; 8];
    index_bytes.copy_from_slice(&bytes[cursor..cursor + 8]);
    let index64 = u64::from_le_bytes(index_bytes);
    if index64 >= 1 << DEPTH {
        return Err(WireError::IndexOutOfRange(index64));
    }
    let index = index64 as usize;
    cursor += 8;
    // The depth byte sits between `index` and the path; it was validated at the top, so skip
    // it rather than re-reading it. Getting this wrong shifts every sibling by one byte, which
    // the round-trip test below caught the first time it ran.
    cursor += 1;
    debug_assert_eq!(cursor, WITNESS_HEADER_LEN);

    let mut path = Vec::with_capacity(DEPTH);
    for _ in 0..DEPTH {
        let mut sibling = [0u8; OUT_LEN];
        sibling.copy_from_slice(&bytes[cursor..cursor + OUT_LEN]);
        cursor += OUT_LEN;
        let direction = bytes[cursor];
        cursor += 1;
        match direction {
            0 => path.push((sibling, false)),
            1 => path.push((sibling, true)),
            other => return Err(WireError::BadDirection(other)),
        }
    }

    Ok(Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index, path })
}

/// `H_tag(0x32, witness)`. Binding only: it reveals nothing, but anyone holding the witness can
/// recompute it, which is exactly what the tests need.
#[must_use]
pub fn witness_commitment(w: &Witness) -> Digest {
    hash_tagged(TAG_WITNESS, &encode_witness(w))
}

/// Lowercase hex, no prefix.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).expect("nibble"));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).expect("nibble"));
    }
    out
}

/// Decode hex of either case, rejecting odd lengths instead of padding them.
pub fn hex_decode(text: &str) -> Result<Vec<u8>, WireError> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(WireError::BadHex { at: bytes.len() });
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for (i, pair) in bytes.chunks_exact(2).enumerate() {
        let hi = hex_digit(pair[0]).ok_or(WireError::BadHex { at: i * 2 })?;
        let lo = hex_digit(pair[1]).ok_or(WireError::BadHex { at: i * 2 + 1 })?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// Decode exactly 32 bytes of hex, the length of every key and field in a note.
pub fn hex_decode_32(text: &str) -> Result<[u8; 32], WireError> {
    let bytes = hex_decode(text)?;
    bytes.try_into().map_err(|v: Vec<u8>| WireError::Length { expected: 32, got: v.len() })
}

/// Decode exactly 64 bytes of hex, the length of an anchor and of `rcm`.
pub fn hex_decode_64(text: &str) -> Result<[u8; OUT_LEN], WireError> {
    let bytes = hex_decode(text)?;
    bytes.try_into().map_err(|v: Vec<u8>| WireError::Length { expected: OUT_LEN, got: v.len() })
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merkle::MerkleTree;
    use crate::recover::check;
    use crate::zip2005::{derive_rcm, recovery_leaf_data};

    /// Pinned by `cargo test golden_statement_and_witness_digests -- --nocapture`; a layout
    /// change must move these or the change did not reach the hash.
    const STATEMENT_DIGEST: &str =
        "2791806c79a8f503492aad2ab4bd7fc9f3aae2325b73d5d6be90e3ec1e79f9f2\
         82eb0f10209a457bf355113e665b8c06d4549ac8d12bc7f7ca84de58e2ab3b3e";
    const WITNESS_COMMITMENT: &str =
        "87d7c40755949b5fab2815d491218121aa04857652861d2a55f0cec997d1eddd\
         335dfe473c4f59329b22189a5b3cadedef2ec8d049c8c0510932dbf0c011eb3c";
    const FIRST_PATH_ELEMENT: &str =
        "3df524755cc1e63c84b83636dffef356905942a7464c2ce04efa5bd72bf2f333\
         b18aef9395633a860d2543a68af38b481665dba609a167c1417c6f34826a1bfb00";

    fn fixture() -> (PublicInputs, Witness) {
        // Same synthetic note as `recover.rs`: pattern-filled fields, opaque `cm`. Real
        // Pallas points are not available in this crate and no test here claims they are.
        let v = 1001u64;
        let rseed = [1u8; 32];
        let g_d = [0x11u8; 32];
        let pk_d = [0x22u8; 32];
        let rho = [0x33u8; 32];
        let psi = [0x44u8; 32];
        let rcm = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);
        let cm = [0x49u8; 32];

        let mut tree = MerkleTree::new();
        tree.push(&recovery_leaf_data(&rho, &cm));
        let path = tree.path(0).expect("leaf exists");
        let pi = PublicInputs { anchor: tree.root(), rk: [0x55; 32], nf: [0x66; 32] };
        (pi, Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index: 0, path })
    }

    #[test]
    fn lengths_are_the_documented_ones() {
        assert_eq!(PUBLIC_INPUTS_LEN, 128);
        // 1 + 32*4 + 8 + 64 + 32 + 8 + 1 = 274, then 32 × (64 + 1) = 2080.
        assert_eq!(WITNESS_HEADER_LEN, 274);
        assert_eq!(WITNESS_LEN, 2354);
        let (pi, w) = fixture();
        assert_eq!(encode_public_inputs(&pi).len(), PUBLIC_INPUTS_LEN);
        assert_eq!(encode_witness(&w).len(), WITNESS_LEN);
    }

    #[test]
    fn both_encodings_round_trip_byte_for_byte() {
        let (pi, w) = fixture();
        let pi_bytes = encode_public_inputs(&pi);
        assert_eq!(decode_public_inputs(&pi_bytes).unwrap(), pi);

        let w_bytes = encode_witness(&w);
        let back = decode_witness(&w_bytes).unwrap();
        assert_eq!(back.rseed, w.rseed);
        assert_eq!(back.v, w.v);
        assert_eq!(back.index, w.index);
        assert_eq!(back.path.len(), DEPTH);
        assert_eq!(back.path, w.path);
        // The strongest form: re-encoding what we decoded gives the same bytes.
        assert_eq!(encode_witness(&back), w_bytes);
    }

    #[test]
    fn the_fixture_still_passes_the_layer_h_check() {
        // Guards the fixture itself: a witness that `check` rejects would make the golden
        // digests below a record of nothing.
        let (pi, w) = fixture();
        let decoded = decode_witness(&encode_witness(&w)).unwrap();
        assert!(check(&pi, &decoded).is_ok());
    }

    #[test]
    fn golden_statement_and_witness_digests() {
        // Pinned from this implementation. If a layout change does not move these, the
        // layout change did not reach the hash and the test is telling the truth about it.
        let (pi, w) = fixture();
        let bytes = encode_witness(&w);
        let statement = hex_encode(&statement_digest(&pi));
        let commitment = hex_encode(&witness_commitment(&w));
        let first = hex_encode(&bytes[WITNESS_HEADER_LEN..WITNESS_HEADER_LEN + PATH_ELEMENT_LEN]);
        println!("statement_digest   = {statement}");
        println!("witness_commitment = {commitment}");
        println!("first path element = {first}");
        assert_eq!(statement, STATEMENT_DIGEST);
        assert_eq!(commitment, WITNESS_COMMITMENT);
        assert_eq!(first, FIRST_PATH_ELEMENT);

        // The edges of the layout are pinned as well, so a field reorder that somehow
        // cancels out in the hash still trips a test.
        assert_eq!(hex_encode(&bytes[..8]), "0101010101010101", "version + rseed[0..7]");
        assert_eq!(
            hex_encode(&bytes[WITNESS_HEADER_LEN - 9..WITNESS_HEADER_LEN]),
            "000000000000000020",
            "index (8 bytes LE) then depth (0x20 = 32)"
        );
    }

    #[test]
    fn every_field_moves_the_witness_commitment() {
        let (_, w) = fixture();
        let mut seen = vec![witness_commitment(&w)];
        for mutate in [
            (|w: &mut Witness| w.rseed[0] ^= 1) as fn(&mut Witness),
            |w: &mut Witness| w.g_d[31] ^= 1,
            |w: &mut Witness| w.pk_d[0] ^= 1,
            |w: &mut Witness| w.v ^= 1,
            |w: &mut Witness| w.rho[0] ^= 1,
            |w: &mut Witness| w.psi[0] ^= 1,
            |w: &mut Witness| w.rcm[63] ^= 1,
            |w: &mut Witness| w.cm[0] ^= 1,
            |w: &mut Witness| w.index ^= 1,
            |w: &mut Witness| w.path[0].1 = !w.path[0].1,
            |w: &mut Witness| w.path[31].0[0] ^= 1,
        ] {
            let mut copy = w.clone();
            mutate(&mut copy);
            let commitment = witness_commitment(&copy);
            assert!(
                !seen.contains(&commitment),
                "a field change did not move the commitment"
            );
            seen.push(commitment);
        }
        assert_eq!(seen.len(), 12);
    }

    #[test]
    fn statement_and_witness_digests_are_domain_separated_from_the_tree() {
        // `H_tag(0x31, pi)` must not equal any tree hash of the same bytes: a verifier that
        // confused them would accept a root as a statement.
        let (pi, _) = fixture();
        let raw = encode_public_inputs(&pi);
        let statement = statement_digest(&pi);
        for tag in [0x00u8, 0x01, 0x02, 0x10, 0x20, 0x30, 0x32] {
            assert_ne!(statement, hash_tagged(tag, &raw), "tag {tag:#04x} collides");
        }
        assert_eq!(statement, hash_tagged(0x31, &raw));
    }

    #[test]
    fn decoders_reject_every_shape_that_is_not_canonical() {
        let (pi, w) = fixture();
        let pi_bytes = encode_public_inputs(&pi);
        let w_bytes = encode_witness(&w);

        assert_eq!(
            decode_public_inputs(&pi_bytes[..127]).unwrap_err(),
            WireError::Length { expected: 128, got: 127 }
        );
        let mut long = pi_bytes.to_vec();
        long.push(0);
        assert_eq!(
            decode_public_inputs(&long).unwrap_err(),
            WireError::Length { expected: 128, got: 129 }
        );

        let mut bad_version = w_bytes.clone();
        bad_version[0] = 2;
        assert_eq!(decode_witness(&bad_version).unwrap_err(), WireError::BadVersion(2));

        let mut bad_depth = w_bytes.clone();
        bad_depth[WITNESS_HEADER_LEN - 1] = 31;
        assert_eq!(decode_witness(&bad_depth).unwrap_err(), WireError::BadDepth(31));

        let mut short = w_bytes.clone();
        short.pop();
        assert_eq!(
            decode_witness(&short).unwrap_err(),
            WireError::Length { expected: WITNESS_LEN, got: WITNESS_LEN - 1 }
        );

        let mut trailing = w_bytes.clone();
        trailing.push(0);
        assert_eq!(
            decode_witness(&trailing).unwrap_err(),
            WireError::Length { expected: WITNESS_LEN, got: WITNESS_LEN + 1 }
        );

        let mut bad_direction = w_bytes.clone();
        bad_direction[WITNESS_HEADER_LEN + OUT_LEN] = 0x02;
        assert_eq!(decode_witness(&bad_direction).unwrap_err(), WireError::BadDirection(2));

        // The malleability hole the mutation sweep found: bits 32..63 of `index` are read by
        // nothing, so a decoder that accepts them gives 2^32 encodings of one statement.
        let mut high_index = w_bytes.clone();
        high_index[WITNESS_HEADER_LEN - 5] = 0x01; // bit 32 of the LE64 index
        assert_eq!(
            decode_witness(&high_index).unwrap_err(),
            WireError::IndexOutOfRange(1 << 32)
        );
    }

    /// Panic-freedom and canonicality on inputs nobody designed.
    ///
    /// `decode_witness` is reachable from a file an attacker wrote, so "it returns `Err`" is
    /// not enough: it must not panic, and if it returns `Ok` the bytes must be the *only*
    /// encoding of that witness. Both properties are checked here on 20 000 random buffers
    /// and 4 096 single-byte mutations of a valid one.
    #[test]
    fn decoding_is_total_and_canonical() {
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut random_accepted = 0usize;
        for _ in 0..20_000 {
            let len = (next() % 2600) as usize;
            let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            if let Ok(w) = decode_witness(&bytes) {
                random_accepted += 1;
                assert_eq!(encode_witness(&w), bytes, "decode accepted a non-canonical witness");
            }
        }
        assert_eq!(random_accepted, 0, "random bytes decoded as a witness");

        let (_, w) = fixture();
        let encoded = encode_witness(&w);
        let mut accepted = 0usize;
        for _ in 0..4096 {
            let offset = (next() as usize) % encoded.len();
            let bit = (next() % 8) as u8;
            let mut mutated = encoded.clone();
            mutated[offset] ^= 1 << bit;
            if let Ok(decoded) = decode_witness(&mutated) {
                accepted += 1;
                assert_eq!(encode_witness(&decoded), mutated, "decode is not canonical");
            }
        }
        // The only bytes that survive are the ones outside the statement (the high bits of a
        // zero index cannot be flipped without... they can, and that is now rejected), so in
        // practice nothing survives. Asserting the exact number would pin an accident, so the
        // assertion is the canonicality above plus a sanity bound.
        assert!(accepted < 4096, "every mutation decoded: the decoder checks nothing");
    }

    #[test]
    fn hex_is_strict() {
        assert_eq!(hex_encode(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(hex_decode("000FA5ff").unwrap(), vec![0x00, 0x0f, 0xa5, 0xff]);
        assert_eq!(hex_decode("abc").unwrap_err(), WireError::BadHex { at: 3 });
        assert_eq!(hex_decode("zz").unwrap_err(), WireError::BadHex { at: 0 });
        assert_eq!(hex_decode("0z").unwrap_err(), WireError::BadHex { at: 1 });
        assert_eq!(hex_decode_32(&"11".repeat(31)).unwrap_err(), WireError::Length {
            expected: 32,
            got: 31
        });
        assert_eq!(hex_decode_64(&"11".repeat(65)).unwrap_err(), WireError::Length {
            expected: 64,
            got: 65
        });
    }
}
