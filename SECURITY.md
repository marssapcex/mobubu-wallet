# Security status

Cập nhật: 2026-11-18 · nhánh `arena/32000e7e-mobubu-wallet`

## Tóm tắt một dòng

**Đây là lab, không phải bản phát hành.** Không có audit độc lập, không có deployment
mainnet, `releaseAllowed: false`, và proof hiện tại là statement của NON-OS chứ không phải
statement riêng của HCMTrail.

## Đã kiểm gì

| Hạng mục | Kết quả | Bằng chứng |
| --- | --- | --- |
| Solidity, kế toán pool/batch/refund | 24 test Forge PASS (fuzz + invariant + 3 campaign kịch bản) | `audit/solidity/`, `docs/AUDIT-SOLIDITY.md` |
| Stateful trên bản đã sửa F-1 | 6 bất biến × 512 × 128 = 393.216 lời gọi PASS | `FOUNDRY_PROFILE=stateful` |
| Reorg/replay (bài học THORChain 31/10) | 5 kịch bản PASS | `audit/solidity/ReorgScenarios.t.sol` |
| JS client + keeper + relayer + CLI + bảng rút + lab server | 37 test PASS | `npm test` |
| Proof thật qua verifier thật | 1 proof 95.752 B, withdraw **4.086.837 gas** (trước khi gộp cây: 8.238.300); `prover.wasm` 768.261 B, sha256 `8478b5b0…89f0`, build lại hai lần trùng hash | `npm run test:pool:key` (job CI `prover`) |
| Prover trong trình duyệt thật | 1 proof 95.656 B / 343,8 s (Chromium 131) | `npm run test:prover:browser` |
| Pin của zk-STARK | sha256 + image/params khớp upstream | `npm run check:stark` |
| Token HCMT | fuzz 65.536 ca, Halmos 15 đường | `audit/solidity/TokenAudit.t.sol` |

## Phát hiện đang mở (chưa sửa)

| # | Mức | Nội dung |
| --- | --- | --- |
| ~~F-3~~ | Đã xoá cùng tính năng | Khoá note cross-lane không có hạn hoàn. Toàn bộ đường liên mạng (Arbitrum/Base) đã bị xoá; pool chỉ còn Ethereum L1. |
| ~~F-10~~ | Đã sửa | `refundPart` từng không trừ `funded`/`parts` của vé ⇒ rời bảng rồi vào lại tạo vé "đủ" nhưng thiếu escrow. Đã sửa + test. |
| ~~F-11~~ | Đã đổi thiết kế | Ghế đã xếp hàng giờ rời được ngay (`_unqueue`), hạn bảng đặt lại khi còn dưới 2 ghế. |
| ~~F-12~~ | Đã sửa | View đếm ghế theo log bị cũ sau khi có người rời → đọc `getBatch` cho bảng chưa chi. |
| ~~F-7~~ | Đã sửa | Root chỉ sống trong cửa sổ 100 lần publish (`NativeNoteTree.isKnownRoot`); proof trên root cũ ⇒ `UnknownRoot`. Test: `test/note-tree.test.mjs`. |
| F-9 | Thông tin | Proof không có `notAfter`: tx kẹt mempool qua reorg vẫn hợp lệ vô hạn (vẫn một lần dùng). |
| F-2 | Thấp | Vé 1 wei chỉ ràng buộc 223 bit. |
| F-8 | Thông tin | Chi lô all-or-nothing; một người nhận từ chối làm cả lô revert (~35k gas/người). |

F-1 (lô đầy khoá làn), F-6 (comment tràn) và F-7 (root vĩnh viễn) **đã sửa**, mỗi cái có test đỏ-trước-xanh-sau.

## Giả định tin cậy (không kiểm được trong repo này)

1. **Ethereum L1 finality**: bản này chỉ còn một chain. Giả định tin cậy duy nhất về hạ tầng là
   finality của Ethereum L1; không còn sequencer, bridge hay outbox của rollup nào trong
   đường tiền. (Chính vì vậy Arbitrum và Base đã bị xoá — xem README.)
2. **Toán học STARK**: không có kết luận soundness. Verifier là của NON-OS (chưa audit độc
   lập, chỉ Sepolia). Test Foundry dùng fixture keccak; verifier thật chỉ chạy trong nhánh JS.
3. **Prover**: không chống được prover độc hại — nhưng proof sai thì verifier từ chối.
4. **Gộp cây**: sau một lần rút, note tiền dư chỉ provable khi có ai đó gọi `commitRoot()`.
   Hàm này mở, không tham số, không có quyền đặc biệt và không đổi số dư — nhưng nếu không
   ai gọi thì note đó nằm chờ vô hạn. Keeper gọi sau mỗi lần chi; đây là **giả định vận
   hành**, không phải bất biến on-chain. `deposit`/`depositBatch` không phụ thuộc nó.

## Báo lỗi

Mở issue trong repo, kèm: phiên bản commit, lệnh tái lập, và mức ảnh hưởng. Không gửi kèm
note secret/nháp proof thật.
