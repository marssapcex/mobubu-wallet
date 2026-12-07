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
| Bảng **một mình thì sống 1 tuần**, hết hạn là hoàn được | `Batch.expiresAt`, `refundPart` |
| Có **từ 2 ghế trở lên thì bảng không còn hạn** | `reserve`: ghế thứ hai đặt `expiresAt = 2^64-1` |
| Ghế rời bảng bất cứ lúc nào, kể cả khi đã xếp hàng | `refundPart` → `_unqueue` (swap-and-pop) |
| Rời xuống còn 1 ghế thì bảng lại có hạn 1 tuần | `_unqueue` khôi phục `expiresAt` |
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

## Hạn của bảng

| Trạng thái | Hạn | Vì sao |
| --- | --- | --- |
| 1 ghế (chưa ai vào cùng) | **1 tuần** kể từ lúc mở | để người nạp không bị treo tiền mãi khi không có ai |
| từ 2 ghế trở lên | **không hạn** (`expiresAt = 2^64-1`) | có người cùng bảng nghĩa là bảng đáng chờ; muốn ra thì tự bấm rời |
| rời xuống còn 1 ghế | lại **1 tuần** tính từ lúc rời | người còn lại không bị treo vĩnh viễn |
| đã đủ ghế | không hạn, chỉ chờ relayer chi | chi là permissionless |

## Rời bảng và hoàn tiền

Mọi đường ra đều trả về **note riêng** (không trả ETH công khai):

| Tình huống | Điều kiện | Ai gọi được |
| --- | --- | --- |
| Vé **chưa đủ tiền** | bất cứ lúc nào | chủ vé, hoặc keeper có `terms` |
| Vé **đã đủ tiền** trong bảng còn sống | bất cứ lúc nào — ghế bị rút khỏi `entries` | chủ vé, hoặc keeper có `terms` |
| Bảng hết hạn (chỉ còn 1 ghế) | sau `expiresAt` | chủ vé, hoặc keeper có `terms` |
| Bảng đã chi nhưng vé chưa đủ tiền | sau khi chi | chủ vé |

Rút một ghế đã xếp hàng dùng swap-and-pop trên `entries`, xoá `queuedRecipient` của người
đó và — nếu bảng rơi xuống dưới 2 ghế — đặt lại hạn 1 tuần. Toàn bộ nằm trong
`EthPoolState._unqueue`, đã có test cho cả ba hệ quả (đếm ghế, hạn, dùng lại địa chỉ nhận).

Rời bảng cũng **giảm chính con số `funded` của vé** (`EthPoolState.refundPart`). Nếu thiếu
bước này, người dùng có thể rời rồi vào lại và tạo ra một vé "đủ tiền" trong khi escrow
thiếu — đây là **F-10**, phát hiện trong đợt audit này và đã sửa kèm test.

Lệnh:

```js
import { leaveTable } from './pool/board.mjs';
await leaveTable({ terms, nullifiers: [n1, n2], send: (name, args) => wallet[name](...args) });
```

`refundPart(terms, nullifier)` dựng lại `ticketId = keccak(domain, terms)`, nên muốn hoàn hộ
người khác thì keeper phải được cấp `terms` của họ. Đó là giới hạn **B-6**, ghi rõ chứ không
giấu: không có cách nào để một relayer tự nghĩ ra `terms` từ log.

## Chi phí gas đo được (harness + verifier giả)

| Thao tác | Gas | Ghi chú |
| --- | --- | --- |
| Một `hash2` (Poseidon width 8, 32 vòng) | **153.790** | đo trực tiếp trên contract Poseidon |
| `deposit` (1 lá, tự gộp cây) | 4.711.334 | 32 hash dồn vào chính giao dịch nạp |
| `reserve` (1 lá hoàn, chèn theo lô) | 807.883 | lá chờ lần `commitRoot` kế tiếp |
| `refundPart` (1 lá, chèn theo lô) | 96.564 | như trên |
| `commitRoot` (2 lá đang chờ) | 4.347.941 | 32 hash **một lần cho mọi lá** |
| `withdraw` với proof thật | **4.037.640–4.107.790** | năm lần chạy CI, proof 93.096–96.488 B; trước khi gộp cây là 8.238.300 |
| `executeBatch` 3 ghế | 190.875 | rẻ: chỉ chuyển ETH + kế toán |
| `executeBatch` 30 ghế | 1.262.981 | ~42k/ghế |
| Join trùng địa chỉ nhận (bị từ chối sớm) | **61.350** | trước đây ~5.000.000 vì đã hash cây xong mới revert |

Kết luận: chi phí cây Merkle đã rời khỏi giao dịch của người dùng. `reserve` và `refundPart`
chỉ còn phần kế toán; 32 phép băm nằm ở một lần `commitRoot` chia cho mọi lá đang chờ. Giao
dịch rút giờ bị chi phối bởi **kích thước proof** (sàn calldata EIP-7623 ≈ 3,87 M), không
phải bởi Solidity. Muốn rẻ hơn phải làm proof nhỏ hơn — đổi shape (Mức 2 trong
`docs/HANDOFF-STARK.md`) hoặc statement riêng (Mức 3).

## Giới hạn đã biết

| # | Giới hạn | Ghi chú |
| --- | --- | --- |
| B-1 | Một người nhận hỏng làm cả bảng revert (F-8) | Phải hoàn từng vé hoặc loại người đó bằng tiêu chí chọn |
| B-2 | Số ghế không nói gì về số người thật | Xem mục trên |
| B-3 | Mỗi mệnh giá chỉ một bảng mở | Muốn nhiều bảng song song phải thêm `round` vào lựa chọn của client (hợp đồng đã hỗ trợ `round` tăng dần) |
| B-4 | Bảng hết hạn sau 1 ngày | Ai không đủ người thì hoàn về note, mất gas chứ không mất tiền |
| B-5 | Proof của mỗi ghế phải dựng trên root còn trong cửa sổ 100 root (F-7) | Ví phải đọc `currentRoot()` lúc bắt đầu sinh proof |
| B-6 | Hoàn hộ người khác cần biết `terms` của họ | `ticketId` dựng từ `terms`; keeper chỉ quét được vé mình được cấp |
| B-7 | ~~Vé đã đủ tiền không rời được~~ **đã bỏ** | Ghế đã xếp hàng giờ rời được ngay (`_unqueue`) |
| B-8 | Hoàn tiền chỉ chèn một lá (`_insertDeferred`), phần gộp 32 tầng do lần `commitRoot` kế tiếp trả | Rời bảng không còn tốn ~4,5 M gas; note hoàn chờ gộp như note tiền dư |
| B-9 | Bảng từ 2 ghế không bao giờ tự hết hạn | Nếu cả hai biến mất, tiền nằm trong escrow tới khi một người quay lại rời bảng; không ai khác rời hộ được nếu không có `terms` (B-6) |
