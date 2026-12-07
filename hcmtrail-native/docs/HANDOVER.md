# Bàn giao — trạng thái, cách nghiệm thu, việc còn lại

Ngày: 2026-11-18 · Nhánh `arena/32000e7e-mobubu-wallet` · PR #5

Mục đích: để người nhận repo biết **cái gì chạy được ngay**, **cái gì phải build**, **cái gì
chưa viết**, và nghiệm thu bằng lệnh nào. Không có mục nào ở đây yêu cầu tin vào lời nói.

## 1. Trong hộp có gì

| Lớp | File | Trạng thái |
| --- | --- | --- |
| Hợp đồng | `contracts/ethereum/*.sol` (6 file sản phẩm), `contracts/vault/*.sol` (3) | ✅ |
| Verifier + chương trình STARK | `contracts/vendor/nonos/**` (MIT), `spec/not-before/**` (161 KB, gồm proof thật) | ✅ |
| Prover | `pool/prover-wasm.rs`, `pool/wasm.mjs`, `scripts/build-pool-wasm.sh`, worker ở gốc repo `apps/eth-pool/proof-worker.mjs` | ⚠️ binary phải tự build |
| Client | `pool/protocol.mjs`, `local.mjs`, `view.mjs`, `keeper`, `relayer` | ✅ module, không CLI |
| Test | `test/*.test.mjs` (37), `audit/solidity/*.t.sol` (34) | ✅ |
| Tài liệu | `README.md`, `SECURITY.md`, `LICENSES.md`, `docs/*`, `audit/CHECKLIST.md` | ✅ |
| Deploy | `scripts/build-vault.mjs` (devnet only) | ⚠️ chưa có mainnet |

## 2. Nghiệm thu trên máy sạch (11 bước, ~5 phút, không cần Rust/Foundry)

```bash
cd hcmtrail-native
npm i                            # 1
npm run build:pool:legacy        # 2 → 30.640 / 16.248 / 8.843 B (runtime cách trần EIP-170 8.328 B)
npm test                         # 3 → 37/37 (đo được ~115 s)
npm run check:stark              # 4 → toàn bộ pin KHỚP
node -e 'console.log(require("./contracts/vendor/nonos/spec/not-before/transfer-eth-shape1/publics.json").publics.length)'  # 5 → 37
sha256sum contracts/vendor/nonos/chunk*.hex | cut -c1-16        # 6 → 7097bd97… cf67feac… 599369fe…
grep -n 'STARK_IMAGE' contracts/vault/NativeStark.sol           # 7 → 0x4364151e…2429
grep -n 'releaseAllowed' pool/release-policy.mjs                # 8 → false
npx hcmtrail quote 0.25                                         # 9 → phí 9 bps, số note
npx hcmtrail seats                                              # 10 → 3..30 ghế mỗi bảng
npx hcmtrail prover                                             # 11 → báo rõ wasm chưa có
```

Bước 3–4 phải xanh trên máy **không có** Rust/Foundry. Nếu đỏ, dừng lại và báo lỗi kèm output.

## 3. Nghiệm thu phần zk-STARK (cần toolchain)

```bash
# Foundry 1.x + solc 0.8.24 (Paris, optimizer 200)
forge test --match-path 'audit/solidity/*' --no-match-contract '^StatefulInvariantTest$'   # 24 test
FOUNDRY_PROFILE=stateful forge test --match-contract '^StatefulInvariantTest$'             # 6 bất biến

# rustc 1.88.0 + wasm32-unknown-unknown (đúng phiên bản, script từ chối bản khác)
npm run build:pool:legacy:wasm   # → build/eth-pool/prover.wasm 768.261 B
npm run test:pool:key            # → proof ~95 KB, withdraw ~8,2 M gas
```

Không có toolchain trong sandbox bàn giao (`static.rust-lang.org`, `sh.rustup.rs` và mirror Debian
đều không truy cập được, không có quyền root), nên hai lệnh WASM **đã chạy trong CI**: job `prover`
của `.github/workflows/eth-pool.yml` build `prover.wasm` **768.261 B**, build lại lần hai và đòi
hash trùng, rồi chạy `test:pool:fresh` + `test:pool:key` — cả hai xanh. sha256
`8478b5b077ac2174fd98b7678ddcd87efb7317e7798cd4bf9c4f991fc3e289f0`, trùng trên hai lần chạy
độc lập; artifact `eth-pool-prover-wasm` giữ 90 ngày. Bộ Forge thì vẫn chưa chạy lại ở đâu cả.

