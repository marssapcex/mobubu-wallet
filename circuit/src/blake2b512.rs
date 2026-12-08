//! BLAKE2b-512, from RFC 7693: unkeyed, one-shot, streaming, with optional personalization.
//!
//! Chosen because:
//!   * a 512-bit output gives 2^256 classical collision resistance, which is the ceiling for any
//!     standard hash (Skein-1024 is neither standardised nor much analysed);
//!   * Grover at most squares preimage search, so a 512-bit output still leaves ~256-bit quantum
//!     preimage resistance, and quantum collision finding (BHT) is ~2^170 for a 512-bit digest,
//!     well above the 128-bit target here;
//!   * it has no length extension, because the last block is domain-separated by the `last` flag
//!     in the HAIFA-style chaining rather than by padding alone.
//!
//! Two claims this file used to make and should not:
//!   * "no Merkle–Damgård chaining" was wrong terminology. BLAKE2 iterates a compression function
//!     over a chaining value exactly like MD hashes; what it adds is a 128-bit byte counter and a
//!     final-block flag (HAIFA). Those, not a different structure, are why length extension does
//!     not apply.
//!   * "shares no structure with SHA-2" was too strong. The compression function is ARX in the
//!     ChaCha lineage, but the IV is literally the SHA-512 IV (`IV` below), so the families are
//!     not independent at the constant level. What is true is that no attack on the full SHA-2
//!     compression function transfers to BLAKE2b, and that BLAKE2b is not on the published
//!     HashSmash target list — though BLAKE3, which is in that list, is a descendant of the same
//!     design, so the two cannot be called unrelated.
//!
//! This is deliberately *not* Poseidon. Poseidon is the youngest hash available, its parameters
//! are set by empirical estimates, and algebraic attacks on reduced-round variants are live; that
//! is a fine trade for a field gadget that proves one relation, and a bad one for the transcript
//! of a 256-bit classical / 128-bit quantum soundness claim.
//!
//! ## Domain separation is personalization, not a prefix
//!
//! An earlier version of `hash_tagged` hashed `tag || data`. That makes `hash_tagged(0x00, b"x")`
//! literally `blake2b512(b"\x00x")`, so any call site that hashed raw attacker-influenced data
//! could collide with a tagged domain by starting with the right byte. The tag is now fed through
//! BLAKE2b's own `personal` field of the parameter block: 15 bytes of protocol name plus the one
//! tag byte. That changes the *function* (its initial state), not its input, so a tagged hash can
//! never be a plain hash of anything. `tagged_is_not_a_prefix` pins that down against the old
//! behaviour, and the values are cross-checked against `hashlib.blake2b(person=...)`.
//!
//! ## Secrets do not outlive the state
//!
//! nullifiers and note secrets pass through this hash. `Drop` wipes the chaining value, the block
//! buffer and the counter with volatile writes plus a compiler fence (the same technique the
//! `zeroize` crate uses without the dependency), and the compression function wipes its message
//! schedule and work vector. Copies of the block are also avoided: `update` compresses the buffer
//! in place through a split borrow instead of copying 128 bytes per block onto the stack.

const IV: [u64; 8] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1,
    0x9b05_688c_2b3e_6c1f,
    0x1f83_d9ab_fb41_bd6b,
    0x5be0_cd19_137e_2179,
];

const SIGMA: [[usize; 16]; 12] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

pub const BLOCK_LEN: usize = 128;
pub const OUT_LEN: usize = 64;
/// BLAKE2b's parameter-block `personal` field: 16 bytes.
pub const PERSONAL_LEN: usize = 16;
/// Protocol domain string; the 16th byte of the personalization is the tag.
pub const PROTOCOL_PERSONAL: &[u8; 15] = b"hcmtrail-pq-v02";

/// Overwrite a byte slice so the value does not survive in memory. Volatile stores cannot be
/// elided as dead, and the fence stops the compiler moving them past the end of the scope.
pub fn wipe_bytes(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        // SAFETY: `byte` is a valid, unique, aligned reference for the duration of the store.
        unsafe { core::ptr::write_volatile(byte, 0) };
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}

