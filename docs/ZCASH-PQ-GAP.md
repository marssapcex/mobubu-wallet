# Zcash post-quantum status: what is hardened, what is not

Snapshot date: **2026-11-18**. Every row below is either enforced by consensus on mainnet
today, or explicitly not. Where a claim comes from a proposal rather than from deployed
consensus, the wording says so.

Method: read ZIP 2005 (Final), ZIP 259 (Final, NU7 deployment), the Ironwood Book,
ZIP 326, and press/engineering reporting dated before 2026-11-18. Nothing here is inferred
from "Zcash is quantum-ready" style summaries; two of those summaries contradict the ZIPs
and are wrong (see §5).

One-line conclusion:

> Zcash today is **quantum-recoverable, not post-quantum**. Exactly one cryptographic
> property has been moved onto hash functions (note-commitment *binding* for Ironwood
> notes). Every signature, every proof, every value commitment, every key agreement, and
> every address is still elliptic-curve, and therefore still falls to one discrete-log break.

---

## 1. Deployed and enforced on mainnet

### 1.1 Ironwood quantum-recoverable notes — the only shipped PQ-motivated consensus change

- Network upgrade **NU6.3**, ZIP 258. Activated mainnet block **3,428,143 on 2026-07-28**.
- Note-level change: **ZIP 2005**, status **Final** (was "Proposed" for most of 2026).
- New note plaintext lead byte **0x03** replaces 0x02 for Ironwood-pool notes.
- Commitment randomness is no longer `PRF^expand_rseed([0x05] || ρ)`. For 0x03 notes:

```
pre_rcm = [0x0B] || LEBS2OSP256(g★_d) || LEBS2OSP256(pk★_d) || I2LEOSP64(v) || ρ || I2LEOSP256(ψ)
rcm     = ToScalar_Orchard( PRF^expand_rseed(pre_rcm) )
```

  i.e. **BLAKE2b-512 (personalized `Zcash_ExpandSeed`) over all five note fields**. An
  adversary who treats the PRF as a random oracle cannot vary any note field without
  changing `rcm`. `ψ` had to move before `rcm` in the derivation order because it is now an
  input.
- New key path so that hardware wallets and FROST signers need not export `sk`:
  `qsk` (256-bit), `qk = H^qk(qsk)`, `rivk_ext = H^rivk_ext_qk(ak, nk)` with
  `PRF^expand_qk([0x0D] || ak || nk)`. Wallet flag `use_qsk` changes `rivk`, hence `ivk`,
  hence the addresses — a seed restore must trial-decrypt against four `ivk`s (ZIP 326).

**What this buys.** Post-quantum *binding* of the note commitment, so that after a future PQ
transition an attacker cannot forge a note that was never in the tree. That is the
supply-integrity half of the problem, and it is conditional: ZIP 2005 says the argument holds
"as long as the new derivation of `rcm` is checked in the Recovery Protocol".

**What it does not buy.** ZIP 2005, verbatim: it "does not by itself make the protocol secure
against quantum adversaries". It does not change the proof system, the signature scheme, the
value commitments, the commitment *scheme* (still Sinsemilla), or note encryption. It also
changes no circuit, which is why it could ship fast.

### 1.2 Shrinking the vulnerable surface

- **Orchard closed to new value** (ZIP 258, same activation). Coinbase cannot pay to Orchard,
  and Orchard cannot pay a different Orchard address. Exits stay open. Value therefore has to
  land in Ironwood, i.e. in 0x03 notes.
- **Sprout removed** (ZIP 2003, deployed by **NU7**, mainnet block **3,543,405 on
  2026-11-06**, consensus branch ID `0x77190AD9`). Version-4 transactions are invalid, so any
  ZEC left in Sprout is **unspendable forever**. This is supply protection, not holder
  protection: nothing was made recoverable, the pool was simply killed.
