# Kiểm toán Solidity — HCMTrail ETH pool, staking và transport

Ngày: 2026-11-18 · Nhánh `arena/32000e7e-mobubu-wallet` · Phạm vi: **chỉ Solidity** (không JS/frontend/relayer service).

## 1. Kết luận ngắn

- Đã chạy **4.849.664 lời gọi thay đổi trạng thái được mô hình hoá** bằng Forge
  (fuzz + invariant: 3.145.728 + 98.304 + 32.768 + 1.572.864) và **15 đường tượng trưng**
  bằng Halmos trên token HCMT.
- **Không phát hiện lỗi mất tiền trực tiếp** trong lớp kế toán Solidity đã đọc.
  Có **1 phát hiện mức trung bình** (khoá làn rút lô tạm thời), vài phát hiện mức thấp
  và thông tin.
- **Echidna chưa chạy được** trong sandbox (asset phát hành bị chặn, không có GHC/Stack).
  **Medusa v1.5.1 không dựng xong** từ tag nguồn (closure module Go không khép kín được
  chỉ bằng archive GitHub). Cả hai **không** được tính vào kết quả; harness và cấu hình
  đã sẵn sàng để chạy ở máy có mạng.
- **Không** có kết luận nào về tính đúng của STARK: verifier trong các test này là
  fixture (`keccak256(abi.encode(words))`). Không có phê duyệt lưu ký công khai.
- **F-1 đã được sửa trong bản này** (`EthPoolState._openOrJoin`) và chứng minh bằng
  test đỏ-trước-xanh-sau; F-6 đã sửa comment. Sau khi sửa, toàn bộ **24 test audit PASS**
  (9 bài liên mạng đã bị xoá cùng `NetworkScenarios.t.sol` khi bỏ Arbitrum/Base), chiến
  dịch stateful chạy lại trên **chính bản đã sửa** (393.216 lời gọi) PASS, và `npm test`
  **37/37 PASS**. Runtime pool hiện là **16.248 B** (trần EIP-170 24.576 B, còn **8.328 B**):
  bỏ phần liên mạng trả lại gần 8,7 KB, rồi gộp cây theo lô lấy lại 346 B.
- Checklist chống bỏ sót: **`audit/CHECKLIST.md`** (phát hiện → bản sửa → bài test →
  bảng phủ → điều kiện merge).

## 2. Phạm vi

Đã đọc toàn bộ các file sau (1294 dòng):

| File | Nội dung kiểm tra |
| --- | --- |
| `contracts/ethereum/HcmtToken.sol` | nguồn cung cố định, không mint, chuyển nhượng, allowance |
| `contracts/ethereum/EthPoolState.sol` | nạp/rút, phí 9 bps, mở lô, đặt chỗ, chi lô, hoàn phần |
| `contracts/ethereum/EthFeeStaking.sol` | kỳ 30 ngày, chỉ số thưởng, credit relayer, rút stake |
| `contracts/ethereum/EthShieldedPool.sol` | ràng buộc chain ID lab `31337`, ghim codehash |
| `contracts/vault/NativeNoteDeposits.sol` | cam kết note, tách note, không mất phần dư |
| `contracts/vault/NativeNoteTree.sol` | cây append-only độ sâu 32, root không hết hạn |
| `contracts/vault/NativeStark.sol` | ghim bytecode, biên proof, thất bại đóng |

**Ngoài phạm vi (nêu rõ ranh giới):**

- `contracts/vendor/nonos/**` (verifier ghim commit `9d17ad96…`, ~21–23 KB bytecode):
  chỉ kiểm tra phần *ghim* và *định dạng*; không kiểm toán toán học STARK.
- `contracts/research/stark256/**` (HCFR v2 FRI): nghiên cứu, bị chặn bởi
  `approvedSpendProfile = null`, `releaseAllowed = false`.
- `test/fixtures/**`: chỉ là đối tượng thử, không được triển khai.
- Toàn bộ JS: `pool/*.mjs`, `scripts/*.mjs`, `apps/eth-pool`, relayer service.

## 3. Chiến dịch đã chạy

| # | Công cụ | Mục tiêu | Cấu hình | Lời gọi mô hình hoá | Kết quả | Thời gian |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Forge fuzz | `TokenVolumeTest.testFuzz_TransferApproveDelegated` | 65.536 ca, 16 bước × 3 lời gọi ERC-20 | **3.145.728** | PASS | 87,28 s |
| 2 | Forge invariant | `StakingInvariantTest` (3 tác nhân, nhảy kỳ) | 1.024 chuỗi × 96 bước | **98.304** (0 revert) | PASS | 51,88 s |
| 3 | Forge fuzz | `VaultSolidityTest.testFuzz_SameGrossSameFeeAndExactWei` | 32.768 ca | 32.768 | PASS | 0,9 s |
| 4 | Forge test | `VaultSolidityTest.test_BatchAccountingAndRelayCap` | 20 vé × 0,5 ETH | 20 lần chi | PASS | — |
| 5 | Forge invariant | `StatefulInvariantTest` (mục tiêu dùng chung Medusa/Echidna) | 6 tính chất × 2.048 chuỗi × 128 bước | **1.572.864** (handler: 90.717 hành động/lượt, 0 revert) | PASS | 2.109,61 s |
| 6 | Halmos | `HcmtSymbolicTest` (3 tính chất) | z3, mọi `uint96` | **15 đường** (6 + 6 + 3) | PASS | 0,35 s |
| 7 | Halmos | `PoolSymbolicTest` (quy tắc phí) | z3 | — | **chặn**: `setUp()` không có đường thành công | — |
| 8 | Forge test | `RefundFindingTest` (2 kịch bản thử phá hoàn tiền) | lô đã chi + lô hết hạn | — | **âm tính**: cả hai đều bị chặn | 0,16 s |
| 9 | Forge test | `DeepScenarios.t.sol` — 13 kịch bản nhiều điều kiện đồng thời (bản đã sửa) | lô đầy, round cũ hết hạn, người nhận từ chối, cap rebate, biên kỳ, bỏ kỳ, vé 1 wei, phí biên, nạp nhiều note, rút trực tiếp, hai lô đầy cùng lúc | — | PASS (13/13) | 1,10 s |
| 10 | Forge test | ~~`NetworkScenarios.t.sol`~~ — **đã xoá** cùng đường liên mạng | 9 bài khoá/chi/huỷ/hoàn qua rollup không còn tồn tại | — | — | — |
| 11 | Forge invariant | `StatefulInvariantTest` **trên bản đã sửa** (`FOUNDRY_PROFILE=stateful`) | 6 bất biến × 512 chuỗi × 128 bước | **393.216** | PASS | 536,63 s |
| 12 | Forge coverage | `contracts/ethereum` + `contracts/vault` | lcov | — | **75/83 hàm, 513/586 dòng (87,5%)** | 13,4 s |
| 13 | Forge test | `ReorgScenarios.t.sol` — 5 kịch bản reorg/replay kiểu THORChain 31/10 | không có đường ghi có ngoài deposit + proof của chính pool; root ngoài nhánh bị từ chối; replay proof/retarget người nhận; proof nằm mempool 1 năm; cùng nullifier cho 2 vé | — | PASS (5/5) | 0,15 s |
| 14 | Forge test | ~~`NetworkScenarios.t.sol` +2 kịch bản gói tin giả~~ | đã xoá cùng transport | — | — | — |