/// As `wipe_bytes`, for the word-sized state.
pub fn wipe_words(words: &mut [u64]) {
    for word in words.iter_mut() {
        // SAFETY: as above; `u64` is always aligned and the reference is unique.
        unsafe { core::ptr::write_volatile(word, 0) };
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}

#[inline(always)]
fn g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

fn compress(h: &mut [u64; 8], block: &[u8; BLOCK_LEN], counter: u128, last: bool) {
    let mut m = [0u64; 16];
    for (i, word) in m.iter_mut().enumerate() {
        let mut b = [0u8; 8];
        b.copy_from_slice(&block[i * 8..i * 8 + 8]);
        *word = u64::from_le_bytes(b);
        wipe_bytes(&mut b);
    }

    let mut v = [0u64; 16];
    v[..8].copy_from_slice(h);
    v[8..].copy_from_slice(&IV);
    v[12] ^= counter as u64;
    v[13] ^= (counter >> 64) as u64;
    if last {
        v[14] = !v[14];
    }

    for round in 0..12 {
        let s = &SIGMA[round];
        g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
        g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
        g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
        g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
        g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
        g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
        g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
        g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
    }

    for i in 0..8 {
        h[i] ^= v[i] ^ v[i + 8];
    }

    // The schedule and the work vector are functions of the message; they do not get to linger.
    wipe_words(&mut m);
    wipe_words(&mut v);
}

/// Personalization for one domain tag: 15 bytes of protocol name plus the tag byte.
pub fn tagged_personal(tag: u8) -> [u8; PERSONAL_LEN] {
    let mut personal = [0u8; PERSONAL_LEN];
    personal[..15].copy_from_slice(PROTOCOL_PERSONAL);
    personal[15] = tag;
    personal
}

/// Streaming state. `counter` is the 128-bit byte counter, `buf_len` how much of the current block
/// is filled; the last block is compressed with `last` set, never padded-and-flushed early.
pub struct Blake2b512 {
    h: [u64; 8],
    buf: [u8; BLOCK_LEN],
    buf_len: usize,
    counter: u128,
}

impl Drop for Blake2b512 {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl Default for Blake2b512 {
    fn default() -> Self {
        Self::new()
    }
}

impl Blake2b512 {
    /// RFC 7693 parameter block with a zero personalization field: plain BLAKE2b-512.
    pub fn new() -> Self {
        Self::with_personal(&[0u8; PERSONAL_LEN])
    }

    /// BLAKE2b-512 with a 16-byte personalization (parameter block bytes 48..64).
    pub fn with_personal(personal: &[u8; PERSONAL_LEN]) -> Self {
        let mut h = IV;
        // Bytes 0..8 of the parameter block: digest length 64, key length 0, fanout 1, depth 1.
        h[0] ^= 0x0101_0000 ^ (OUT_LEN as u64);
        // Bytes 48..64: the personalization, XORed into the last two state words.
        let mut low = [0u8; 8];
        let mut high = [0u8; 8];
        low.copy_from_slice(&personal[..8]);
        high.copy_from_slice(&personal[8..]);
        h[6] ^= u64::from_le_bytes(low);
        h[7] ^= u64::from_le_bytes(high);
        wipe_bytes(&mut low);
        wipe_bytes(&mut high);
        Self { h, buf: [0u8; BLOCK_LEN], buf_len: 0, counter: 0 }
    }

    /// Overwrite the chaining value, the block buffer and the counter. `Drop` calls exactly this,
    /// so a test can exercise the same code path on a live value instead of reading memory after
    /// a drop (which would be undefined behaviour dressed up as a test).
    pub fn wipe(&mut self) {
        wipe_words(&mut self.h);
        wipe_bytes(&mut self.buf);
        self.buf_len = 0;
        self.counter = 0;
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            // Flush a full buffer only when more input is known to follow, so that the final
            // block is the one compressed with `last` set.
            if self.buf_len == BLOCK_LEN {
                self.counter += BLOCK_LEN as u128;
                // Split borrow: compress the buffer where it lives instead of copying it.
                let Self { h, buf, counter, .. } = self;
                compress(h, buf, *counter, false);
                self.buf_len = 0;
            }
            let take = (BLOCK_LEN - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
        }
    }

    pub fn finalize(mut self) -> [u8; OUT_LEN] {
        self.counter += self.buf_len as u128;
        for byte in self.buf[self.buf_len..].iter_mut() {
            *byte = 0;
        }
        {
            let Self { h, buf, counter, .. } = &mut self;
            compress(h, buf, *counter, true);
        }

        let mut out = [0u8; OUT_LEN];
        for (i, word) in self.h.iter().enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&word.to_le_bytes());
        }
        out
        // `self` is dropped here, which wipes the state.
    }
}

