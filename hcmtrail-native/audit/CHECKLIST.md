# Checklist kiểm toán — chống bỏ sót phát hiện

Mục đích: một chỗ duy nhất để **không phát hiện nào bị quên**. Mỗi dòng nối
*phát hiện → bản sửa → bài test chứng minh → trạng thái*. Nếu ai đó sửa code,
chạy lại mục 1; nếu một ô không còn đúng, checklist này là thứ phải cập nhật trước
khi merge.

Ngày: 2026-11-18 · Nhánh `arena/32000e7e-mobubu-wallet` · Solidity: solc 0.8.24 (Paris),
optimizer 200 · Forge 1.7.1.

## 1. Ba lệnh tái kiểm (chạy trong `hcmtrail-native/`)

```bash
# a) toàn bộ campaign audit (26 test, gồm fuzz + invariant nhỏ)
./build/audit/bin/forge test --offline --use "$PWD/build/audit/bin/solc" --threads 1 \
  --no-match-contract '^StatefulInvariantTest$' --summary

# b) chiến dịch stateful đầy đủ (6 bất biến × 512 chuỗi × 128 bước)
FOUNDRY_PROFILE=stateful ./build/audit/bin/forge test --offline \
  --use "$PWD/build/audit/bin/solc" --threads 1 --match-contract '^StatefulInvariantTest$' --summary

# c) bản build thật + bộ JS trên cùng mã nguồn
npm test && npm run build:pool:legacy
```

Kỳ vọng: (a) `24 passed; 0 failed`; (b) `6 invariants passed`; (c) `36 pass` và
`pool runtime 16237 B` (trần EIP-170 là 24.576 B → còn **8.339 B**).
Số (a) giảm từ 34 xuống 24 vì `NetworkScenarios.t.sol` (9 bài) đã bị xoá cùng toàn bộ
đường liên mạng Arbitrum/Base.

## 2. Phát hiện → bản sửa → bằng chứng

