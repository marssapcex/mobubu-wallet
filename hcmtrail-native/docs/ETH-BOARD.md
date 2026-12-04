# Bảng rút công khai (withdrawal board)

Mỗi người chọn **một mệnh giá**, cùng vào một bảng, bảng đầy thì trả trong **một giao dịch**.
Số người mỗi bảng: **3–30**. Mọi ghế nhận **đúng cùng một số net**, và vòng chi trả dùng
**cùng một hạn gas 35.000** cho từng người nhận (`BATCH_RECEIVE_GAS`), nên không ai bị trả
chậm hay tốn hơn người khác.

## Luật của bảng

| Luật | Ở đâu |
| --- | --- |
| Ghế tối thiểu 3, tối đa 30 | `EthPoolState.MIN_TARGET` / `MAX_TARGET`, chặn trong `_openOrJoin` |
| Một bảng mở cho mỗi mệnh giá tại một thời điểm; `round` tăng dần | `latestRound[amount]` |
| Mỗi ghế = một vé đủ tiền (`ticket.funded == amount`); vé có thể ghép nhiều proof | `reserve` |
| Trong cùng bảng, một địa chỉ nhận không được xuất hiện hai lần | `Batch.queuedRecipient` |
| Bảng sống 1 ngày, hết hạn thì từng phần hoàn về note | `Batch.expiresAt`, `refundPart` |
| Chi trả không cần quyền: ai cũng gọi được | `executeBatch` |
| Một người nhận từ chối ETH → **cả bảng** revert (F-8) | `PayoutFailed(i)` |

## Chọn bảng nào — quy tắc xếp hạng

`pool/board.mjs → rank()`:

1. Bảng còn ghế, **đầy hơn** trước (tỷ lệ `count/target`).
2. Cùng tỷ lệ → **tổng tiền đã khoá lớn hơn** trước (`amount × count`).
3. Vẫn bằng → mệnh giá lớn hơn trước.
4. Bảng đã đầy rời khỏi danh sách "để vào", chuyển sang danh sách "cho relayer chi".

Ví dụ thật trong test (`ranking prefers the fuller table…`): 0,5 ETH (2/3, khoá 1,0) xếp
trước 0,25 ETH (2/3, khoá 0,5), và cả hai xếp trước 0,05 ETH (1/3, khoá 0,05).

## Ví dụ: 6 người × 1,1 ETH

```
mệnh giá        1,1 ETH mỗi ghế
phí             9 bps  = 0,00099 ETH/ghế → cả bảng 0,00594 ETH
net mỗi người   1,09901 ETH
một giao dịch   BatchPaid(amount, round, 6, 6 × net, 6 × fee)
gas đo được     309.773 gas (6 ghế, test: fixtures + verifier giả)
```

30 ghế cùng mệnh giá 0,1 ETH: **1.262.981 gas** cho một giao dịch trả 30 người
(`a full 30-seat table settles in one transaction under 1.4M gas`).

## Relayer tự chi khi đủ người

```js
import { boardRows, settleBoard } from './pool/board.mjs';
const rows = boardRows(await readPool(pool, provider, fromBlock));
await settleBoard({ rows, send: (name, args) => wallet[name](...args) });
```

`settleBoard` chỉ gọi `executeBatch` cho bảng có `status === 'ready'`. Nó không cầm note,
không biết secret, không nhận được gì ngoài rebate mà pool đã trả cho người gọi. Keeper
chạy vòng này mỗi block (xem `pool/keeper.mjs` cho đường cũ). Vì `executeBatch` là
permissionless, nếu keeper của bạn chết thì người khác vẫn chi được — chỉ chậm hơn.

## Ví dụ "một người tạo rút thông minh cho 6 người"

Một ví có thể tự mở bảng 6 ghế 1,1 ETH và tự lấp cả 6 ghế bằng 6 địa chỉ nhận khác nhau.
Hợp đồng **cho phép** (chỉ cấm trùng địa chỉ nhận trong cùng bảng), và test
`one wallet may hold every seat…` xác nhận điều đó chạy đúng: 6 ghế, một giao dịch, mỗi
địa chỉ nhận đúng `net`.

Nhưng phải nói thẳng: **6 ghế không phải 6 người.** Trên chain, một bảng 6 ghế do một
người lấp và một bảng 6 ghế do sáu người lấp là **không phân biệt được** — đó chính là
tính chất của hệ thống, không phải lỗi. Hệ quả:

- Bảng đầy do một người **không tăng anonymity set**; chỉ đổi lấy việc khoản chi của bạn
  trông giống một khoản chi chung.
- UI/CLI chỉ được hiển thị **"ghế"**, không được ghi "6 người đang rút" — nếu không là nói dối.
- Vì lý do đó, mệnh giá cố định (0,05 / 0,1 / 0,25 / 0,5 / 1,1 / 2 ETH — `DEFAULT_LADDER`)
  quan trọng hơn số ghế: nó gộp những người thật vào cùng một hình dạng giao dịch.

## Giới hạn đã biết

| # | Giới hạn | Ghi chú |
| --- | --- | --- |
| B-1 | Một người nhận hỏng làm cả bảng revert (F-8) | Phải hoàn từng vé hoặc loại người đó bằng tiêu chí chọn |
| B-2 | Số ghế không nói gì về số người thật | Xem mục trên |
| B-3 | Mỗi mệnh giá chỉ một bảng mở | Muốn nhiều bảng song song phải thêm `round` vào lựa chọn của client (hợp đồng đã hỗ trợ `round` tăng dần) |
| B-4 | Bảng hết hạn sau 1 ngày | Ai không đủ người thì hoàn về note, mất gas chứ không mất tiền |
| B-5 | Proof của mỗi ghế phải dựng trên root còn trong cửa sổ 100 root (F-7) | Ví phải đọc `currentRoot()` lúc bắt đầu sinh proof |
