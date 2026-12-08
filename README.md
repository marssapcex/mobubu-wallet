# hcmtrail — chỉ còn Solidity

**43 file Solidity** + đúng những file cần để biên dịch chúng. Không app, không client, không
prover Rust, không JS test, không CI, không tài liệu dài.

```
contracts/ethereum/      EthPoolState · EthShieldedPool · EthFeeStaking · HcmtToken
contracts/vault/         NativeNoteTree · NativeNoteDeposits · NativeStark
contracts/vendor/nonos/  verifier DEEP-FRI (MIT upstream, đã ghim) + chunk0..2.hex + spec/not-before
contracts/research/stark256/  FRI 256-bit nghiên cứu (không dùng cho tiền thật)
audit/solidity/          11 file test Forge
test/fixtures/           3 fixture Solidity
pool/release-policy.mjs  17 dòng: chặn mọi build không phải lab
scripts/                 build-vault.mjs · compile.mjs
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
| `contracts/ethereum/HcmtToken.sol` | 100.000 HCMT cấp cố định |

## Build

```bash
npm install
npm run build     # solc 0.8.24, Paris, optimizer 200
```

Kết quả: **30.640 B** init+args · **16.248 B** runtime · **8.843 B** staking (còn 8.328 B tới
trần EIP-170 24.576 B). Build chỉ sinh devnet, không deploy.

## Luật không được vi phạm

`pool/release-policy.mjs` chặn mọi build không phải lab: cần **≥256-bit soundness cổ điển** và
**bằng chứng lượng tử riêng cho mục tiêu 128-bit**. Chưa có profile nào đạt. **Không nhận ETH thật.**

## Đã xoá, lấy lại thế nào

App, client, keeper, relayer, prover Rust, JS test, docs, CI vẫn nằm trong lịch sử:

```bash
git checkout 5f2dc10 -- <đường-dẫn>     # 5f2dc10 = commit cuối trước khi dọn
```