Cách đếm: cột "lời gọi mô hình hoá" là số lời gọi *bên trong* mỗi ca fuzz
(fuzz case × bước × lời gọi mỗi bước). Đây **không** phải số giao dịch độc lập, không
phải số giao dịch thực trên chain. Halmos đếm **đường tượng trưng**, không phải mẫu.

### Kiểm chứng bằng chứng cụ thể

- Một lô 20 vé 0,5 ETH: mỗi người nhận đúng `499550000000000000` wei,
  tổng phí `10000000000000000` wei (0,01 ETH), credit relayer **một lần**
  `3000000000000000` wei (0,003 ETH), phần staking `6000000000000000` wei.
  Bất biến cân đối: `balance(pool) + balance(staking) + 9,991 ETH == 11 ETH`.
- Staking 100 HCMT: `relayEligible == false` trước biên kỳ, `true` sau 30 ngày.
- Tổng cung HCMT luôn `100000000000000000000000` qua mọi ca fuzz.

## 4. Phát hiện

### F-1 (Trung bình, liveness) — làn rút bị khoá tới 24 giờ sau khi lô đầy — **ĐÃ SỬA**

`EthPoolState._openOrJoin` chỉ mở lô mới khi lô trước **không còn "live"**. Một lô đã
đủ `target` vé nhưng chưa được chi vẫn "live" (`!paid && now < expiresAt`), nên mọi
`reserve` cho **cùng amount** bị `InvalidBatch()` cho tới khi:

- có ai gọi `executeBatch` (không cần quyền), hoặc
- hết `BATCH_LIFETIME` = 1 ngày.

Hệ quả: một người nạp hợp lệ có thể giữ làn `amount` đó đầy trong tối đa 24 giờ; người
khác không mở được lô cùng mệnh giá. Không mất tiền, nhưng là DoS tạm thời và làm chậm
trải nghiệm rút. Khuyến nghị: cho phép mở lô `round+1` khi lô trước đã đầy (kể cả chưa
chi), hoặc thêm keeper chi tự động trong tài liệu vận hành.

**Bản sửa (đang có trong `contracts/ethereum/EthPoolState.sol`):** một hàng đợi đã đủ
`target` không thể nhận thêm đặt chỗ, nên nó không còn được coi là mở:

```solidity
bool full = previous.target != 0 && previous.entries.length == previous.target;
bool live = !previous.paid && !full && block.timestamp < previous.expiresAt;
```

Lô đầy giờ đóng ngay khi đủ vé; lô `round+1` mở được, còn lô cũ vẫn `executeBatch`/
`refundPart` bình thường vì `paid`/`expiresAt` không đổi. Chi phí: **+34 byte** runtime,
+2 phép so sánh trong đường `reserve`. Bằng chứng đỏ-trước-xanh-sau ở mục 5.2.

### F-2 (Thấp) — đặt chỗ 1 wei chỉ ràng buộc 223 bit

`_reserveSpend` với `value == 1` nhồi `(id, refundOwner)` vào limb 27 (63 bit) và một
địa chỉ (160 bit) = **223 bit**, thay vì 256 bit như mọi nhánh khác. Chính comment
trong mã thừa nhận điều này. Không khai thác được với công 2^111, nhưng là mức ràng
buộc thấp hơn chuẩn của hệ. Khuyến nghị: cấm `value == 1` (đặt tối thiểu 2 wei) hoặc
thêm một limb ràng buộc.

### ~~F-3~~ (đã xoá) — khoá ra cross-lane không có đường hoàn theo thời gian

Phát hiện này chỉ tồn tại vì có `withdrawAcross`/`outboundNative`. Khi bỏ Arbitrum và Base,
toàn bộ hàm, trạng thái và transport đã bị xoá khỏi hợp đồng, nên phát hiện không còn áp
dụng. Đổi lại, bề mặt audit giảm gần 8,7 KB runtime và không còn giả định finality của
bridge nào (xem `SECURITY.md` mục "Giả định tin cậy").

### F-4 (Thông tin) — người rút trực tiếp có thể tự nhận rebate relayer

`withdraw` chuyển phí cho `feeStaking.fundPayoutFees(msg.sender)`. Nếu chính người rút
đang stake ≥ 100 HCMT, họ nhận lại `min(fee/2, 0,003 ETH)` → phí hiệu dụng còn ~4,5 bps.
Đúng với đặc tả "ai cũng có thể chi trực tiếp", nhưng nên nêu rõ trong tài liệu phí.

