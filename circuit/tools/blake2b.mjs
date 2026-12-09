// BLAKE2b-512 with a 16-byte personalization, in plain JavaScript.
//
// Needed because `node:crypto` on Node v22.22.3 ignores the `personalization` option for
// `blake2b512` (verified against python3 `hashlib.blake2b(person=...)`: identical digests with and
// without the option), and personalization is exactly how this protocol separates its domains.
// Unkeyed only — the Zcash PRF this repo uses puts the seed in the *message*, not the key, so no
// key block is ever needed.
//
// Structure follows RFC 7693: 12 rounds, the standard sigma schedule, the parameter block folded
// into the IV by XOR. Known answers live in `blake2b_kat.json` and are checked by
// `js_verifier.mjs --self-test`.

const MASK = (1n << 64n) - 1n;

const IV = [
  0x6a09e667f3bcc908n, 0xbb67ae8584caa73bn, 0x3c6ef372fe94f82bn, 0xa54ff53a5f1d36f1n,
  0x510e527fade682d1n, 0x9b05688c2b3e6c1fn, 0x1f83d9abfb41bd6bn, 0x5be0cd19137e2179n,
];

const SIGMA = [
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
];

const rotr = (x, n) => ((x >> BigInt(n)) | (x << BigInt(64 - n))) & MASK;

function g(v, a, b, c, d, x, y) {
  v[a] = (v[a] + v[b] + x) & MASK;
  v[d] = rotr(v[d] ^ v[a], 32);
  v[c] = (v[c] + v[d]) & MASK;
  v[b] = rotr(v[b] ^ v[c], 24);
  v[a] = (v[a] + v[b] + y) & MASK;
  v[d] = rotr(v[d] ^ v[a], 16);
  v[c] = (v[c] + v[d]) & MASK;
  v[b] = rotr(v[b] ^ v[c], 63);
}

const leU64 = (buf, offset) => buf.readBigUInt64LE(offset);

function compress(h, block, counter, last) {
  const m = new Array(16);
  for (let i = 0; i < 16; i += 1) m[i] = leU64(block, i * 8);
  const v = [...h, ...IV];
  v[12] ^= counter & MASK;
  v[13] ^= (counter >> 64n) & MASK;
  if (last) v[14] ^= MASK;
  for (let round = 0; round < 12; round += 1) {
    const s = SIGMA[round % 10];
    g(v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
    g(v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
    g(v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
    g(v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
    g(v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
    g(v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
    g(v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
    g(v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
  }
  for (let i = 0; i < 8; i += 1) h[i] = (h[i] ^ v[i] ^ v[i + 8]) & MASK;
}

/** BLAKE2b-512 over `chunks`, with a 16-byte personalization (shorter strings are zero-padded). */
export function blake2b512(chunks, personal = "") {
  const personalBytes = Buffer.alloc(16);
  Buffer.from(personal, 'latin1').copy(personalBytes);

  const h = [...IV];
  // Parameter block bytes 0..3: digest length 64, key length 0, fanout 1, depth 1.
  h[0] ^= 0x01010040n;
  // Bytes 48..64: the personalization.
  h[6] ^= leU64(personalBytes, 0);
  h[7] ^= leU64(personalBytes, 8);

  const data = Buffer.concat(chunks.map((c) => (Buffer.isBuffer(c) ? c : Buffer.from(c))));
  const block = Buffer.alloc(128);
  if (data.length === 0) {
    compress(h, block, 0n, true);
  } else {
    let offset = 0;
    let counter = 0n;
    while (offset < data.length) {
      const take = Math.min(128, data.length - offset);
      block.fill(0);
      data.copy(block, 0, offset, offset + take);
      counter += BigInt(take);
      compress(h, block, counter, offset + take === data.length);
      offset += take;
    }
  }

  const out = Buffer.alloc(64);
  for (let i = 0; i < 8; i += 1) out.writeBigUInt64LE(h[i], i * 8);
  return out;
}