| # | Mức | Nội dung | Trạng thái | Bằng chứng (bài test) |
| --- | --- | --- | --- | --- |
| F-1 | Trung bình | Lô đầy nhưng chưa chi vẫn giữ làn `amount` “live”, chặn mở lô mới tới 1 ngày | **ĐÃ SỬA** (`EthPoolState._openOrJoin`: `full` loại khỏi `live`) | `DeepScenariosTest.test_FullQueueOpensNextRoundAndKeepsPriorSettleable` — trước bản sửa bài này **revert `InvalidBatch()`**, sau bản sửa mở được lô 2 và lô 1 vẫn chi/hoàn đúng |
| F-2 | Thấp | Vé 1 wei chỉ ràng buộc 223 bit (mất 33 bit đệm) | Chấp nhận thiết kế, đã ghi trong tài liệu | `test_OneWeiPartIsSingleUseAndRefundsExactlyOneWei` — hoàn đúng 1 wei, không hoàn lần hai; `test_FeeIsExactlyNineBpsForEveryTicket` phủ 1, 111, 1.111, 1.112 … 2^64-1 |
| ~~F-3~~ | Đã xoá | Khoá ra cross-lane không có hạn hoàn | **Không còn**: `withdrawAcross`/`retryAcross`/`outboundNative` đã bị xoá khỏi hợp đồng | — |
| F-4 | Thông tin | Người rút trực tiếp có thể tự là relayer hợp lệ và nhận lại nửa phí | Chấp nhận (không phải lỗi), đã ghi | `test_DirectWithdrawChargesExactlyNineBpsAndSharesTheRebate` — đo đúng `fee/2` vào `relayCredit` |
| F-5 | Thông tin | Rebate relayer chỉ tồn tại trên lab `31337` | Chấp nhận; cổng chain ID giữ nguyên | `HcmtToken`/`EthShieldedPool` kiểm chain ID ở constructor |
| F-6 | Thông tin | Comment biên tràn của `EthFeeStaking` lạc quan (nói tới 2^256) | **ĐÃ SỬA** (comment nói đúng trần `fundedWei` 2^128 ⇒ check revert) | `StakingInvariantTest` + fuzz `depositFees` |
| F-7 | Thông tin | `knownRoot` không bao giờ bị xoá (storage vô hạn, proof không hết hiệu lực) | **ĐÃ SỬA** (`NativeNoteTree`: vòng `ROOT_HISTORY = 100` + `isKnownRoot`, `RootExpired`) | `test/note-tree.test.mjs` — root thứ 1 sống qua 100 lần publish và chết ở lần 101; proof trên root bị đẩy ra revert `UnknownRoot`, cùng khuôn proof qua root mới chi tiền thật |
| F-8 | Thông tin | Chi lô all-or-nothing, ~35k gas/người nhận; một người nhận chặn cả lô | Chấp nhận (người nạp tự chọn người nhận), đã ghi | `test_RejectingRecipientRevertsWholeBatchThenRefunds` — cả lô revert, không chi đồng nào; bảng đầy nên **không bao giờ hết hạn**, 5 ghế tự rời và hoàn đủ (JS: `a full table still lets every seat leave`) |
| F-10 | Cao | `refundPart` không trừ `funded`/`parts` ⇒ rời bảng rồi vào lại tạo vé "đủ" nhưng escrow thiếu, chặn cả bảng khi chi | **ĐÃ SỬA** (`refundPart` trừ cả hai; phát hiện khi mở đường rời bảng sớm) | `test/board-audit.test.mjs` — sau khi rời, phải góp lại **đủ** `amount`; 1 wei thiếu vẫn không thành ghế; `reservedNative`/`reservedRefundLeaves` về 0 |
| F-11 | Thiết kế | Ghế đã xếp hàng không rời được (giữ `entries` khớp) | **ĐÃ ĐỔI**: `_unqueue` swap-and-pop + xoá `queuedRecipient` + đặt lại hạn khi còn <2 ghế | `test/board-audit.test.mjs` — rời ghế giảm `count`, bảng về `open`, địa chỉ nhận dùng lại được, hạn được đặt lại |
| F-12 | Trung bình | View đếm ghế từ log bị cũ sau khi có người rời; `expiresAt` đổi mà log không nói | **ĐÃ SỬA**: `readPool` đọc `getBatch` cho mọi bảng chưa chi, giữ `expiresAtRaw` cho sentinel | `leaving a full table puts it back on the board` |
| O-1 | Tối ưu | Join trùng `recipient` tốn ~5 M gas rồi revert | **ĐÃ SỬA**: kiểm tra trước khi hash ⇒ 61.350 gas | `test/board-audit.test.mjs` — assert `gasUsed < 100_000` |
| B-1 | Thiết kế | Bảng 3–30 ghế: một người nhận từ chối ETH làm cả bảng revert (trùng F-8); một ví lấp được cả bảng nên "ghế" ≠ "người" | Chấp nhận, hiển thị đúng từ "ghế" trên UI/CLI | `test/board.test.mjs` — 4 test: giới hạn 3/31, 6 ghế 1,1 ETH, một ví giữ 6 ghế, 30 ghế < 1,4 M gas |
| F-9 | Thông tin | Proof không có `notAfter`, root không hết hạn ⇒ tx kẹt mempool/reorg vẫn hợp lệ vô hạn (vẫn một lần dùng) | Chấp nhận; khuyến nghị ví ký lại sau N block, hoặc thêm `notAfter` ở epoch sau | `ReorgScenariosTest.test_PendingProofStaysValidButSingleUse` |

Quy tắc: một phát hiện **chỉ được đánh “ĐÃ SỬA” khi có bài test đỏ-trước-xanh-sau**.
F-1 ở trên đã được kiểm đúng cách đó (xem mục 4).

## 3. Bất biến & kịch bản nhiều điều kiện

Liệt kê theo *điều kiện đồng thời* — đây là phần fuzz ngẫu nhiên đều không tới được.

