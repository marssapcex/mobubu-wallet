# hcmtrail — nạp và rút ETH bằng khóa note

**ETH thử, một cây note.** `EthShieldedPool` chỉ chạy trên **Ethereum L1** (lab chain `31337`): một pool, một cây note, một hợp đồng [staking HCMT](ETH-FEE-STAKING.md). Không có Arbitrum, Base, làn thứ hai, cầu hay thông điệp liên mạng — giao diện chỉ rút cùng mạng từ số dư note.

## Chạy lab

Node.js ≥22.13. Để tạo proof trong trình duyệt, cần thêm Git và Rust 1.88.0 với target WASM:

```sh
npm ci --ignore-scripts
npm --prefix hcmtrail-native ci --ignore-scripts
rustup toolchain install 1.88.0 --profile minimal --target wasm32-unknown-unknown
RUSTC="$(rustup which --toolchain 1.88.0 rustc)" npm --prefix hcmtrail-native run build:pool:legacy:wasm
npm run pool:eth:legacy
```

Không có Rust thì **không cần tự build**: job `prover` trong CI (`.github/workflows/eth-pool.yml`)
cài đúng `rustc 1.88.0` + `wasm32-unknown-unknown`, build `prover.wasm`, build lại lần hai và
từ chối nếu hai hash khác nhau, rồi chạy `test:pool:fresh` + `test:pool:key` với proof thật.
Artifact `eth-pool-prover-wasm` được giữ 90 ngày:

| | |
|---|---|
| `prover.wasm` | **768.261 B** |
| sha256 | `8478b5b077ac2174fd98b7678ddcd87efb7317e7798cd4bf9c4f991fc3e289f0` |
| đo trên | hai lần chạy độc lập (run 47660269430, 47664724346), cùng hash |

Tải artifact về đặt tại `hcmtrail-native/build/eth-pool/prover.wasm` là chạy được hai suite trên
mà không cần toolchain. Hash nằm trong step summary của job và trong comment trên pull request.

Mở preview thường **4184**. Để dùng [relayer HCMT](ETH-RELAYER.md), chạy `npm run pool:eth:relayer:lab` và mở preview **4186**. Chỉ có một mạng lab (Ethereum L1), nên không còn bộ chọn mạng: khóa note luôn thuộc pool duy nhất của lab. Trình duyệt cần Web Workers, WebAssembly, `JSON.rawJSON` và `crypto.getRandomValues`. Prover cục bộ có thể mất vài phút. `POOL_PERIODIC_CACHE` tùy chọn trỏ tới cache **tham số công khai** `periodic.top` của prover ghim; không đặt khóa hoặc witness vào biến này. Khởi động lại lab tạo deployment mới; khóa note thử của phiên cũ không được di trú. Giao diện không cần kết nối ví tiền thật.

## Nạp, rút và hoàn

| Thao tác | Cách dùng |
| --- | --- |
| **Nạp** | Nhập ít nhất **0,01 ETH trước phí**. Ghi lại khóa `hceth3.…` hoặc tải file note JSON rồi xác nhận. Note ghi có đúng số wei sau phí. |
| **Rút ngay** | Dán khóa note, bấm **Mở khóa**. Nhập địa chỉ nhận ETH trên Ethereum L1; để trống số lượng để dùng hết note. Nếu proof để lại tiền dư, ứng dụng yêu cầu lưu khóa mới trước khi gửi. |
| **Rút thông minh** | Chọn lô hoặc mức ETH **trước phí** và sĩ số 5–100. Chỉ lượt góp đủ và qua verifier được đếm. Khi đủ lượt cho các địa chỉ khác nhau, một giao dịch trả cả lô; từng địa chỉ nhận đúng cùng số wei. Ví dụ `0,5 ETH` × `20` lượt trả `0,49955 ETH` đến từng địa chỉ. |
| **Hoàn về note** | Bảng một mình hết hạn sau **1 tuần**, hoặc bất kỳ ghế nào bấm rời lúc còn sống, hoặc phần chưa đủ của lô đã chi — tất cả đều hoàn về note riêng. Mở lại bản sao đã lưu để xử lý tiếp. Không thu phí lúc giữ chỗ hoặc khi hoàn. |

Khóa note không phải private key ví. Đó là bản sao **không mã hóa** gồm bí mật mở note, giá trị và miền của deployment; checksum phát hiện chép nhầm chứ không thay quyền chi. Ai có khóa/file đều có thể chi note. Không dán seed phrase hoặc khóa ví thật. Không gửi khóa note qua chat hay máy chủ. Giao diện chỉ gửi calldata công khai, tạo và kiểm proof trong trình duyệt, không lưu khóa note vào local/session storage. Nếu bị mất khóa note, không có admin khôi phục.

## Phí và số dư

`fee = floor(grossWei × 9 / 10.000)`, `net = grossWei − fee`. Ví dụ nạp 1 ETH tạo note **0,9991 ETH**; rút hết note nhận **0,99820081 ETH**. Phí nạp là 0,0009 ETH, phí rút là 0,00089919 ETH, gas trả riêng. Phí vào [staking](ETH-FEE-STAKING.md) tại mạng nạp hoặc mạng thực sự chi trả. Khi có [relayer đạt điều kiện](ETH-RELAYER.md), phí rút được phân giữa quỹ staking và tín dụng relayer; số ETH người dùng nhận không đổi. Khoản dưới 1.112 wei có phí 0 wei.