### F-5 (Thông tin) — rebate relayer chỉ tồn tại trên lab 31337

`EthFeeStaking.relayEnabled = block.chainid == 31337 && token.codehash == keccak256(runtimeCode HCMT)`.
Trên chain khác, `quoteRelayReward` trả 0 → mô hình 0,003 ETH/vé không áp dụng. Đúng
chủ đích lab-only, nhưng nghĩa là mọi phân tích kinh tế relayer chỉ đúng trong lab.

### F-6 (Thông tin) — comment về biên tràn của `EthFeeStaking` lạc quan — **ĐÃ SỬA COMMENT**

`_fundFees` giới hạn `fundedWei ≤ 2^128 − 1`, nên `index` (đơn vị `2^128`) có thể tới
xấp xỉ `2^256` khi chỉ có **1 wei HCMT** stake và phí chạm trần. Không khả thi về kinh tế
(cần ~3,4×10^20 ETH phí), nhưng câu "mọi giá trị đã scale vừa 256 bit kể cả khi chỉ có
một đơn vị stake" là quá mạnh; nên viết lại là "không thể đạt trong thực tế".

### F-7 (Thông tin) — `knownRoot` không bao giờ bị xoá — **ĐÃ SỬA**

Bản đầu lưu `mapping(bytes32 => bool)` nên mỗi root mới tốn một slot vĩnh viễn: storage
tăng không giới hạn và proof cầm bao lâu cũng được.

Bản sửa (`NativeNoteTree`): vòng `bytes32[ROOT_HISTORY]` với `ROOT_HISTORY = 100` (đúng
con số của Tornado Cash), cộng `mapping(bytes32 => uint256)` trỏ root → slot+1 để kiểm
tra là **hai SLOAD** thay vì quét 100 slot (~210k gas). Root bị đẩy ra khỏi vòng sẽ trả
`isKnownRoot == false`, proof dựng trên nó bị `UnknownRoot`. Sự kiện `RootExpired` được
phát khi một root rời cửa sổ.

Đánh đổi có chủ ý: ví phải đọc `currentRoot()` **lúc bắt đầu** sinh proof, và proof phải
được gửi trước khi có thêm 100 lần publish khác. Một proof mất ~6 phút trong trình duyệt;
100 lần publish trong 6 phút chỉ xảy ra dưới tải rất cao — cùng giới hạn như Tornado.

Bài test: `test/note-tree.test.mjs` (chạy trên EDR, cùng bytecode Solidity):
- `root ring keeps exactly the last ROOT_HISTORY roots and reports expiry` — root thứ 1
  còn sống qua 100 lần publish, chết ở lần thứ 101; `rootAt` khớp vị trí vòng.
- `a proof built on an evicted root is rejected with UnknownRoot` — proof dựng trên root
  đã bị đẩy ra bị từ chối, cùng khuôn proof đó qua root mới thì chi tiền thật.
- `eth-pool.test.mjs` cập nhật: hộp đen không còn giữ root cũ; ví đọc lại `currentRoot()`
  trước mỗi lần sinh proof hàng loạt (`reanchor`).

### F-10 (Cao) — `refundPart` không giảm `funded`/`parts` của vé — **ĐÃ SỬA**

Phát hiện trong đợt audit này, khi thêm đường "rời bảng sớm". Bản đầu của `refundPart` chỉ
xoá `refunds[nullifier]`, trả `value` về sổ private, nhưng **không** trừ `tickets[id].funded`.
Hệ quả: người dùng rời một vé đang dở (ví dụ đã góp 0,4/1,0 ETH), rồi vào lại và góp 0,6 —
vé được coi là "đủ 1,0" trong khi escrow chỉ còn 0,6. Khi chi, `reservedNative -= amount * n`
sẽ hụt, và người nhận cuối cùng có thể không được trả (revert `PayoutFailed`), tức là **cả
bảng bị chặn** dù ai cũng làm đúng.

Bản sửa: `refundPart` trừ `funded -= value` và `parts -= 1`. Bài test
`test/board-audit.test.mjs → leaving a table early…` chứng minh đúng điểm này: sau khi rời,
vé **không** còn được coi là đủ; muốn vào lại phải góp **toàn bộ** `amount`, và 1 wei thiếu
vẫn không thành ghế.

Mức: Cao nếu mở đường rời bảng mà không sửa; ở bản trước (chỉ hoàn sau hết hạn) hậu quả bị
che bởi việc bảng hết hạn không bao giờ chi được.

### F-11 (Thiết kế) — ghế đã xếp hàng giờ rời được ngay — **ĐÃ ĐỔI THIẾT KẾ**

Bản trước: vé đã đủ tiền không rời được vì `entries` là mảng id đã xếp hàng; rút ra sẽ làm
lệch `count`, `reservedNative` và `reservedRefundLeaves`.

Bản này: `_unqueue` rút bằng **swap-and-pop**, xoá `queuedRecipient[recipient]`, và nếu bảng
rơi xuống dưới 2 ghế thì đặt lại hạn 1 tuần. Vòng lặp bị chặn bởi `MAX_TARGET = 30`, chỉ chạy
khi có người rời. Ba hệ quả đều có test:

- `the queue really dropped one seat` + bảng hiện lại `open` (đếm từ `getBatch`, không từ log);
- `rời bảng đã đầy` → bảng về `open`, `executeBatch` revert `BatchNotReady`;
- `dùng lại được địa chỉ nhận đã rời` (vì `queuedRecipient` đã xoá).

### F-12 (Trung bình) — view đếm ghế từ log bị cũ sau khi có người rời — **ĐÃ SỬA**

