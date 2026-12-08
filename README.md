# hcmtrail — chỉ còn Solidity

Repo này giờ chỉ giữ **hợp đồng Solidity** và đúng những file cần để biên dịch chúng.
Không còn app, client, keeper, relayer, prover Rust, JS test, CI hay tài liệu dài.

## Đọc gì trước

| File | Nội dung |
|---|---|
| `hcmtrail-native/contracts/ethereum/EthPoolState.sol` | máy trạng thái pool: nạp, rút, bảng 3–30 ghế, `commitRoot()` |
| `hcmtrail-native/contracts/ethereum/EthShieldedPool.sol` | bản deploy được: ghim chain 31337 + verifier |
| `hcmtrail-native/contracts/vault/NativeNoteTree.sol` | cây note 32 tầng, chèn không gộp + gộp theo lô |
| `hcmtrail-native/contracts/vault/NativeNoteDeposits.sol` | commitment, chia note, phí tính một lần |
| `hcmtrail-native/contracts/vault/NativeStark.sol` | adapter verifier: offset proof, ghim codehash |
| `hcmtrail-native/contracts/ethereum/EthFeeStaking.sol` | phí 9 bps, kỳ 30 ngày, rebate relayer |
| `hcmtrail-native/contracts/ethereum/HcmtToken.sol` | 100.000 HCMT cấp cố định |

Phụ trợ: `contracts/vendor/nonos/**` là verifier DEEP-FRI (MIT, của upstream, đã ghim);
`contracts/research/stark256/**` là FRI 256-bit nghiên cứu (không dùng cho tiền);
`audit/solidity/*.sol` là bộ test Forge; `test/fixtures/*.sol` là fixture.

## Build

```bash
cd hcmtrail-native
npm install
npm run build     # solc 0.8.24, Paris, optimizer 200
```

Kết quả hiện tại: **30.640 B** init+args · **16.248 B** runtime · **8.843 B** staking
(còn 8.328 B tới trần EIP-170 24.576 B). Build chỉ sinh devnet, không deploy.

## Luật không được vi phạm

`hcmtrail-native/pool/release-policy.mjs` chặn mọi build không phải lab: cần
**≥256-bit soundness cổ điển** và **bằng chứng lượng tử riêng cho mục tiêu 128-bit**.
Chưa có profile nào đạt. **Không nhận ETH thật.**

## Đã xoá, lấy lại thế nào

Toàn bộ phần đã bỏ (app, `pool/`, prover Rust, JS test, docs, CI, whitepaper) vẫn nằm trong lịch sử:

```bash
git checkout 5f2dc10 -- <đường-dẫn>
```

`5f2dc10` là commit cuối trước khi dọn. Lấy tất cả: `git revert <commit-dọn-dẹp>`.