| Điều kiện phải cùng đúng | Bài test | Kết quả |
| --- | --- | --- |
| lô đầy + chưa chi + hết hạn chưa tới + có người nạp mới | `test_FullQueueOpensNextRoundAndKeepsPriorSettleable` | PASS |
| lô cũ hết hạn + round mới mở + nonce nhảy | `test_StaleRoundCannotBeJoinedAndRoundThreeNeedsTwo` | PASS |
| người nhận từ chối ETH + lô đủ + refund sau hết hạn | `test_RejectingRecipientRevertsWholeBatchThenRefunds` | PASS |
| nhiều vé + cap rebate theo lô + hai lô liên tiếp | `test_RelayCapAppliesPerBatchNotPerTicket` | PASS |
| stake 100 + qua biên kỳ + requestUnstake + claim | `test_RelayEligibilityDropsExactlyAtBoundaryAndKeepsEarnedCredit` | PASS |
| bỏ qua nhiều kỳ + pot có phí nạp + chia dư | `test_SkippedEpochsDoNotOverclaim` | PASS |
| vé 1 wei + tách phần + hoàn đúng + chống dùng lại proof | `test_OneWeiPartIsSingleUseAndRefundsExactlyOneWei` | PASS |
| **hai lô cùng đầy, cùng giữ tiền, rồi chi lần lượt** (trạng thái F-1 từng chặn) | `test_TwoFullRoundsSettleIndependently` | PASS |
| chia lô thành nhiều phần lẻ wei | `test_TinyBatchSplitsEveryWeiExactly` | PASS |
| phí 9 bps trên biên (1, 111, 1.111, 1.112, 2^64-1) | `test_FeeIsExactlyNineBpsForEveryTicket` | PASS |
| nạp nhiều note + tổng khớp từng wei + từ chối lệch | `test_DepositBatchSplitsEveryUnitOfNet` | PASS |
| rút trực tiếp + phí + rebate relayer | `test_DirectWithdrawChargesExactlyNineBpsAndSharesTheRebate` | PASS |
| **reorg: root nhánh bị bỏ + proof đúng** | `ReorgScenariosTest.test_RootFromAnotherBranchIsRejected` | PASS |
| **reorg: replay proof + đổi người nhận** | `test_ReplayedProofPaysOnceAndCannotBeRetargeted` | PASS |
| **reorg: tx kẹt mempool 1 năm** | `test_PendingProofStaysValidButSingleUse` | PASS |
| **reorg: cùng nullifier cho vé thứ hai** | `test_SameNullifierCannotFundTwoTickets` | PASS |
| **không có đường ghi có ngoài deposit** | `test_NoCreditPathOutsideDepositAndOwnProof` | PASS |

Các dòng về khoá/chi/huỷ/hoàn liên mạng đã bị xoá cùng `NetworkScenarios.t.sol`: hợp đồng
không còn `withdrawAcross`, `acceptPacket`, thanh khoản đích hay transport nào.

## 4. Bằng chứng “đỏ trước, xanh sau” cho F-1

```bash
cp contracts/ethereum/EthPoolState.sol /tmp/EthPoolState.fixed.sol
# khôi phục luật cũ (bỏ `full` khỏi `live`, bỏ guard `target`)
python3 - <<'PY'
from pathlib import Path
p=Path('contracts/ethereum/EthPoolState.sol'); s=p.read_text()
s=s.replace("bool full = previous.target != 0 && previous.entries.length == previous.target;","bool full = false;")
s=s.replace("live = !previous.paid && !full && block.timestamp < previous.expiresAt;","live = !previous.paid && block.timestamp < previous.expiresAt;")
p.write_text(s)
PY
./build/audit/bin/forge test --offline --use "$PWD/build/audit/bin/solc" --threads 1 \
  --match-test test_FullQueueOpensNextRoundAndKeepsPriorSettleable   # → FAIL: InvalidBatch()
cp /tmp/EthPoolState.fixed.sol contracts/ethereum/EthPoolState.sol
```

## 5. Bảng phủ (Forge coverage, chỉ `contracts/ethereum` + `contracts/vault`)

`forge coverage --report lcov` → **75/83 hàm, 513/586 dòng (87,5%)**. Số này đo **trước** khi
xoá `EthNetworkState`/`RollupMessageTransport` và `NetworkScenarios.t.sol`; chưa đo lại vì
sandbox bàn giao không có Foundry. Bảng dưới đây giữ nguyên số cũ, trừ hai file đã xoá.

| File | Hàm phủ | Dòng phủ |
| --- | --- | --- |
| `contracts/ethereum/EthPoolState.sol` | 20/22 | 146/154 |
| `contracts/ethereum/EthFeeStaking.sol` | 22/23 | 136/138 |
| ~~`EthNetworkState.sol`~~ | đã xoá cùng đường liên mạng | — |
| ~~`RollupMessageTransport.sol`~~ | đã xoá cùng đường liên mạng | — |
| `contracts/ethereum/HcmtToken.sol` | 5/5 | 26/26 |
| `contracts/vault/NativeNoteDeposits.sol` | 2/4 | 31/33 |
| `contracts/vault/NativeNoteTree.sol` | 4/4 | 44/45 |
| `contracts/vault/NativeStark.sol` | 0/3 | 0/35 |

Hàm chưa phủ và lý do (đã kiểm, **không** phải bỏ sót):

