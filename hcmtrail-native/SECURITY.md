# Security status

Cập nhật: 2026-11-18 · nhánh `arena/32000e7e-mobubu-wallet`

## Tóm tắt một dòng

**Đây là lab, không phải bản phát hành.** Không có audit độc lập, không có deployment
mainnet, `releaseAllowed: false`, và proof hiện tại là statement của NON-OS chứ không phải
statement riêng của HCMTrail.

## Đã kiểm gì

| Hạng mục | Kết quả | Bằng chứng |
| --- | --- | --- |
| Solidity, kế toán pool/batch/refund | 34 test Forge PASS (fuzz + invariant + 3 campaign kịch bản) | `audit/solidity/`, `docs/AUDIT-SOLIDITY.md` |
| Stateful trên bản đã sửa F-1 | 6 bất biến × 512 × 128 = 393.216 lời gọi PASS | `FOUNDRY_PROFILE=stateful` |
| Cross-lane (khoá/chi/huỷ/hoàn, retry, làn sai, gói giả) | 9 kịch bản PASS | `audit/solidity/NetworkScenarios.t.sol` |
| Reorg/replay (bài học THORChain 31/10) | 5 kịch bản PASS | `audit/solidity/ReorgScenarios.t.sol` |
| JS client + keeper + relayer | 22 test PASS | `npm test` |
| Proof thật qua verifier thật | 1 proof 95.656 B, withdraw 8,24 M gas | `npm run test:pool:key` |
| Prover trong trình duyệt thật | 1 proof 95.656 B / 343,8 s (Chromium 131) | `npm run test:prover:browser` |
| Pin của zk-STARK | sha256 + image/params khớp upstream | `npm run check:stark` |
| Token HCMT | fuzz 65.536 ca, Halmos 15 đường | `audit/solidity/TokenAudit.t.sol` |

## Phát hiện đang mở (chưa sửa)

| # | Mức | Nội dung |
| --- | --- | --- |
| F-3 | Thấp (thiết kế) | Khoá note cross-lane không có hạn hoàn theo thời gian; chỉ có `retryAcross`. Cần keeper + theo dõi `outboundNative`. |
| F-7 | Thông tin | `knownRoot` không bao giờ bị xoá; proof cầm bao lâu cũng được. |
| F-9 | Thông tin | Proof không có `notAfter`: tx kẹt mempool qua reorg vẫn hợp lệ vô hạn (vẫn một lần dùng). |
| F-2 | Thấp | Vé 1 wei chỉ ràng buộc 223 bit. |
| F-8 | Thông tin | Chi lô all-or-nothing; một người nhận từ chối làm cả lô revert (~35k gas/người). |

F-1 (lô đầy khoá làn) và F-6 (comment tràn) **đã sửa**, có test đỏ-trước-xanh-sau.

## Giả định tin cậy (không kiểm được trong repo này)

1. **Finality của bridge**: hợp đồng tin `outbox`/`messenger` đã cấu hình. `Transport.check`
   chỉ kiểm "địa chỉ có code", không kiểm danh tính bridge chính thức.
2. **Toán học STARK**: không có kết luận soundness. Verifier là của NON-OS (chưa audit độc
   lập, chỉ Sepolia). Test Foundry dùng fixture keccak; verifier thật chỉ chạy trong nhánh JS.
3. **Prover**: không chống được prover độc hại — nhưng proof sai thì verifier từ chối.

## Báo lỗi

Mở issue trong repo, kèm: phiên bản commit, lệnh tái lập, và mức ảnh hưởng. Không gửi kèm
note secret/nháp proof thật.
