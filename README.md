# hcmtrail — pool note ETH + proof system hậu lượng tử

Hai nửa, một hợp đồng tham chiếu:

- **Solidity** (43 file): pool ETH một chain, cây note depth 32, adapter verifier DEEP-FRI,
  staking phí HCMT. Đây là thứ đang chạy được trên devnet.
- **`circuit/`** (Rust, không dependency): proof system zk-STARK mới, hậu lượng tử, viết từ
  đặc tả. Mốc 1 + 2 xong: primitive, tháp Fp8, FRI có grinding (blowup 32 / 48 truy vấn / 18 bit
  PoW ⇒ 258 bit cổ điển) và đã **đo** kích thước proof: 333 KB ở trace 2^16. Chưa có AIR, chưa có verifier Solidity — xem `docs/PQ-PROFILE.md` §5b, §6.

```
circuit/                 zk-STARK hậu lượng tử (Rust, không dependency) — xem circuit/README.md
contracts/ethereum/      EthPoolState · EthShieldedPool · EthFeeStaking · HcmtToken
contracts/vault/         NativeNoteTree · NativeNoteDeposits · NativeStark
contracts/vendor/nonos/  verifier DEEP-FRI (MIT upstream, đã ghim) + chunk0..2.hex + spec/not-before
contracts/research/stark256/  FRI 256-bit nghiên cứu + Fp8Tower.sol (bản Solidity của tháp Fp8)
audit/solidity/          11 file test Forge
test/fixtures/           3 fixture Solidity
pool/release-policy.mjs  17 dòng: chặn mọi build không phải lab
scripts/                 build-vault.mjs · compile.mjs
docs/PQ-PROFILE.md       CNSA 2.0: chọn gì, loại gì, tham số, lộ trình 6 mốc
docs/HANDOFF.md          bàn giao: đã có gì, thiếu gì, tối ưu gì, cách cài lại công cụ
foundry.toml · package.json · LICENSES.md · SECURITY.md
```

## Đọc gì trước

| File | Nội dung |
|---|---|
| `contracts/ethereum/EthPoolState.sol` | máy trạng thái pool: nạp, rút, bảng 3–30 ghế, `commitRoot()` |
| `contracts/ethereum/EthShieldedPool.sol` | bản deploy được: ghim chain 31337 + verifier |
| `contracts/vault/NativeNoteTree.sol` | cây note 32 tầng: chèn không gộp, gộp theo lô |
| `contracts/vault/NativeNoteDeposits.sol` | commitment, chia note, phí tính một lần |
| `contracts/vault/NativeStark.sol` | adapter verifier: offset proof, ghim codehash |
| `contracts/ethereum/EthFeeStaking.sol` | phí 9 bps, kỳ 30 ngày, rebate relayer |
| `circuit/src/fri.rs` | FRI trên Fp8, BLAKE2b-512, tầng cuối hằng số, grinding (PoW), tham số hoá blowup/queries |
| `circuit/src/blake2b512.rs` | hash của toàn hệ: transcript, node Merkle, tag tách miền |

## Build

Rust (1.88.0, đúng bản đã build proof cũ; toolchain lấy từ npm, xem `circuit/README.md`):

```bash
export PATH=$HOME/.local/rust188/sysroot/bin:$PATH
cd circuit
cargo test --offline                      # 73 test
cargo run --offline --release --bin kat   # KAT + bảng soundness + số đo FRI
```

Solidity (solc 0.8.24, Paris, optimizer 200):

```bash
npm install
npm run build      # 30.640 / 16.248 / 8.843 B
```

Forge (audit suite): `FOUNDRY_PROFILE=stateful forge test` → 31/31, seed `0x4a554e4532303236`.

## Hồ sơ hậu lượng tử

`docs/PQ-PROFILE.md`: CNSA 2.0 (ML-KEM-1024, ML-DSA-87, LMS/XMSS, SHA-384/512, AES-256), cái gì
bị loại (P-256/X25519/Ed25519, secp256k1, BN254/BLS12-381, Groth16/KZG, Poseidon làm transcript,
trường 64-bit, QKD, hybrid), tham số mục tiêu (Fp8, 86 truy vấn ⇒ 258 bit cổ điển / 129 bit
lượng tử) và lộ trình. Ghi chú thẳng: CNSA 2.0 **không** phủ zk proof, nên không được tự nhận
"CNSA compliant" cho proof system.

## Luật không được vi phạm

`pool/release-policy.mjs` chặn mọi build không phải lab: cần **≥256-bit soundness cổ điển** và
**bằng chứng lượng tử riêng cho mục tiêu 128-bit**. Chưa có profile nào đạt. **Không nhận ETH thật.**

## Đã xoá, lấy lại thế nào

App, client, keeper, relayer, prover Rust cũ, JS test, CI vẫn nằm trong lịch sử:

```bash
git checkout 5f2dc10 -- <đường-dẫn>
```