- **Sapling: not yet.** Withdraw-only is a draft (2026-10-27 forum draft targeting NU8). No
  activation height as of this snapshot. Sapling was around 5.0×10^5 ZEC in September and
  around 4.2×10^5 ZEC by late October (Dev Ojha's public migration figures); the amount is
  public when it crosses a pool boundary.

### 1.3 What was already fine (symmetric layer)

BLAKE2b for commitments/PRFs, ChaCha20-Poly1305 for note encryption. Grover only gives a
square-root speedup, so 256-bit hashes keep a ~128-bit quantum preimage margin. ZIP 2005 and
the Tachyon material both lean on this. Note the caveat: this is about the *primitives*, not
about the EC constructions they are wired into.

---

## 2. Still elliptic-curve, still broken by one discrete-log break

DL-break here means "an adversary who can compute discrete logs on Pallas/Vesta (shielded) or
secp256k1 (transparent), by quantum Shor or by any classical advance". ZIP 2005's Motivation
is blunt: **a single discrete logarithm is sufficient** to cause arbitrary inflation or steal
funds. All rows below are live on mainnet today, Ironwood included — Ironwood runs the same
Orchard circuit, Halo 2 proofs and RedPallas signatures as Orchard.

| # | Component | Primitive | Consequence of a DL break | Status |
|---|---|---|---|---|
| 1 | Spend proof | Halo 2, IPA over Pallas/Vesta | forge spends, mint value → theft + inflation, in **every** pool | unfixed; no PQ proof in production |
| 2 | Spend authorization | RedPallas (RedDSA, Schnorr over Pallas) | sign spends for any `ak` | unfixed; ML-DSA only "being tested" |
| 3 | Value commitment `cv` | Pedersen over Pallas | break balance equation → **inflation** | unfixed; not addressed by ZIP 2005 |
| 4 | Note commitment `cm` | Sinsemilla commit over Pallas | scheme itself not PQ-collision-resistant | partially mitigated by 1.1 (binding via `rcm`), enforced only by the future recovery statement |
| 5 | Note encryption | ECDH on Pallas + ChaCha20-Poly1305 | harvest-now-decrypt-later | unfixed; ML-KEM is step 2 (Tachyon) |
| 6 | Transparent outputs | ECDSA secp256k1 | steal coins whose pubkey is on-chain | unfixed; ZIP 2007 reserved, sig opcodes targeted Jan 2027 |
| 7 | FROST threshold | RedPallas/FROST DKG | forged threshold spends | unfixed; ZIP 2005 *recommends* migrating out |
| 8 | Sapling pool | Groth16 over BLS12-381, Jubjub | forge Sapling proofs; also **never recoverable** by design | explicitly excluded from ZIP 2005 |
| 9 | Addresses / UFVK | `ivk`, `dk`, `ovk` derived through `rivk` (EC) | PQ UA receiver format does not exist | zips#1133 open since 2022-08-18 |
| 10 | Wrapped ZEC / bridges | external chains' curves | counterparty + curve exposure | out of Zcash consensus |

Three precisions that the popular summaries get wrong:

- **"Zcash nullifiers are hash-based, so the graph is safe."** Partly backwards. The nullifier
  is `Extract_P(PRF^nf_nk(ρ) || ψ)`, i.e. it *ends* in a Pallas group operation; what is
  hash-based is the keyed part that makes it unpredictable without `nk`. For recovery, what
  matters is that `nf` can be *recomputed in-circuit* from `(nk, ρ, ψ)` — that is a
  circuit-design fact, not a security claim.
- **Harvest-now-decrypt-later is not a bulk attack on Zcash.** Decrypting a note needs `ivk`
  (or `esk·pk_d` recovery), which needs the recipient's address material. The residual
  exposure is counterparties and anyone who ever held an address — including published
  donation addresses. Nobody is perfectly quantum-private today; most users are
  *incidentally* protected.
- **Recovery is still authorized classically.** ZIP 2005's own threat model keeps a RedDSA
  signature over `ak` in the Recovery Statement (plus a `SoK^qsk`). So even post-transition,
  spend authorization during recovery depends on Pallas. The ZIP says so, and recommends
  moving FROST-held funds to a PQ threshold scheme once one exists.

---

## 3. In flight, not shipped

| Track | Owner-ish | State as of 2026-11-18 | Blocker |
|---|---|---|---|
| **Recovery Protocol** for Ironwood notes | ZIP 2005 §"Proposed Recovery Protocol" | outline only; details "subject to change"; no ZIP, no code, no test vectors | the `rcm` binding is unenforced until this exists |
| **Tachyon** (step 2 privacy + step 3 soundness) | Sean Bowe / Valar Group | Ragu (PCD) "under construction"/pre-audit; PIR + ML-KEM payment delivery; RC on testnet | recursive proof auditing; PIR/OOB specs unfinished |
| **Epoch** (PQ pool) | Shielded Labs (Ulrich Haböck) | evaluating hash-based STARK vs lattice SNARK; ~30% smaller proofs claimed for lattice | no decision yet |
| **PQ signatures for transparent** | Zakura | engineering post 2026-10-09: hash-based sig opcodes targeted January 2027, WOTS/RFC 8391 lineage, experimental in Vizor wallet | no ZIP, no activation height, no audit |
| **NU8** | forum proposal by ValarDragon, 2026-11-10 | 8 MB blocks, Tachyon pool, 128/192-bit SPHINCS-style sig opcodes, ZIP 248, drop per-upgrade branch ID | str4d objections: OOB/PIR specs unset, replay protection |
| **Fully PQ protocol** | zips#1134 | open since **2016-03-28** | no spec, no timeline |

The important asymmetry: the *funds* were made recoverable in July 2026, but the *thing that
recovers them* does not exist. That is the gap between ZIP 2005 Final and reality.

---

## 4. Where the open work actually is (and what not to rebuild)

Already owned, do not duplicate:

- PQ pool architecture and proof-system choice → Tachyon / Epoch, both funded and staffed.
- PQ transparent signatures → Zakura, January target, hardware-wallet performance already
  benchmarked.
- PIR / oblivious sync / ML-KEM delivery → Tachyon.
- Wallet UX and migration tooling → ZIP 318/326 guidance, funded wallets.

Genuinely open, no owner, and cheap relative to the rest:

1. **Recovery Protocol: statement → AIR → vectors → independent verifier.**
   The statement is fully specified in prose (anchor, randomized `rk`, `nf`; prove knowledge of
   the note, key path, `rcm` recomputation, `cm`, Merkle path in a *re-hashed* tree, nullifier).
   Nobody has written the AIR, the public-input encoding, or the canonical vectors. This is
   exactly a hash-only stack: BLAKE2b, Merkle, a transparent proof system. Fits a small team,
   and it is the single dependency that makes ZIP 2005's security argument true.
2. **PQ-authorized recovery.** Replace/augment the RedDSA leg with SLH-DSA (FIPS 205) or
   ML-DSA, hybrid during transition, and specify how `SoK^qsk` composes with a threshold PQ
   signature. ZIP 2005 explicitly recommends this and specifies none of it.
3. **Canonical KAT vectors for the ZIP 2005 derivations** (`pre_rcm`, `rcm`, `qsk`/`qk`,
   `rivk_ext`, `use_qsk` address sets) plus a differential fuzzer across zcashd/Zebra/wallet
   implementations. Small, immediately useful, and the sort of thing a review board can check
   in an afternoon.
4. **Exposure accounting.** Per-pool, per-cohort HNDL exposure and a migration schedule that
   the Orchard/Sapling shutdown actually needs (there is still no shutdown date for either).

Claim discipline for anything written off the back of this: never "post-quantum safe", never
"quantum-proof", never "CNSA 2.0 compliant". The maximum defensible sentence today is
"recoverable if the elliptic curves fall, for funds in Ironwood, once the Recovery Protocol
exists".

---

## 5. Sources (all read on 2026-11-18; dates are publication dates)

- ZIP 2005 *Ironwood Quantum Recoverability*, **Status: Final** — `pre_rcm`/`rcm`/`qsk`
  derivations, recovery statement outline, threat model, RedDSA caveat, Sapling exclusion.
- ZIP 258 (NU6.3 deployment) — Ironwood activation parameters.
- ZIP 259 (NU7 deployment, Final) — activation height 3,543,405, ZIP 2003, v4 invalid.
- ZIP 326 — `use_qsk`, four-`ivk` trial decryption, wallet rules for Orchard receivers.
- The Ironwood Book, "Quantum Recoverability" — note-level scope, explicit non-claims.
- ZecHub, "Is Zcash Post-Quantum?" — status table (last checked 2026-09-13; Sprout row
  2026-11-13), ZIP 2007 reserved 2025-07-05 with discussion zips#1302 opened 2026-06-17,
  zips#1133 (2022-08-18), zips#1307 (2026-06-23), zips#1134 (2016-03-28).
- CoinDesk Research, "Building the Zcash Machine: Tachyon and Quantum Readiness"
  (2026-06-30; revised 2026-07-16) — three-step plan, HNDL scoping correction, ML-KEM/SLH-DSA
  staging; and the 2026-11-02 Tachyon roadmap interview (progressive hardening, "two
  independent assumptions", 140/160-bit soundness discussion).
- Zakura engineering post, 2026-10-09 (via CoinMarketCap/TokenPost) — January 2027 target for
  hash-based signature opcodes on transparent outputs, WOTS/RFC 8391 lineage.
- Forum proposal NU8, 2026-11-10 (via KuCoin/TechFlow) — Tachyon pool, 8 MB, PQ sig opcodes,
  ZIP 248, str4d objections.
- Sapling withdrawal-only: forum thread 2026-04-03 (Ojha, ~one year after decision, June 2027
  floated) and draft rule 2026-10-27 targeting NU8; ZIP 209 bounds Sapling payouts by pool
  balance.
- Numeric anchors, all pre-snapshot: transparent ~11.96M ZEC of 16.98M issued (70.4%) on
  2026-10-09; Orchard counterfeiting bug found 2026-05 (Taylor Hornby), fixed in NU6.2,
  superseded by Ironwood.

## 6. Mapping to this repository

`circuit/` is already the primitive stack the Recovery Protocol needs — BLAKE2b-512 with
personalization, Merkle, FRI, goldilocks-tower arithmetic, 73 tests. What is missing to make
item (1) above real:

- a Merkle path check against a **re-hashed** tree (BLAKE2b node, not Sinsemilla);
- `nf` recomputation from `(nk, ρ, ψ)` inside the circuit;
- the public-input layout `(anchor, rk, nf)` and the statement digest;
- canonical test vectors computed with `hashlib`, never invented.