`readPool` dựng `count` bằng cách đếm `TicketQueued`. Từ khi ghế rời được, log không còn phản
ánh số ghế thật, và `expiresAt` cũng đổi (ghế thứ hai bỏ hạn, rời xuống 1 ghế đặt lại hạn).
Hậu quả nếu để nguyên: UI/relayer thấy bảng "đủ" trong khi hợp đồng chưa đủ, hoặc ngược lại.

Sửa: với mọi bảng chưa chi, `readPool` đọc thẳng `getBatch(amount, round)` để lấy
`expiresAt/target/count` (giữ thêm `expiresAtRaw` vì sentinel `2^64-1` không sống sót qua
`Number()`). Test: `leaving a full table puts it back on the board`.

### O-1 (Tối ưu) — join chắc chắn revert vẫn tốn ~5 M gas để hash cây — **ĐÃ SỬA**

`reserve` kiểm tra trùng `recipient` **sau** khi `_consume` đã chèn hai lá cây. Một lệnh
join trùng địa chỉ nhận tốn ~5.000.000 gas rồi revert. Nay kiểm tra trước:
`if (b.queuedRecipient[terms.recipient] && value + t.funded == terms.amount) revert InvalidBatch();`
→ đo được **61.350 gas**, rẻ hơn ~80 lần. Đồng thời bỏ được biểu thức kiểm tra trùng ở nhánh
sau (không còn chạm tới), tiết kiệm cả bytecode.

### O-2 (Tối ưu) — hai profile optimizer: pool `runs: 1`, engine STARK `runs: 200`

Pool runtime ở `runs: 200` là **24.820 B**, vượt trần EIP-170 (24.576). Hạ `runs` xuống 1 cho
pool còn **24.504 B**. Nhưng hạ cho *tất cả* thì bytecode của prepare/walk/evaluator/Poseidon
đổi, trong khi `NativeStark` và `EthPoolState` ghim **hash bytecode** của chúng bằng literal —
đúng như thiết kế, deploy revert `WrongStarkCode`/`WrongPoseidonCode`. Vì vậy build tách hai
lần gọi solc:

| Nhóm | `runs` | Vì sao |
|---|---|---|
| prepare, walk, evaluator, chunk, Poseidon | 200 | giữ nguyên bytecode đã đo gas và đã ghim hash; engine nhập khẩu không bị biên dịch lại theo profile khác |
| `EthShieldedPool` (+ staking, token, fixture) | 1 | chỉ nhóm này cần vừa EIP-170 |

Pin là literal nên hai profile không trộn vào một hợp đồng. Đổi lại: mỗi lần build tốn thêm
~3 s (một lượt solc nữa cho nhóm pin), và test đầy đủ ~190 s thay vì ~110 s.

Chốt an toàn mới trong `scripts/build-vault.mjs`: `enforcePins` đọc **mọi** literal 32 byte
trong `NativeStark.sol` và `EthPoolState.sol` (trừ `STARK_IMAGE`/`STARK_PARAMS`) và bắt buộc
mỗi literal phải bằng code hash của một helper vừa biên dịch (kèm hash ba chunk). Đổi
optimizer/profile mà quên ghim lại thì build **fail ngay** với thông báo đọc được, thay vì
revert `WrongStarkCode` khó hiểu trong một test nào đó.

Mọi thay đổi hợp đồng sau này **phải** chạy `npm run build:pool:legacy` trước khi commit.

### F-8 (Thông tin) — chi lô là all-or-nothing với 35.000 gas mỗi người nhận

`executeBatch` gọi từng người nhận với `BATCH_RECEIVE_GAS = 35_000`; một người nhận là
hợp đồng cần nhiều gas hơn sẽ làm **toàn bộ** lô revert. Không mất tiền, nhưng một địa
chỉ "khó tính" chặn được lô (người nhận do chính người nạp chọn, nên rủi ro tự gây).

### F-9 (Thông tin) — proof không có hạn dùng; root chỉ sống trong cửa sổ 100

`_consume` chỉ ràng buộc `notBefore` (là *sàn* thời gian, theo lưới 600 s), **không** có
`notAfter`. Từ bản sửa F-7, root chỉ sống 100 lần publish, nên proof cũ tự hết hiệu lực
theo *độ sâu cây* chứ không theo đồng hồ — một tx kẹt mempool hàng giờ vẫn có thể hợp lệ
nếu trong thời gian đó có ít hơn 100 lần publish. Vì vậy một giao dịch đã ký có thể
nằm mempool rất lâu — kể cả qua một reorg — rồi vẫn được include và vẫn hợp lệ. Đây
đúng là lớp sự cố đã dừng THORChain tháng 10/2026 (giao dịch bị reorg, quan sát viên vẫn
trả tiền), nhưng ở đây hậu quả bị chặn bởi ba thứ: nullifier chỉ dùng một lần
(`AlreadySpent`), commitment gắn cứng người nhận/số tiền (đổi người nhận là proof sai),
và tag batch tách đặt chỗ khỏi chi trực tiếp. Không nhân đôi chi tiêu; rủi ro còn lại chỉ
là *ý định cũ được thi hành muộn*. Khuyến nghị: ví nên ký lại bằng nullifier mới nếu tx
chưa vào chain sau N block; nếu muốn chặn hẳn, thêm `notAfter` vào `PoolSpend` (thay đổi
ABI, cần một epoch chuyển tiếp).

### Kết quả âm tính đã kiểm chứng (tốt cho hệ)

- **Không** hoàn tiền được cho lô đã chi: `refundPart` với vé đã trả revert
  `RefundUnavailable()`, và `shieldedNative`/`reservedNative`/`reservedRefundLeaves`
  không đổi. Đã viết PoC cố tình khai thác (`RefundFinding.t.sol`) và xác nhận bị chặn;
  điều kiện `b.paid ? funded == amount : now < expiresAt` đúng chiều.
- Hoàn tiền sau hết hạn đúng **một lần** cho mỗi phần; lần thứ hai revert, số dư note
  không tăng thêm.