Số đo trong môi trường này (job CI `prover`, sau khi gộp cây theo lô): proof **93.096–96.488 B**,
withdraw **4.037.640–4.107.790 gas** — gas đi theo kích thước proof khoảng 20 gas mỗi byte, nên
đây là một khoảng chứ không phải hằng số (trước khi gộp cây: 95.656 B / 8.238.300 gas). Coverage
**75/83 hàm · 513/586 dòng (87,5%)** là số đo *trước* khi bỏ phần liên mạng và trước khi đổi
cây; chưa đo lại vì sandbox này không có Foundry.

## 4. Việc còn lại, theo thứ tự nên làm

1. ~~Tối ưu gas~~ **đã làm**: 8,24 M → **4,04–4,11 M** bằng chèn lá theo lô + `commitRoot`;
   ghi chú và bất biến còn thiếu ở `docs/AUDIT-SOLIDITY.md` §5.7. Việc kế tiếp là viết bất
   biến Foundry cho `publishedCount ≤ leafCount` và cho liveness của lần gộp.
3. **F-9**: cân nhắc `notAfter` trong `PoolSpend` (đổi ABI, cần epoch chuyển tiếp).
4. **Mức 3 của zk**: statement riêng (batch clearing + luật 9 bps) nếu muốn khác NON-OS —
   nhiều tuần, cần môi trường Rust, xem `docs/HANDOFF-STARK.md`.
5. **Audit độc lập** trước mọi giá trị thật; hiện chưa có, và upstream cũng tự ghi "before any
   external audit", chỉ Sepolia.
6. **Quyết định license**: prover AGPL-3.0 (xem `LICENSES.md`) trước khi thương mại hoá.
7. ~~Xác minh địa chỉ outbox/messenger~~ — **không còn áp dụng**: Arbitrum, Base và toàn bộ
   đường liên mạng đã bị xoá. Pool chỉ còn một deployment trên Ethereum L1.

## 5. Điều không được làm khi chưa hoàn tất 4 và 5

- Bật `releaseAllowed` thành `true`.
- Cho phép `build-pool-wasm.sh` chạy không kèm `--legacy-devnet`.
- Nhận tiền thật vào pool này.

## 6. Nơi tra cứu nhanh

| Câu hỏi | File |
| --- | --- |
| Kiến trúc + đối chiếu Tornado | `README.md` |
| Rủi ro đang mở, giả định tin cậy | `SECURITY.md` |
| Phát hiện → bản sửa → bài test | `audit/CHECKLIST.md` |
| Chi tiết campaign + coverage | `docs/AUDIT-SOLIDITY.md` |
| Ranh giới zk-STARK, việc còn lại | `docs/HANDOFF-STARK.md` |
| Bảng rút 3–30 ghế, xếp hạng, relayer tự chi | `docs/ETH-BOARD.md` |
| Checklist đầy đủ để dựng mixer cross-chain PQ | `docs/BUILD-A-MIXER.md` |
| License từng phần | `LICENSES.md` |

## 7. Đã xoá khỏi repo (vòng dọn dẹp 2026-11-18)

Repo này từng chứa cả thứ không liên quan tới ví. Đã xoá, và mọi thứ vẫn lấy lại được từ lịch sử
(`git checkout ff562a8 -- <đường dẫn>`):

| Đã xoá | Vì sao |
| --- | --- |
| `research/continuum/**` (60 file, 837 KB) | dự án nghiên cứu thị trường Aave V4 riêng, không dòng nào được ví hay test dùng |
| `docs/WHITEPAPER.md`, `docs/WHITEPAPER.en.md` | bản thiết kế 4 chain (HyperEVM/TRON/Arbitrum/Base) đã bỏ từ vòng 4 |
| `docs/whitepaper/*.pdf` | bản xuất PDF của hai tài liệu trên và của whitepaper pool 0.1; nguồn Markdown vẫn còn |

Giữ lại `docs/WHITEPAPER.eth-pool.vi.md` (bản nghiên cứu 0.1 của đúng pool này, có ghi rõ là bản
trước phí/staking và trỏ sang tài liệu hiện hành); chỉ sửa con số mục tiêu lô 5–100 thành 3–30 cho
khớp hợp đồng.