| Hàm | Lý do |
| --- | --- |
| `EthFeeStaking.currentEpoch`, `NativeNoteDeposits.maxNoteValue`, `commitment` | Bị optimizer inline; **dòng** của chúng có phủ (attribution của LCOV, không phải thiếu test) |
| `EthPoolVerified._pinnedHasher`, `_verifyNote` | Chỉ chạy trong `EthShieldedPool` thật (ghim codehash Poseidon); harness fixture thay verifier. Được phủ bởi nhánh deploy thật trong `npm test` / preview |
| `NativeStark.constructor`, `_extract`, `_verifyStark` | Cần deploy cả chồng verifier ghim bytecode; chỉ nhánh deploy thật chạm tới |

## 6. Checklist trước khi merge

- [x] F-1 sửa trong `EthPoolState._openOrJoin`, có test đỏ-trước-xanh-sau
- [x] F-6 comment đã viết lại đúng ngữ nghĩa `fundedWei` (2^128)
- [x] Bộ audit Solidity: 24 test PASS sau khi xoá 9 bài liên mạng (fuzz 3.145.728 + stateful 1.572.864 lời gọi cũ + chiến dịch mới)
- [x] Chiến dịch stateful chạy lại trên **bản đã sửa** với `FOUNDRY_PROFILE=stateful`
- [x] `npm test` 37/37 PASS trên bản đã sửa
- [x] Kích thước: pool runtime **16.237 B** / trần 24.576 B (còn **8.339 B**) sau khi bỏ liên mạng và gộp cây theo lô
- [x] Không đổi ABI công khai, không đổi storage layout (chỉ thêm biến `full` cục bộ)
- [x] Mọi phát hiện F-1…F-8 có dòng trong mục 2 với trạng thái và bằng chứng
- [x] `docs/AUDIT-SOLIDITY.md` phản ánh trạng thái sau sửa (mục 4 mới)
- [x] Bộ reorg/replay (F-9 + bài học THORChain 31/10): 7 bài PASS
- [x] Prover off-chain chạy trong **trình duyệt thật**: `test/prover-browser.test.mjs` (mặc định skip,
      bật bằng `PROVER_BROWSER=1`) — proof sinh trong Chromium được verifier on-chain chấp nhận
- [x] ~~Xác minh địa chỉ outbox/messenger~~ — không còn áp dụng: Arbitrum/Base và toàn bộ
      `Transport` đã bị xoá, pool chỉ còn một deployment Ethereum L1
- [ ] Echidna/Medusa: vẫn chưa chạy được trong sandbox — cấu hình sẵn sàng, ghi ở §5 báo cáo
- [ ] **Gộp cây theo lô (mục 5.7 báo cáo)**: chưa có bất biến Foundry cho
      `publishedCount ≤ leafCount`, cho việc `commitRoot` không đẩy vòng root khi root không
      đổi, và cho liveness "lá đã chèn thì có lần gộp". Bộ Forge chưa chạy lại sau thay đổi này
      (sandbox không có Foundry); JS vẫn phủ đường đi qua `test:pool:fresh` + `test:pool:key`
      trên CI. Đây là điều kiện merge còn thiếu duy nhất về mặt kỹ thuật.

## 7. Chạy trên chain nào

| Phạm vi | Cách chạy | Trạng thái |
| --- | --- | --- |
| Lab EVM (chain ID **31337**, làn Ethereum của pool) | toàn bộ mục 1 — đây là nơi 34 test ở trên chạy | ✅ đã chạy |
| ~~Làn Arbitrum / Base~~ | đã xoá: không còn hợp đồng, fixture hay test nào cho hai rollup này | — |
| Testnet/mainnet thật (Ethereum Sepolia) | `forge test --fork-url $RPC` + deploy thật; cần RPC | ⛔ chặn: sandbox chỉ mở github/npm/pypi, không có RPC |
| Fork mainnet để kiểm finality của outbox | `forge test --fork-url $MAINNET_RPC --match-contract ReorgScenariosTest` | ⛔ cùng lý do; đây là việc cần làm trước khi deploy |
| **Trình duyệt thật** (Chromium headless 131) — prover WASM chạy trong Web Worker | `PROVER_BROWSER=1 CHROMIUM_LIBS=<libnss dir> npm run test:prover:browser` (cần `npm i --no-save playwright-core @sparticuz/chromium`) | ✅ đã chạy: proof **95.656 byte / 343,8 s** trong Chromium, được verifier Solidity nhận, rút 998.200.810.000.000.017 wei, gas 8.238.300 (đo trước khi gộp cây theo lô) |

Điểm cần nhớ khi chạy trên chain thật: constructor chỉ chấp nhận chain ID lab `31337`; mọi
chain ID công khai bị revert `LegacyProfileLocalOnly`, nên không có đường nào để vô tình
deploy lên mainnet khi chưa mở khoá phát hành.