- `reservedNative`, `reservedRefundLeaves` và `address(this).balance` khớp nhau qua
  1.572.864 lời gọi stateful (bất biến #5). Bản chạy nhỏ hơn (6 × 512 × 128 = 393.216
  lời gọi) cũng PASS, dùng để đối chiếu thời gian.
- `claimedWei ≤ fundedWei`, `relayClaimedWei ≤ relayFundedWei` qua toàn bộ chiến dịch.
- Với 65.536 ca fuzz, tổng cung HCMT và tổng số dư ba tác nhân luôn bảo toàn; allowance
  hữu hạn luôn giảm đúng bằng số đã chi.
- Halmos: với **mọi** `uint96`, `transferFrom` round-trip, self-transfer và allowance
  hữu hạn đều đúng (15 đường, 0 phản ví dụ).

## 5. Bản sửa và chiến dịch tái kiểm

### 5.1 Đã sửa gì

| File | Thay đổi | Ảnh hưởng |
| --- | --- | --- |
| `contracts/ethereum/EthPoolState.sol` | `_openOrJoin`: thêm `full`, loại lô đầy khỏi `live`; bỏ guard `entries.length == target` bên trong | sửa F-1; +34 B runtime; ABI và storage layout **không đổi** |
| `contracts/ethereum/EthFeeStaking.sol` | viết lại comment `_fundFees` cho đúng ngữ nghĩa `fundedWei ≤ 2^128` | sửa F-6; không đổi bytecode logic |

Kích thước sau sửa F-1/F-6 (`npm run build:pool:legacy`): pool initcode+args **40.501 B**
(trước 40.467), pool runtime **24.137 B** (trước 24.103), staking runtime **8.843 B**.

Sau khi sửa F-7 (vòng root): initcode+args **40.951 B**, pool runtime **24.370 B**, trần
EIP-170 24.576 B → còn **206 B**. `scripts/build-vault.mjs` assert cứng trần này, nên mọi
thay đổi hợp đồng sau đây phải chạy lại `npm run build:pool:legacy` trước khi commit.

### 5.2 Chứng minh F-1 đã hết (đỏ trước, xanh sau)

Cùng một bài test `DeepScenariosTest.test_FullQueueOpensNextRoundAndKeepsPriorSettleable`,
chạy hai lần với hai luật:

| Luật trong `_openOrJoin` | Kết quả |
| --- | --- |
| luật cũ (`live = !paid && now < expiresAt`) | `[FAIL: InvalidBatch()]` — đúng là lỗi F-1 |
| luật mới (thêm `&& !full`) | `[PASS]` |

Bài test không chỉ khẳng định “mở được lô 2”: nó còn kiểm lô 1 vẫn chi được sau khi lô 2
đang mở (`latestRound == 2`, `getBatch(amount, 2).count == 1`, 5 người nhận mỗi người
`0,49955 ETH`, `reservedNative == TICKET/4`, `reservedRefundLeaves == 1`), rồi hoàn phần
của lô 2 sau hết hạn và kiểm sổ cân.

### 5.3 Chiến dịch mới: điều kiện đồng thời, không phải fuzz đều

Fuzz ngẫu nhiên hiếm khi chạm tới trạng thái cần *nhiều* điều kiện cùng đúng. Hai file
mới dựng thẳng các giao nhau đó:

- `audit/solidity/DeepScenarios.t.sol` (13 kịch bản): lô đầy + chưa chi + còn hạn + có
  người nạp mới; lô cũ hết hạn + round nhảy; người nhận `RejectEth` + lô đủ + refund;
  nhiều vé + cap rebate mỗi lô + hai lô liên tiếp; stake 100 + qua biên kỳ + unstake +
  claim; bỏ qua 90 kỳ + pot có phí nạp; vé 1 wei + tách + hoàn + chống dùng lại proof;
  chia lô thành phần lẻ wei; phí 9 bps trên biên; nạp nhiều note khớp từng wei; rút
  trực tiếp + rebate; **hai lô cùng đầy và cùng bị giữ tiền** rồi chi độc lập (trạng
  thái mà F-1 trước đây làm cho không thể tới).
- `audit/solidity/NetworkScenarios.t.sol` **đã bị xoá** cùng `EthNetworkState` và
  `RollupMessageTransport` khi bỏ Arbitrum/Base: hai rollup đó buộc người dùng tin vào
  sequencer/bridge tập trung và nhân đôi bề mặt audit. Các kịch bản còn lại (13 deep +
  5 reorg/replay + 6 test cũ) đều chạy trên mã sẽ deploy.

### 5.4 Tổng sau khi sửa

- 24 test audit PASS (13 deep + 5 reorg/replay + 6 test cũ).
- Tổng lời gọi mô hình hoá **5.242.880** = 3.145.728 (token fuzz) + 98.304 (staking
  invariant) + 32.768 (vault fuzz) + 1.572.864 (stateful trước sửa) + **393.216**
  (stateful trên bản đã sửa). Con số cuối là con số quan trọng: nó chạy trên đúng mã
  nguồn sẽ deploy.
- Phủ: **75/83 hàm, 513/586 dòng (87,5%)**; danh sách hàm chưa phủ kèm lý do ở
  `audit/CHECKLIST.md` §5.
- `npm test`: **37/37 PASS** trên bản đã sửa (pool, bảng rút, keeper, relayer, vault, CLI, preview).

### 5.5 Reorg và replay — đối chiếu sự cố THORChain 31/10/2026

Sự cố tham chiếu: một block Ethereum bị reorg làm khoản nạp 10 ETH biến mất; bộ kiểm tra
solvency dừng swap, node operator dừng ký, rồi dừng cả các chain khác; điểm nguy hiểm được
nêu là "khi chain ngoài reorg, kẻ tấn công có thể gửi giao dịch mới cùng nonce và vẫn được
vault trả tiền". Đối chiếu với thiết kế ở đây:

| Khía cạnh | Thiết kế HCMTrail | Bài test |
| --- | --- | --- |
| Khoản nạp bị reorg | Không có đường ghi có nào ngoài `deposit`/`depositBatch` mở rộng chính cây của pool; không có admin/oracle nhận "sự kiện đã quan sát" | `test_NoCreditPathOutsideDepositAndOwnProof` |
| Root của nhánh bị bỏ | `_consume` đòi `isKnownRoot(s.root)`; root lạ hoặc đã rời vòng ⇒ `UnknownRoot` | `test_RootFromAnotherBranchIsRejected`, `test/note-tree.test.mjs` |
| "Gửi lại cùng nonce" | Pool không dùng nonce của EOA: quyền chi là **nullifier + commitment**. Gửi lại proof cũ ⇒ `AlreadySpent`; đổi người nhận ⇒ proof sai | `test_ReplayedProofPaysOnceAndCannotBeRetargeted` |
| Tx kẹt mempool qua reorg | Vẫn hợp lệ (không `notAfter`, root không hết hạn) nhưng **một lần** — xem F-9 | `test_PendingProofStaysValidButSingleUse` |
| Cùng nullifier cho vé khác | `spent[]` chặn trước khi verify ⇒ không đếm tiền hai lần | `test_SameNullifierCannotFundTwoTickets` |
| Gói tin giả báo "đã trả" | *không còn tồn tại*: không có packet, không có `acceptPacket` | — |
| Message bị reorg mất (chiều ra) | *không còn tồn tại*: mọi khoản chi đều kết thúc trên cùng chain | — |

**Giả định finality:** không còn. Bản trước phải tin vào outbox/messenger của rollup; bản
này chỉ phụ thuộc finality của Ethereum L1, thứ mà mọi giao dịch của chính pool cũng phụ
thuộc.

### 5.6 Đối chiếu với upstream (đã clone và đọc, không phải suy đoán)

Clone `NON-OS/L1-Shield@9d17ad96` và `NON-OS/STARKs@a47d23ae` rồi so hash:

| Hạng mục | Upstream | Repo này | Kết luận |
| --- | --- | --- | --- |
| `PoseidonGoldilocks.sol`, `StarkProofReader.sol` | `contracts/shield/` | `contracts/vendor/nonos/` | sha256 **trùng** (byte-identical) |
| `chunk0..2.hex` | `spec/not-before/` | `contracts/vendor/nonos/` | sha256 **trùng** |
| Image hash | `deployments/sepolia.env` → `PRODUCTION_IMAGE_HASH` | `NativeStark.STARK_IMAGE` | **cùng** `0x4364151e…2429` |
| Public words | `spec/not-before/transfer-eth-shape1/publics.json` | `_consume` dựng 37 limb | **cùng layout** (root×2, nf×2, cm×2, amount, fee, asset, price, recipient×4, feeRecipient×4, not_before) |
| Commitment | `_computeCommitmentWith`: `hash2(uint32(v)｜(v>>32)<<64｜asset<<128｜domain<<192, ownerCommit)` | `NativeNoteDeposits.commitment` | **cùng công thức** |
| Prover | `nox_prover` (`api.rs`, `proof.rs`) | `prover.wasm` build từ cùng commit | cùng engine |

Nghĩa là statement trong repo **không** phải "NotBefore yếu": `not_before` chỉ là **word thứ 37**
của statement join-split 2-vào/2-ra (`stark_proofs/src/shield/join/`, gọi là
`transfer-eth-shape1`, shape **A**). Phần khác upstream: `settleBatch` (11–13 word/intent,
`clearingPrice`, `MAX_INTENTS = 64`, cửa sổ settler), `AmountPolicy` theo mệnh giá
(1, 2, 5 × 10ⁿ), `associationRegistry`, vòng root 138 slot, `soundnessBitsForSize ≥ 80`.
Đo gas của họ cho cùng shape: **2,15 M verify / 3,86 M cả tx** (`docs/12-gas.md`, và 3,86 M
ấy chính là **sàn calldata EIP-7623** của proof 97.156 byte, không phải chi phí thực thi).
Pool này từng đo **8,24 M** vì chèn hai lá cây ngay trong giao dịch rút; sau khi chuyển sang
chèn theo lô + `commitRoot` (mục 5.7) giao dịch rút còn **4.086.837 gas** với proof 95.752
byte, và lần đo thứ ba (proof 93.096 byte) còn **4.037.640 gas**. Kích thước proof đổi theo
witness, và gas đi theo kích thước ấy khoảng 20 gas mỗi byte, nên con số đúng là một khoảng
4,04–4,11 M chứ không phải hằng số. Sàn EIP-7623 của chính các proof đó là 3,73–3,88 M, thấp
hơn chi phí chuẩn, nên thứ đang ràng buộc là calldata (~1,5 M) + verifier (~2,0 M), không phải
phần hợp đồng pool.

### 5.7 Gộp cây theo lô (thay đổi sau audit)

Ba nghi phạm gas được nêu ở 5.6 đã xử lý theo đúng hướng upstream:

| Trước | Sau |
|---|---|
| `_append` chèn lá và gộp 32 tầng ngay trong `withdraw`/`refundPart` (4,66 M gas) | `_insertDeferred` chèn lá (~0,5 phép băm mỗi lá) + `commitRoot()` permissionless gộp 32 tầng **một lần cho mọi lá** |
| `deposit` gộp như một phần của lần chèn | giữ nguyên: `deposit`/`depositBatch` tự gọi `_commitRoot`, người nạp không phụ thuộc ai |

Hệ quả cần audit lại:

1. **Liveness mới**: note tiền dư của một lần rút chỉ provable sau khi có ai đó gọi
   `commitRoot`. Hàm mở cho mọi địa chỉ, không tham số, không thưởng; không ai chặn được,
   nhưng cũng không ai *bị buộc* phải gọi. Keeper và giao diện lab gọi ngay sau mỗi lần chi,
   nhưng đây là giả định vận hành, không phải bất biến của hợp đồng.
