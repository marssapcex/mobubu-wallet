# Ironwood: what it is, exactly, and what an implementer has to write

Written 2026-11-18 for the agent building the ZIP 2005 recovery layer. Every claim below either
comes from a ZIP I read (linked) or is flagged as **unverified**. Nothing here is from memory of
"how Orchard used to work".

## 1. What pool the money is in

Pool balances from a full node, snapshot `2026-12-06` (zecstats, <https://zecstats.com/chart/pools>):

| Pool | ZEC | % of supply |
|---|---:|---:|
| Transparent | 12,071,066 | 71.0 % |
| **Ironwood** | **4,349,977** | **25.6 %** |
| Orchard | 311,017 | 1.8 % |
| Sapling | 256,282 | 1.5 % |
| Sprout | 12,224 | 0.07 % |

Total 17,000,566 ZEC; shielded 4.93 M (29 %), of which Ironwood is **88 %**.

Consequences, in one line each:

- **ZIP 2005 protects Ironwood notes only.** Its abstract: "*Recovery would not be possible for
  funds still in the Sprout, Sapling, or Orchard pools*".
- Orchard has been exit-only since NU6.3 (28 Jul 2026). It went from ≈3.66 M ZEC to 0.31 M. Any
  work targeting Orchard anchors is aimed at 1.8 % of supply.
- Transparent (71 %) is not addressable by this protocol at all: no note, no commitment tree, no
  recovery statement. The only defence there is `shield → Ironwood` before the break.

## 2. What Ironwood is, technically

Ironwood is a **new chain value pool** introduced by NU6.3, not a new proving system. It runs the
**Orchard protocol with a corrected Action circuit**:

- Curve/proofs: Pallas/Vesta, **Halo 2**, Sinsemilla note commitments, RedPallas (RedDSA) spend
  authorisation — all identical to Orchard.
- The old Orchard circuit had a soundness flaw (counterfeiting inside the pool). NU6.2 shipped a
  corrected circuit; NU6.3 pointed a new pool at it and sealed the old one.
- New wire format: **version 6 transactions** (ZIP 229), with an Ironwood bundle carrying
  `flagsIronwood`.
- Restriction flag: `enableCrossAddress` is **bit 2** of the flags byte. For Ironwood Actions in a
  v6 transaction it may be 1; for every Orchard-pool Action it MUST be 0 after NU6.3
  (ZIP 2006 §"The enableCrossAddress flag").
- Accounting: each pool balance is tracked separately and enforced by ZIP 209; value crossing a
  pool boundary (the *turnstile*) always reveals the amount.

NU6.3 constants (ZIP 258), for pinning in code and in test fixtures:

| Constant | Value |
|---|---|
| `CONSENSUS_BRANCH_ID` (NU6.3) | `0x37A5165B` |
| `ACTIVATION_HEIGHT` Mainnet | 3,428,143 |
| `ACTIVATION_HEIGHT` Testnet | 4,134,000 |
| `MIN_NETWORK_PROTOCOL_VERSION` | 170,160 |

## 3. What ZIP 2005 changes (this is the part to implement)

### 3.1 Note plaintext lead byte

| `leadByte` | Pool / meaning |
|---|---|
| `0x01` | pre-Canopy / Sprout-era note plaintexts |
| `0x02` | Sapling / Orchard notes (today's default) |
| `0x03` | **Ironwood recoverable notes** — the only recoverable kind |

`allowedLeadBytes` becomes pool-dependent: an Ironwood-pool note MUST have `leadByte ≥ 0x03`; an
Orchard-pool note is now exactly `0x02`. The two sets MUST stay disjoint.

### 3.2 `pre_rcm`, byte for byte (137 bytes)

```
pre_rcm = [0x0B] ‖ LEBS2OSP_256(repr_P(g_d)) ‖ LEBS2OSP_256(repr_P(pk_d))
                 ‖ I2LEOSP_64(v) ‖ ρ ‖ I2LEOSP_256(ψ)
```

1 + 32 + 32 + 8 + 32 + 32 = **137**. `ρ` is 32 raw bytes (`nf^old` of the spent note);
`ψ` is the note's `ψ` as an `I2LEOSP_256` of the base-field element.

### 3.3 `rcm`, and the switch that matters

```
H^rcm_rseed(g_d★, pk_d★, v, ρ, ψ) = ToScalar^Orchard( PRF^expand_rseed(pre_rcm) )

Derive_rcm_rseed^Orchard(leadByte, ...) =
    ToScalar^Orchard(PRF^expand_rseed([0x05] ‖ ρ))     if leadByte = 0x02   (old)
    H^rcm_rseed(g_d★, pk_d★, v, ρ, ψ)                  if leadByte = 0x03   (Ironwood)
```

`PRF^expand_sk(x)` is BLAKE2b-512 with personalization `"Zcash_ExpandSeed"` over the byte string
`sk ‖ x` — **`sk` is a message prefix, not a BLAKE2b key**. (This is the single easiest place to be
wrong and still produce 64 plausible bytes.)

Note the ordering change: `ψ` must be derived *before* `rcm`, because `pre_rcm` contains `ψ`.
`ψ = ToBase^Orchard(PRF^expand_rseed([0x09] ‖ ρ))`.

If `rcm ≥ r_G`, decoding returns ⊥ — the range check is part of the spec, not an optimisation.

### 3.4 Key components (`use_qsk` branch), verbatim

```
H^ask(sk)  = ToScalar^Orchard(PRF^expand_sk([0x06]))
H^nk(sk)   = ToBase^Orchard  (PRF^expand_sk([0x07]))
H^rivk(sk) = ToScalar^Orchard(PRF^expand_sk([0x08]))

H^qsk(sk)  = truncate_32( PRF^expand_sk([0x0C]) )                       # ℓ_qsk = 256
H^qk(qsk)  = BLAKE3.derive_key("Zcash ZIP 2005 qk-derivation v1", qsk, 32)   # ℓ_qk = 256
H^rivk_ext_qk(ak, nk) = ToScalar^Orchard( PRF^expand_qk([0x0D] ‖ I2LEOSP_256(ak) ‖ I2LEOSP_256(nk)) )
```

When `use_qsk = true`: `ak` comes from DKG/direct generation with the **last bit of repr_P(ak^P)
= 0**, `qsk = H^qsk(sk)`, `qk = H^qk(qsk)`, `rivk = H^rivk_ext_qk(ak, nk)`.
When `use_qsk = false`: `ask`'s sign bit is normalised (if the `ỹ` bit is 1, negate `ask`), and
`rivk = H^rivk(sk)`, `qsk = qk = ⊥`.

`PRF^expand` first-byte domains, after ZIP 2005: `{0x05, 0x04, 0x09, 0x0B, 0x0C, 0x0D, 0x82}`;
`0x0A` is reserved for split notes (ZIP 226); `0x0D`/`0x0C` are the qk/qsk ones.

### 3.5 What the Recovery Statement must prove

Roughly (ZIP 2005 §"Proposed Recovery Statement" — deliberately not normative yet):

1. `rcm` was derived as §3.3 with `leadByte = 0x03` (this is what makes the commitment
   post-quantum *binding*).
2. `rivk` was derived from `qk` (or from `sk` in the legacy branch), hence `ivk`, hence
   `pk_d = [ivk] g_d` and `g_d = DiversifyHash(d)`.
3. `cm = NoteCommit^Orchard(g_d, pk_d, v, ρ, ψ)` is the committed note; `cmx` is its extractor;
   the leaf is in the Ironwood commitment tree at the claimed anchor.
4. `nf = DeriveNullifier_nk(ρ, ψ, cm)` was not already spent.
5. **`SoK^qsk`**: knowledge of `qsk` with `H^qk(qsk) = qk`.
6. A RedDSA signature verifiable under `ak` (threshold: FROST `t`-of-`n`).

What the ZIP explicitly leaves **open** — and therefore what any implementation must write down
rather than assume: the recovery protocol's **commitment-tree hash**, its **proving system**, and
the exact encoding of the statement. So a leaf such as our `H_tag(0x30, ρ ‖ cmx)` is a *local
convention*, not something Zcash specifies. Say so in the docs.

## 4. Traps I would check first in any existing code

1. **`orchard 0.16.0` predates ZIP 2005.** If its API only exposes the `leadByte = 0x02`
   derivation, then "our `rcm` matches `orchard`" proves the *old* formula, not `pre_rcm` with
   `0x0B`. The KAT has to come from a build that implements ZIP 2005, or be derived from the ZIP
   text and pinned.
2. **BLAKE2b keyed vs prefixed.** `PRF^expand_sk(x)` is `BLAKE2b-512(person="Zcash_ExpandSeed",
   data = sk ‖ x)`. Using `key=sk` gives a different, wrong digest.
3. **`I2LEOSP` vs display order.** `v` is little-endian 8 bytes; `ψ`, `ak`, `nk` are
   `I2LEOSP_256` of field elements. Reversing any of them silently produces "valid" garbage.
4. **`repr_P` is not compressed-SEC1.** Pallas point representation here is the 32-byte
   `y ‖ x̃` form with the sign bit in the top bit; `g_d`/`pk_d` must be encoded exactly as
   `repr_P`, not as the 33-byte SEC1 encoding.
5. **Pool-specific trees.** An Ironwood note lives in the Ironwood commitment tree; an Orchard
   anchor will not verify it, and after NU6.3 no new Orchard leaves exist.

## 5. Reading list (all links live)

Specs:

- **ZIP 2005 — Ironwood Quantum Recoverability** (the main one): <https://zips.z.cash/zip-2005>
- ZIP 258 — NU6.3 deployment, Ironwood pool, activation constants, turnstile:
  <https://zips.z.cash/zip-258>
- ZIP 2006 — Restricting transfers into the Orchard pool; `enableCrossAddress`:
  <https://zips.z.cash/zip-2006>
- ZIP 229 — version 6 transaction format (`flagsIronwood`): <https://zips.z.cash/zip-229>
- ZIP 318 — Orchard → Ironwood migration (amount/timing guidance): <https://zips.z.cash/zip-318>
- ZIP 326 — NU6.3 consequences for wallets: <https://zips.z.cash/zip-326>
- ZIP 32 — Orchard key derivation (`H^rivk_ext_rivk_int` with `[0x83]`):
  <https://zips.z.cash/zip-0032>
- ZIP 209 — chain value pool balances (turnstile accounting): <https://zips.z.cash/zip-209>
- Protocol specification PDF (§4.2.3 key components, §4.7.3 sending notes, §4.20 decryption,
  §5.3 constants): <https://zips.z.cash/protocol/protocol.pdf>

Source code:

- `orchard` crate (note, `NoteCommit`, nullifier, Sinsemilla, Halo 2):
  <https://github.com/zcash/orchard>
- `librustzcash` (`zcash_primitives`, `zcash_client_backend`, `prf_expand`):
  <https://github.com/zcash/librustzcash>
- Zebra (consensus branch IDs, value-pool accounting, NU6.3 rules):
  <https://github.com/ZcashFoundation/zebra>
- ZIP repository (issues for ZIP 2005: <https://github.com/zcash/zips/issues/1135>):
  <https://github.com/zcash/zips>

Live pool data (for the numbers in §1, re-read before quoting):

- <https://zecstats.com/chart/pools>
- <https://ironwood.zodl.com/>
- Any node: `getblockchaininfo` → `valuePools`

## 6. Definition of done for "written for Ironwood"

- [ ] Parses a v6 transaction and an Ironwood bundle (`flagsIronwood`, bit 2).
- [ ] Builds/parses a `leadByte = 0x03` note plaintext with fields `(d, pk_d, v, rseed)`.
- [ ] Computes `pre_rcm` (137 B) and `rcm` via `PRF^expand_rseed`; **KAT pinned to the ZIP text**,
      not to an older crate.
- [ ] Computes `cm = NoteCommit^Orchard(...)` and `nf` with real Pallas/Pasta arithmetic.
- [ ] Verifies a path against an **Ironwood** tree anchor.
- [ ] Proves the recovery statement, emits a receipt, and a separate process verifies it offline.
- [ ] Rejects: wrong ρ, wrong ψ, wrong anchor, wrong index, `leadByte = 0x02`, `rcm ≥ r_G`.
- [ ] Records prove/verify time, receipt size, peak RAM, CPU model, date.
- [ ] Says out loud which parts the ZIP left open (tree hash, proving system, statement encoding)
      and which choice this implementation made.