- Mỗi giao dịch nạp thu phí một lần, rồi chia **net** thành một hoặc nhiều note. `depositBatch` chỉ chấp nhận cung cấp cam kết tổng đúng net.
- Rút riêng chứng minh tổng `net + fee` được tiêu, đồng thời bind `net`, `fee`, người nhận, địa chỉ staking cố định và change trong statement. Không thể đổi đích hoặc sửa phí bằng cách gửi lại calldata. Nếu một giao dịch revert, không mất note hay phí.
- Lô giữ chỗ theo gross. Khi lô trả, tính phí một lần trên **mỗi lượt hoàn chỉnh**, không trên từng proof góp tiền. Payout hoặc ghi phí lỗi thì cả giao dịch rollback. Những phần được hoàn về note giữ nguyên giá trị.
- Một proof xử lý tối đa **18,446744069414584319 ETH trước phí** (`Goldilocks.P - 2` wei). Đây không phải trần số dư pool. Nạp hoặc rút lớn có thể cần vài giao dịch, phí làm tròn theo từng lần nạp/rút riêng; giao diện hiện số net. Rút riêng nhiều bước không nguyên tử. Lô có thể góp từ nhiều note và chỉ thu một phí trên lượt.
- Trong vận hành bình thường, số dư pool bằng `shieldedNative + reservedNative + outboundNative + liquidityNative` (không tính ETH gửi ép). Staking hạch toán phần phí riêng. ETH bị ép gửi không tạo thêm note, stake hay thưởng.

## Cây note: chèn theo lô, gộp một lần

Cây note sâu **32** tầng Poseidon. Một lần rút tạo hai note tiền dư, và chèn chúng ngay
trong giao dịch rút tốn 32 phép băm — **4,66 M gas**, hơn nửa chi phí giao dịch trong khi
proof định dạng 7 đã là 95,7 KB. Vì vậy:

- `withdraw` và `refundPart` **chỉ chèn lá** (`_insertDeferred`): lá đi lên theo đường phải
  tới tầng trống đầu tiên, trung bình nửa phép băm mỗi lá. `LeafAppended` vẫn mang **chỉ số
  cuối cùng**, nên client dựng lại đúng cây đó.
- `commitRoot()` là **permissionless**: gộp mọi lá đã chèn kể từ lần trước thành một root
  bằng đúng 32 phép băm, không phụ thuộc số lá.
- `deposit` và `depositBatch` **tự gộp** ngay trong giao dịch, nên người nạp không chờ ai.
- `publishedCount` cho biết root đang phủ tới lá nào; `leafCount − publishedCount` là số lá
  đang chờ gộp. Keeper (`settleReady`) gộp trước khi chi bảng, giao diện cũng gọi sau mỗi
  lần chi.

| Thao tác | Gas đo được |
|---|---|
| `withdraw` với proof thật (95.752 B) | **4.086.837** (trước khi gộp cây: 8.238.300) |
| `withdraw` lần đo thứ hai (96.488 B) | **4.105.502** — kích thước proof đổi theo witness |
| `withdraw` lần đo thứ ba (93.096 B) | **4.037.640** — nhỏ hơn thì rẻ hơn, ~20 gas mỗi byte proof |
| `withdraw` lần đo thứ tư (95.912 B) | **4.107.790** — cùng mã nguồn, witness khác |
| `withdraw` phần hợp đồng, verifier giả | 466.694 |
| `commitRoot`, 2 lá đang chờ | 4.345.855 |
| `commitRoot`, không có gì chờ | 38.582 |
| `deposit` (1 lá, tự gộp) | 4.711.716 |

Đánh đổi phải nói rõ: **note tiền dư chỉ chứng minh được sau khi có ai đó gọi `commitRoot`.**
Không ai có quyền chặn — hàm mở cho mọi địa chỉ và rẻ hơn một lần rút — nhưng nếu cả lab
không gọi thì note đó nằm chờ. Chi phí gộp chia đều cho mọi lá trong cùng lần gộp, nên chỉ
có lợi khi mỗi lần gộp có từ hai lá trở lên; một người dùng đơn lẻ trả gần như cũ, chỉ khác
là giao dịch rút của họ nhẹ đi một nửa.

## Kiểm thử và phát hành

```sh
npm --prefix hcmtrail-native run build:pool:legacy # compile, không triển khai
npm test                                          # pool, bảng rút, staking, FRI, CLI, lab server và khóa release
npm --prefix hcmtrail-native run test:pool:key    # cần WASM; khóa note, proof thật, fee, claim
npm --prefix hcmtrail-native run test:pool:fresh   # luồng dài: proof thật và lô 5 lượt
```

`test:pool:key` dùng khóa note trên VM Ethereum L1, tạo STARK thật, trả net và dùng HCMT đang stake để nhận phí ETH sau khi kỳ đóng. Test chi lô 100 lượt chỉ dùng proof fixture để đo bước kế toán và chuyển ETH; không phải xác minh 100 proof trong một giao dịch.

**STARK không tự chứng minh hậu lượng tử.** Lab dùng verifier NotBefore A ghim đúng bytecode; mức cổ điển upstream báo khoảng 80,1 bit. FRI nghiên cứu chưa chứng minh quyền chi note. Cổng phát hành vẫn yêu cầu ≥256 bit soundness cổ điển và phân tích lượng tử được rà soát cho mục tiêu 128 bit, xem [ETH-POOL-STARK256.md](ETH-POOL-STARK256.md). Số tiền, địa chỉ payout, thời gian và dữ liệu staking công khai. Không triển khai lên chain công khai và không nạp tiền thật.