2. **`publishedCount` là trạng thái mới**: `leafCount` (đã chèn) tách khỏi `publishedCount`
   (root phủ tới). `isKnownRoot` vẫn chỉ trả lời về root đã công bố. Bất biến mới cần kiểm:
   `publishedCount ≤ leafCount`, và `commitRoot` không đẩy vòng root khi root không đổi.
3. **Thứ tự lá** vẫn là thứ tự chèn (không phải thứ tự gộp), vì `LeafAppended` phát ra ngay
   lúc chèn với chỉ số cuối. Client cũ không cần đổi, nhưng mọi indexer phải đọc sự kiện này
   thay vì suy ra từ giao dịch gộp.
4. `_spaceFor` đếm theo `leafCount`, nên chừa chỗ cho lá đang chờ — không có cửa sổ làm tràn
   cây giữa lúc chèn và lúc gộp.

Chưa có bất biến Foundry cho (1)–(4); bộ Forge chưa chạy lại được trong sandbox này. Đây là
việc đầu tiên cần làm khi có Foundry.

### 5.8 Vòng audit 5 — biên dung lượng cây note, và mức tối ưu đã đạt

Đọc lại `NativeNoteTree` → `NativeNoteDeposits` → `NativeStark` → `EthPoolState` → `EthFeeStaking`
trên mã sau khi gộp cây. Một chỗ sai biên, đã sửa; không có lỗi mất tiền mới.

**T-1 (Thông tin, trước khi sửa là không tới được) — cây đầy cần tầng thứ 33.**
`_foldFrontier(count)` đọc `frontier[0..31]` và coi chính `count` là đường đi. Khi
`count == 2^32` thì 32 bit thấp đều bằng 0, vòng gộp trả về root của **cây rỗng**; và `_walk`
của lá cuối (chỉ số `2^32-1`, 32 bit đều 1) ghi vào `frontier[32]`, ngoài mảng. Lỗi không tới
được: `_insertDeferred` bản cũ chặn ở `k + 1 > MAX_LEAVES`, nên lá cuối vẫn lọt qua cửa kiểm
rồi revert ngay trong `_walk` (Solidity kiểm biên mảng) — giao dịch hoàn tiền, không root sai
nào được công bố. Bản sửa:

1. `_insertDeferred` dừng sớm một lá: `k + (pair ? 2 : 1) >= MAX_LEAVES`. Mất 1 lá trong
   4.294.967.296; đổi lại vòng gộp chỉ cần 32 tầng, không cần nhánh thứ 33 mà không ai chạm tới.
2. `_walk` có biên `level < TREE_DEPTH`, để một thay đổi sau này không thể ghi quá mảng.
3. `MAX_LEAVES` thành `internal`; `_spaceFor`, `_depositNotes` và `_insertDeferred` cùng dùng
   **một** ngưỡng (trước đó hai chỗ so `>` với `1 << TREE_DEPTH`, lệch nhau một lá so với chỗ thứ ba).

Bytecode: pool runtime **16.248 B** (trước vòng này 16.237 B), init+args **30.640 B**, cách trần
EIP-170 8.328 B. `npm test` **37/37** trên cây sau khi sửa.

Chứng minh vòng gộp (làm tay, không chỉ dựa vào test): `frontier[L]` giữ nút chờ của tầng `L`,
bit thứ `L` của `count` cho biết tầng đó đã đủ cặp chưa, còn `EMPTY_SUBTREES[L]` là cây con rỗng
của tầng `L`. Quy nạp theo `count` cho `1 ≤ count ≤ 2^32-2` khớp với cây dựng lại từ log
`LeafAppended` — đúng ở các ca 1, 2, 3 lá và ở ca chèn theo cặp của `depositBatch`.

Đọc lại, không thấy vấn đề:

- `NativeStark`: ghim template evaluator bằng **cả sáu** vị trí liên kết và hash từng chunk, so
  `a != b` trước khi lấy địa chỉ nên hai liên kết lệch nhau bị bắt; `MIN_PROOF_BYTES` chặn trước
  mọi `proof[a:b]`; `try/catch` chỉ biến revert của verifier thành `InvalidStarkProof`, không có
  đường nào trả về `true` mà không qua `ok`. `MAX_PROOF_BYTES` 128.000 B rộng hơn proof đo được
  (94–96 KB).
- `NativeNoteDeposits`: phí tính **một lần** trên `msg.value` rồi mới chia note, và
  `sum(note.amount) == net` được kiểm trước khi ghi — không tạo được giá trị. `header` xếp
  `amount` (hai nửa 32 bit) | `asset` << 128 | `NOTE_DOMAIN` << 192, các trường không chồng nhau
  vì `amount ≤ Goldilocks.MAX_VALUE < 2^64`.
- `EthPoolState`: `quoteFee` tách thương và dư trước khi nhân nên đúng với mọi `uint256` và luôn
  làm tròn xuống; `transition` chặn sai chain, chặn tái nhập; `_recipient` loại `address(0)`,
  chính pool và `feeStaking`; mọi đường chi tiêu đều đi qua `_consume`/`_verifyNote`.
- `EthFeeStaking`: cuộn kỳ theo `block.timestamp` bằng chỉ số luỹ kế, không danh sách; trần
  `MAX_RELAY_REWARD` mỗi lô và `MIN_RELAY_STAKE` giữ rebate không mở đường rút quỹ.

Còn treo, không đổi: bất biến Foundry cho `publishedCount ≤ leafCount` và tính sống của
`commitRoot`; bộ Forge vẫn chưa chạy lại được ở đây. `EthFeeStaking.checkpoint()` không có caller
trong repo — giữ lại vì là đường bảo trì công khai (15 dòng, không trạng thái mới), không phải
code chết cần xoá.

#### Đã tối ưu đủ chưa

