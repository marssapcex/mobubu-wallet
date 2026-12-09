# Bàn giao repo HCMTrail (mixer + zk-STARK) cho agent tiếp theo

Viết ngày 2026-11-18 (giờ máy), bởi agent của phiên `arena/fdbaf4d0-mobubu-wallet`.

## 0. Bàn giao cái gì, ở đâu

| | |
|---|---|
| Repo | <https://github.com/marssapcex/mobubu-wallet> |
| Nhánh | `main` |
| **Commit ghim** | **`d2509fbf6db7e946120be151a82ae6a7baf94ccf`** (2026-12-08) |
| Bản đóng gói | `handoff/hcmtrail-main-d2509fb.tar.gz` — 310 297 B, sha256 `817ab679ad8e0c8eb6b32dc24020f061306cb90cbdfd2eeaffb376defb3e9d7b`, 110 mục, tiền tố `hcmtrail-d2509fb/` |
| Nội dung | **45 file `.sol`**, **9 file `.rs`**, 3 script `.mjs`, `foundry.toml`, `docs/`, `audit/`, `test/` |

Lệnh chuẩn để lấy lại đúng trạng thái này:

```bash
git clone https://github.com/marssapcex/mobubu-wallet
cd mobubu-wallet
git checkout d2509fbf6db7e946120be151a82ae6a7baf94ccf
# hoặc, không cần git:
mkdir hcmtrail && tar -xzf handoff/hcmtrail-main-d2509fb.tar.gz -C hcmtrail --strip-components=1
```

## 1. Trong repo có gì

Hai nửa, một hợp đồng tham chiếu (đọc `README.md` trước, rồi `docs/HANDOFF.md`):

**Solidity (45 file)** — thứ đang chạy được trên devnet:

| Đường dẫn | Nội dung |
|---|---|
| `contracts/ethereum/EthPoolState.sol` | máy trạng thái pool ETH: nạp, rút, bảng 3–30 ghế, `commitRoot()` |
| `contracts/ethereum/EthShieldedPool.sol` | bản deploy được, ghim chain 31337 + verifier |
| `contracts/ethereum/EthFeeStaking.sol` | phí 9 bps, kỳ 30 ngày, rebate relayer |
| `contracts/ethereum/HcmtToken.sol` | token phí |
| `contracts/vault/NativeNoteTree.sol` | cây note 32 tầng (chèn không gộp, gộp theo lô) |
| `contracts/vault/NativeNoteDeposits.sol` | commitment, chia note, phí tính một lần |
| `contracts/vault/NativeStark.sol` | adapter verifier: offset proof, ghim codehash |
| `contracts/vendor/nonos/**` | verifier DEEP-FRI (MIT, đã ghim) + `chunk0..2.hex` + `spec/not-before` |
| `contracts/research/stark256/**` | FRI 256-bit nghiên cứu + `Fp8Tower.sol` (bản Solidity của tháp Fp8) |
| `audit/solidity/*.t.sol` (11 file) | forge: unit, symbolic, stateful invariant, reorg, stake |
| `test/fixtures/*.sol` (3 file) | fixture cho forge |

**Rust (`circuit/`, 9 file, không dependency ngoài)** — proof system zk-STARK hậu lượng tử:

| File | Nội dung |
|---|---|
| `src/blake2b512.rs` | BLAKE2b-512 RFC 7693, streaming, tách miền bằng `personal` 16 byte, wipe state |
| `src/field.rs` · `src/fp8.rs` | Goldilocks; Fp2/Fp4/Fp8, serialize 64 B |
| `src/fri.rs` | FRI trên Fp8: blowup/queries/grinding, tầng cuối hằng, `verify_release` là cổng |
| `src/batch.rs` | mở khoá Merkle gộp (mỗi vị trí gửi một lần) |
| `src/merkle.rs` · `src/transcript.rs` | cây depth 32; Fiat–Shamir trên BLAKE2b-512 |
| `src/lib.rs` | `PROTOCOL_LABEL`, `ReleaseGate` |
| `src/bin/kat.rs` | KAT + bảng soundness + số đo FRI |

## 2. Đã kiểm lại hôm nay (không phải chép từ README)

Chạy trên worktree sạch của đúng commit trên, linux x86_64, rustc 1.88.0, node v22.22.3:

```
cd circuit && cargo test --offline          →  73 passed; 0 failed; 0 warnings
cargo run --offline --release --bin kat     →  bảng soundness + số đo FRI khớp README
npm install && npm run build                →  30 640 B initcode pool · 16 248 B runtime pool · 8 843 B staking
```

Số đo FRI tái lập được (release, digest 64 B, layout `batched`):