/// One-shot BLAKE2b-512 (RFC 7693, no key, zero personalization).
pub fn blake2b512(data: &[u8]) -> [u8; OUT_LEN] {
    let mut h = Blake2b512::new();
    h.update(data);
    h.finalize()
}

/// Domain-separated hash: BLAKE2b-512 personalized with `PROTOCOL_PERSONAL || tag`.
///
/// Every hash in this crate goes through here, so leaf hashes, internal nodes, transcript
/// digests never share a function. Because the tag is in the parameter block and not in the
/// message, `hash_tagged(tag, data)` is not equal to `blake2b512` of *anything*.
pub fn hash_tagged(tag: u8, data: &[u8]) -> [u8; OUT_LEN] {
    let mut h = Blake2b512::with_personal(&tagged_personal(tag));
    h.update(data);
    h.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    // RFC 7693 Appendix A: BLAKE2b-512("abc").
    #[test]
    fn rfc7693_abc() {
        assert_eq!(
            hex(&blake2b512(b"abc")),
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d1\
             7d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
        );
    }

    // Known-answer vector for the empty message (BLAKE2b-512, no key).
    #[test]
    fn empty_message() {
        assert_eq!(
            hex(&blake2b512(b"")),
            "786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419\
             d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce"
        );
    }

    // Personalized values cross-checked against Python:
    //   hashlib.blake2b(data, digest_size=64, person=b"hcmtrail-pq-v02" + bytes([tag]))
    // An independent implementation is the point: a bug shared between our encoder and our
    // decoder would otherwise be invisible.
    #[test]
    fn personalization_matches_python_hashlib() {
        let cases: [(u8, &[u8], &str); 5] = [
            (
                0x00,
                b"",
                "b289e8fbdff97dea87cc1016d078206805a1f8ae1147630d6ea715afe6eaf444\
                 f5c7b2bc015d30f9581aebb4d8b6bf10d22248aebbe93e82bd23539dc703116d",
            ),
            (
                0x00,
                b"x",
                "c7c495f20775dff6a2774811df2028b9cca7f71392ab66f5e36fe6e69b2f0621\
                 6cec1fee7d859e66aea33366631783f8e7102da517c19883bf1f236e5e10af8a",
            ),
            (
                0x01,
                b"x",
                "9639b8832e290d691bd6da5618ddcfb46961e6f45bbd9fe27e48ab2828b90d69\
                 77f203989e7fe7de7184d32bab40699c001c592a5728fa5e4be503c12f916d6b",
            ),
            (
                0x11,
                b"hcmtrail",
                "5e1030e0c64e7749d9e20a811b8732af421145b1dddd85491685372146f28772\
                 be5b40edf364211797b4c322e2c728cebf2068bf0169cbecc3c798ac4c4be63e",
            ),
            (
                0x21,
                &[0, 1, 2, 3, 4, 5, 6, 7],
                "a6f60e79820e38f9be157ad5c161f6463915e9fa769351dca5673f7e7a45a4af\
                 1c251c2e48d3db13e65ec5a26dfd882c6a76fb39b54cd52eaaad0b3c0e6321b5",
            ),
        ];
        for (tag, data, want) in cases {
            assert_eq!(hex(&hash_tagged(tag, data)), want, "tag {tag:#04x}");
        }
    }

    // Block-boundary behaviour: 128 and 256 bytes are the cases where the streaming buffer must
    // not finalise early.
    #[test]
    fn block_boundaries_differ() {
        let a = blake2b512(&[0u8; 127]);
        let b = blake2b512(&[0u8; 128]);
        let c = blake2b512(&[0u8; 129]);
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(a, c);
        // Pinned against hashlib.blake2b(bytes(128), digest_size=64): exactly one full block, the
        // case where an early flush would silently produce a different digest.
        assert_eq!(
            hex(&blake2b512(&[0u8; 128])),
            "865939e120e6805438478841afb739ae4250cf372653078a065cdcfffca4caf7\
             98e6d462b65d658fc165782640eded70963449ae1500fb0f24981d7727e22c41"
        );
        assert_eq!(
            hex(&blake2b512(&[0u8; 127])),
            "93cac6a4bedd751e1c145f8e76fec88fec246675898475585603bd228f883bcf\
             4ebcc68ead8fa5f27890a243fa938bd7323ad41f9f06048a732cce2070b212c3"
        );
    }

    // Streaming must agree with one-shot for awkward split points.
    #[test]
    fn streaming_matches_oneshot() {
        let data: Vec<u8> = (0..500u32).map(|i| (i % 251) as u8).collect();
        let want = blake2b512(&data);
        for split in [0usize, 1, 63, 127, 128, 129, 255, 256, 499, 500] {
            let mut h = Blake2b512::new();
            h.update(&data[..split]);
            h.update(&data[split..]);
            assert_eq!(h.finalize(), want, "split at {split}");
        }
        // Streaming with the tagged constructor must agree with the one-shot tagged hash.
        let want = hash_tagged(0x20, &data);
        for split in [0usize, 1, 128, 499, 500] {
            let mut h = Blake2b512::with_personal(&tagged_personal(0x20));
            h.update(&data[..split]);
            h.update(&data[split..]);
            assert_eq!(h.finalize(), want, "tagged split at {split}");
        }
    }

    #[test]
    fn tags_separate_domains() {
        assert_ne!(hash_tagged(0x00, b"x"), hash_tagged(0x01, b"x"));
        assert_ne!(hash_tagged(0x00, b"x"), blake2b512(b"x"));
        // All 256 tags, on the same input, must be distinct functions.
        let mut seen = std::collections::BTreeSet::new();
        for tag in 0..=255u8 {
            assert!(seen.insert(hash_tagged(tag, b"same input")));
        }
    }

    // The bug that motivated personalization: with a prefix, a tagged hash *is* a plain hash of
    // tag || data, so an untagged call on attacker-influenced data could land in the same domain.
    #[test]
    fn tagged_is_not_a_prefix() {
        assert_ne!(hash_tagged(0x00, b"x"), blake2b512(b"\x00x"));
        assert_ne!(hash_tagged(0x21, b"ab"), blake2b512(b"\x21ab"));
        // And the old prefix construction is not what we compute any more, for any tag.
        for tag in [0x00u8, 0x01, 0x20, 0x21, 0x10, 0x11] {
            let mut prefixed = Vec::new();
            prefixed.push(tag);
            prefixed.extend_from_slice(b"payload");
            assert_ne!(hash_tagged(tag, b"payload"), blake2b512(&prefixed));
        }
    }

    #[test]
    fn wipe_actually_writes() {
        let mut bytes = [0xABu8; 64];
        wipe_bytes(&mut bytes);
        assert!(bytes.iter().all(|b| *b == 0));
        let mut words = [0xDEAD_BEEF_DEAD_BEEFu64; 8];
        wipe_words(&mut words);
        assert!(words.iter().all(|w| *w == 0));
    }

    // A secret must not survive in the state. This drives the same `wipe` that `Drop` calls: a
    // test that read memory after a drop would be UB, so the wipe is a named method instead.
    #[test]
    fn drop_wipes_the_state() {
        assert!(
            core::mem::needs_drop::<Blake2b512>(),
            "the state must have a destructor, or nothing is wiped"
        );
        let mut h = Blake2b512::with_personal(&tagged_personal(0x00));
        h.update(b"secret nullifier that must not stay in memory");
        assert_ne!(h.h, [0u64; 8]);
        assert!(h.buf.iter().any(|b| *b != 0));
        h.wipe();
        assert_eq!(h.h, [0u64; 8], "chaining value survived the wipe");
        assert!(h.buf.iter().all(|b| *b == 0), "block buffer survived the wipe");
        assert_eq!(h.counter, 0);
        assert_eq!(h.buf_len, 0);
    }
}