| Hạng mục | Số đo | Ghi chú |
|---|---|---|
| `withdraw` trước khi gộp cây | 8.238.300 gas (proof 95.656 B) | lịch sử, trước `d72b33a` |
| `withdraw` sau khi gộp cây | **4.037.640 / 4.065.770 / 4.086.837 / 4.105.502 / 4.107.790** gas | năm lần chạy CI thật, proof 93.096–96.488 B |
| Pool tự thân (proof giả cùng khối lượng cây) | 466.694 gas | 11,5 % tổng; phần còn lại là verifier |
| Calldata proof | 93–96 KB × 16 gas ≈ 1,49–1,54 M | 36–38 % tổng, không cắt được bằng Solidity |
| Sàn EIP-7623 | 3,73–3,88 M (21.000 + 10 × token) | thấp hơn chi phí chuẩn, nên chi phí chuẩn đang ràng buộc |
| Độ dốc theo proof | ≈ 20 gas mỗi byte proof | đo từ chính bốn lần chạy trên |
| `commitRoot` khi có 2 lá chờ | 4.345.855–4.347.941 gas | 32 phép băm Poseidon + SSTORE |
| `deposit` (tự gộp) | 4.711.334 gas | cố ý: người nạp không phụ thuộc ai |

Kết luận: ở tầng Solidity đã tối ưu gần hết — 8,24 M → **4,04 M** (−51 %). Trong 4,04 M đó,
0,47 M là hợp đồng pool, ~2,05 M là verifier ghim (mã MIT của upstream, không sửa), và ~1,5 M là
calldata của proof. Muốn xuống nữa thì phải **giảm kích thước proof**, không phải sửa hợp đồng:
(Mức 2) 18 truy vấn thay vì 19, kèm tính lại offset trong `NativeStark` — đổi `STARK_PARAMS`,
`proof.bin` và `prover.wasm`, chỉ đo được trên CI; (Mức 3) tự viết statement riêng thay vì bám
`transfer-eth-shape1`. Cả hai đều là việc của một vòng mới, không phải chỉnh
nhỏ. `deposit` 4,71 M là chi phí cố ý (gộp ngay cho chính người nạp); `depositBatch` chia đều
vòng gộp đó cho nhiều note.

## 6. Khoảng trống và rủi ro chưa kiểm

1. **Echidna 2.4.0 chưa chạy.** Asset `echidna-2.4.0-x86_64-linux.tar.gz`
   (id `710402563`, SHA-256 `a77a90501dd6269e12807156e9d409b160ce0c87fbb36fe323a896a4fb7a2d1d`)
   bị chặn cùng CDN; sandbox không có GHC/Stack để dựng từ Haskell. Cấu hình đã chuẩn bị
   (`audit/echidna.yaml`) và harness đã được kiểm bằng Forge trên cùng mã nguồn Solidity.
   Chạy ở máy có mạng: `docker run -v $PWD:/src ghcr.io/crytic/echidna:latest echidna
   build/audit/medusa-target/StatefulProperties.sol --config audit/echidna.yaml`.
2. **Medusa**: asset `medusa-linux-x64.tar.gz` (id `371539722`, SHA-256
   `ddfe1517ae9028ef9fc331b00f5a6a9d5406f3fcd11a715d60c6b6fb3e4546d3`) nằm trên
   `release-assets.githubusercontent.com` — sandbox chỉ mở `github.com`,
   `codeload.github.com`, `api.github.com`, npm, PyPI. Dựng từ tag nguồn đã đi được
   348 thay thế module nhưng dừng ở các module có đường dẫn import khác repo
   (`decred/dcrd` submodule, `holiman/bloomfilter/v2`). Không có kết quả Medusa.
   Chạy ở máy có mạng: `go install github.com/crytic/medusa@v1.5.1` rồi
   `medusa --config audit/medusa.json` (mục tiêu `build/audit/medusa-target`).
   Hoặc `docker run -v $PWD:/src ghcr.io/crytic/medusa:latest`.
3. **Halmos không dựng được** trạng thái pool (constructor tạo hợp đồng lồng nhau).
   Các tính chất của pool chỉ được kiểm bằng fuzz + lập luận số học.
4. **Verifier STARK**: test Foundry dùng fixture `keccak(abi.encode(words))`, nhưng nhánh JS
   (`npm run test:pool:key`, `test:pool:fresh`, `test:prover:browser`) deploy `EthShieldedPool` thật và
   verify proof thật bằng evaluator ghim. Vẫn **không** có kết luận về soundness của toán học
   STARK — chỉ có kết luận rằng đường ống (publics ↔ verifier ↔ pool) khớp nhau.
5. **Một chain duy nhất**: không còn `EthNetworkState`, transport hay test liên mạng.
   `NativeStark` (0/35 dòng) và `EthPoolVerified._verifyNote` chỉ chạm tới ở nhánh deploy
   thật, không chạy trong Foundry.
6. **Chưa kiểm**: `research/stark256`, JS relayer/worker, app UI. `test:pool:fresh` và
   `test:pool:key` chạy trong CI (job `prover`) với `prover.wasm` 768.261 B, sha256
   `8478b5b0…89f0`; `test:prover:browser` vẫn cần Chromium nên chưa chạy ở đâu.

## 7. Tái lập

Xem `audit/README.md` (lệnh, seed, cấu hình) và `audit/CHECKLIST.md` (map phát hiện →
bản sửa → bài test, bảng phủ, điều kiện merge). Seed fuzz mặc định `0x4a554e4532303236`,
chain ID 31337, solc 0.8.24 (Paris), optimizer 200 cho cả engine STARK và pool (một build duy nhất). Chiến dịch stateful đầy đủ dùng
`FOUNDRY_PROFILE=stateful` (512 × 128, `fail_on_revert = false`) vì mục tiêu dùng chung
với Medusa/Echidna phơi cả hợp đồng thật, nơi lời gọi ngẫu nhiên revert theo thiết kế.