| domain | blowup | queries | grind | bit | proof | prove | verify |
|---|---|---|---|---|---|---|---|
| 2^16 | 2^5 | 48 | 18 | 258/129 | **333 380 B** | 596,0 ms | 7,0 ms |
| 2^16 | 2^3 | 86 | 0 | 258/129 | 516 196 B | 571,8 ms | 13,8 ms |
| 2^14 | 2^5 | 48 | 18 | 258/129 | 215 460 B | 224,5 ms | 5,5 ms |
| 2^12 | 2^5 | 48 | 18 | 258/129 | 128 276 B | 49,1 ms | 3,8 ms |

**Chưa kiểm lại được ở đây:** `forge test` (README ghi 31/31). Foundry không cài được trong
sandbox này — release asset của GitHub bị chặn (`release-assets.githubusercontent.com` không
nối được, đã thử). Nếu máy mới có mạng bình thường thì chạy `FOUNDRY_PROFILE=stateful forge test`
và ghi lại kết quả thật, đừng chép 31/31 mà không chạy.

## 3. Việc còn thiếu — đúng thứ tự, lấy từ `docs/HANDOFF.md` §2

1. **Nối `batch` vào `prove/verify`** — để `batched_size` (333 KB) thành kích thước proof thật
   thay vì chỉ là đường đo. *Xong khi:* `verify(&proof, label)` không cần `answers`, test cũ xanh.
2. **Chốt L1 hay L2** — 333 KB ⇒ ~5,3 M gas calldata, vượt ngân sách 4 M; hoặc digest 32 byte
   (~170 KB), hoặc off-chain + checkpoint root. Ghi quyết định vào `docs/PQ-PROFILE.md` §5b.
3. **Verifier Solidity thật** (`FriBlake2b.sol` + `NativeStark256.sol`) — verify một proof do Rust
   sinh, trên devnet, **có số gas**. BLAKE2b-512 trên EVM phải tự viết (EIP-152 chỉ là BLAKE2**F**).
4. **AIR cho quan hệ rút note** — nullifier + đường Merkle + giá trị. Đây là mốc biến "FRI" thành
   "STARK cho một câu phát biểu thật".
5. Client note (AES-256-GCM at-rest, CSPRNG) · 6. ML-KEM-1024 / ML-DSA-87 / LMS · 7. test BLAKE2b
   toàn dải 0…1100 B đối chiếu `hashlib` trong CI · 8. giữ `releaseAllowed: false`.

## 4. Luật không được vi phạm

- **Không tuyên bố điều chưa đo.** Không "an toàn hậu lượng tử", không "CNSA 2.0 compliant".
- Số nào cũng phải kèm lệnh + máy. Không chép số từ README mà không chạy lại.
- Không tự bịa test vector: tính bằng `hashlib`/Python trước, rồi ghim.
- `pool/release-policy.mjs` phải giữ `releaseAllowed: false` cho tới khi có audit độc lập.
- Đừng thử lại các đường đã chết trong sandbox: `crates.io`, `static.rust-lang.org`,
  `binaries.soliditylang.org`, release asset GitHub, `apt-get` (xem `docs/HANDOFF.md` §4.5).

## 5. Prompt dán thẳng cho agent tiếp theo

> Repo: https://github.com/marssapcex/mobubu-wallet, nhánh `main`, commit
> `d2509fbf6db7e946120be151a82ae6a7baf94ccf` (hoặc giải nén `handoff/hcmtrail-main-d2509fb.tar.gz`).
> Đọc `README.md`, `docs/HANDOFF.md`, `docs/PQ-PROFILE.md` trước khi viết dòng nào.
> Trạng thái đã kiểm ngày 2026-11-18: `cd circuit && cargo test --offline` → 73/73 xanh;
> `npm install && npm run build` → 30 640 / 16 248 / 8 843 B. `forge test` chưa chạy lại được.
> Việc của bạn, theo đúng thứ tự trong `docs/HANDOFF.md` §2: (1) nối `batch` vào `prove/verify`;
> (2) chốt L1 hay L2 và ghi vào `docs/PQ-PROFILE.md` §5b; (3) viết verifier Solidity
> (`FriBlake2b.sol` + `NativeStark256.sol`) và đo gas thật; (4) AIR cho quan hệ rút note.
> Mỗi mốc: commit riêng, test xanh, số đo kèm lệnh, không tuyên bố gì chưa đo.
> Không được đổi `releaseAllowed` khỏi `false`.

## 6. Ghi chú về các nhánh khác

`arena/fdbaf4d0-mobubu-wallet` (nhánh của phiên viết tài liệu này) là **một snapshot khác** của
repo: nó có thêm lớp ZIP 2005 / Ironwood (Rust) nhưng **thiếu toàn bộ Solidity, `audit/`,
`foundry.toml`, `pool/`, `README.md`** — hai nhánh không có tổ tiên chung. Muốn mang lớp ZIP 2005
sang `main` thì phải **port từng file**, tuyệt đối không merge hai cây này.
