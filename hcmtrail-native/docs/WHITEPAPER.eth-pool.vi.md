# hcmtrail ETH Pool

Note riêng, rút ETH đúng từng wei

Bản nghiên cứu 0.1 · Ngày 18 tháng 11 năm 2026 · Ethereum devnet 31337

> Tài liệu nghiên cứu bản trước phí và staking. Giao thức lab hiện hành: [ETH Pool](ETH-POOL.md) và [staking theo kỳ](ETH-FEE-STAKING.md).

## Tóm tắt

hcmtrail ETH Pool là thiết kế pool **chỉ nhận và trả ETH trên cùng một chain Ethereum**. Người dùng nạp theo số nguyên wei và giữ một *note* — dữ liệu riêng cho phép chi cam kết đã nạp. Trình duyệt tạo bằng chứng STARK từ note; hợp đồng kiểm bằng chứng mà không yêu cầu công bố bí mật chi hay vị trí lá đã dùng. Người dùng có thể rút ngay, hoặc giữ chỗ trong một lô mà mọi lượt nhận cùng số wei. Khi đủ số lượt theo mục tiêu của lô (lab hiện hành: 3–30), **một giao dịch nguyên tử** trả toàn bộ. Nếu lô không thanh toán đúng hạn, phần đã giữ chỗ có thể trở về một note đã được proof ràng buộc.

Điểm thiết kế chính là **xác minh quyền chi khi giữ chỗ, không khi thanh toán lô**. Nhờ đó, giao dịch cuối không phải chạy lại từng STARK. Các phép đo trên máy ảo local gồm một lần rút bằng proof WASM và một lô năm lượt được cấp tiền, xác minh và chi trả trong VM. Cơ chế lô làm các khoản chi bằng nhau và đồng thời; nó không giấu địa chỉ nhận hay chứng minh số người tham gia độc lập.

**Không nhận ETH thật.** Luồng chi note NotBefore A mới chạy trên devnet. HCFR v2 mới kiểm tra tính gần đa thức bậc thấp (FRI), chưa chứng minh quyền chi. Điều kiện phát hành là **ít nhất 256 bit soundness cổ điển** cho proof chi note thực tế **và** phân tích lượng tử riêng cho mục tiêu 128 bit. Chưa có profile đạt điều kiện.

**Từ khóa:** ETH, note commitment, STARK, DEEP-FRI, nullifier, exact-wei, thanh toán nguyên tử, QROM.

### Nội dung

| Mục | Nội dung |
| --- | --- |
| 1–2 | Kiến trúc ETH-only · note · quan hệ chi |
| 3–4 | Hàng đợi exact-wei · bảo toàn · giới hạn riêng tư |
| 5–6 | Ngưỡng an toàn · số đo EVM và trình duyệt |
| 7 | Điều kiện phát hành và tái lập |

<!-- page-break -->

## 1. Kiến trúc và phạm vi

Pool giải quyết một bài toán hẹp: chuyển **quyền chi ETH** từ khoản nạp công khai sang note riêng, sau đó trả ETH cho một địa chỉ do note ủy quyền. Không có bridge, đổi tiền, tài sản bọc, oracle giá, thanh khoản đối ứng hay token quản trị. Đây không phải bản triển khai của thiết kế đa chuỗi, lô cố định 50 lượt. Hai đường ra dùng chung sổ note: **Rút ngay** thanh toán mỗi proof độc lập; **Rút thông minh** chuyển số wei đã chứng minh vào ký quỹ lô trước khi thanh toán.

```mermaid
flowchart LR
    A[Trình duyệt: note và proof local] -->|Cam kết + ETH| B[Nạp vào cây note]
    B --> C[Xác minh proof chi]
    A -->|Proof + tham số công khai| C
    C -->|Rút ngay| D[Trả ETH]
    C -->|Giữ chỗ| E[Ký quỹ theo mức wei]
    E -->|Đủ lượt, trước hạn| F[Trả cả lô]
    E -->|Đủ điều kiện hoàn| G[Thêm note hoàn vào cây]
```

*Hình 1. Hai đường chi dùng chung verifier. Giữ chỗ chuyển nghĩa vụ sang ký quỹ, không chuyển ETH ra. Keeper không giữ note hoặc bí mật chi.*

### 1.1 Nạp và lưu note

Ví dùng bộ sinh ngẫu nhiên của trình duyệt để tạo bí mật chi `s` và giá trị làm mù `b`. Gọi `H₂` là hàm Poseidon/Goldilocks hai đầu vào, mỗi đầu vào bốn phần tử trường. Với số wei `v`, hai phần 32 bit `v_lo, v_hi` và mã ETH bằng 0, commitment được tính như sau:

```text
pk = H₂(s, SPEND)         O = H₂(pk, b)
C  = H₂([v_lo, v_hi, 0, NOTE], O)
```

Nhãn `SPEND` và `NOTE` tách miền. Giao dịch gửi **ETH và cam kết chủ note `O`**, không gửi `s` hoặc `b`. Hợp đồng tính lá `C` từ `v` và `O`, rồi thêm vào cây Merkle sâu 32, không xóa lá cũ. Lá số 0 đại diện miền deployment, không mang tiền. Hợp đồng công bố lá và root để client dựng lại cây. Mô hình commitment, membership và nullifier có tiền lệ ở các hệ thống thanh toán ZK [[1]][zerocash].

### 1.2 Số tiền và miền

`1 ETH = 10^18 wei`. Client chuyển thập phân sang số nguyên, không làm tròn; hợp đồng kiểm `msg.value ≥ 0,01 ETH` **mỗi giao dịch nạp**. Mỗi note hoặc phần chi được giới hạn bởi `p−2 = 18.446.744.069.414.584.319 wei`, với `p = 2^64−2^32+1`. Đây là giới hạn của profile legacy, **không phải trần tổng của pool hay mức trả của lô**. Nếu nạp nhiều note, tổng phải đúng `msg.value`; khoản lớn có thể cần nhiều giao dịch để giới hạn gas.

Miền là Keccak-256 của ABI chứa nhãn `HCMTRAIL-ETH-POOL-v1`, chain ID, địa chỉ pool và image STARK. Root phải do pool công bố, không do prover tự khai. Bản sao note chỉ dùng đúng deployment; miền không tự phân biệt hai fork sao chép cùng chain ID, địa chỉ và trạng thái.

<!-- page-break -->

## 2. Quan hệ chi và hai chế độ rút

Quan hệ *join–split* (gộp đầu vào, tách tiền dư) có hai đầu vào và hai đầu ra. Với mỗi đầu vào dương, witness chứa dữ liệu mở note và đường Merkle chứng minh lá có trong root đã công bố. Với lá `C` ở chỉ số `i`, nullifier là `H₂(H₂(H₂(s,NULL),C),[i,0,0,0])`; quan hệ ràng buộc `i` với đường cây để cùng lá không thể dùng nhiều chỉ số. Client dùng một note dương và một đầu vào giá trị 0 có miền nullifier riêng. Bằng chứng kiểm cam kết tiền dư và **bảo toàn trên số nguyên**, không chỉ đồng dư trong trường (mọi số hạng tính bằng wei):

```text
v₀ + v₁ = c₀ + c₁ + a + f
```

`a,f` là hai trường số tiền công khai của hệ ràng buộc đại số (AIR) được tái sử dụng; `c₀,c₁` là các giá trị dư. STARK là họ bằng chứng minh bạch, không cần bộ tham số sinh từ một bí mật thiết lập [[2]][stark]. Hợp đồng tự dựng statement từ calldata; kiểm root, encoding trường chuẩn tắc, thời điểm `notBefore` khác 0 trên lưới 600 giây và không vượt timestamp block, hai nullifier phân biệt/chưa dùng, đủ số dư và đủ chỗ cho hai commitment dư. Sau khi verify, hợp đồng ghi cả hai nullifier đã dùng, thêm cả hai commitment vào cây; client chỉ giữ dữ liệu mở của đầu ra dương.

| Vị trí public limb | Dữ liệu trong NotBefore A |
| --- | --- |
| 0–7 | 4 limb root cây note; 4 limb association root bằng root đó |
| 8–15 · 16–23 | Hai nullifier · hai commitment tiền dư |
| 24–27 | `a`, `f`, tài sản ETH (=0), tag phân biệt chế độ |
| 28–35 · 36 | Hai trường địa chỉ, mỗi trường bốn limb 48-bit · `notBefore` |

**Rút ngay.** `tag = 0`, `a = v_rút`, `f = 0`, địa chỉ chính là người nhận. Một relayer có thể gửi calldata, nhưng không thể đổi người nhận trong proof hợp lệ. Hợp đồng kiểm proof rồi gọi chuyển đúng số wei; nếu người nhận từ chối, việc ghi nullifier, thêm change và chuyển tiền cùng revert. Không giữ chỗ, không cần lô. Client xử lý khoản rút từ nhiều note thành những lần chi riêng.

**Rút thông minh — giữ chỗ.** Hợp đồng tính `id = Keccak256(ABI(domain, terms))` với `terms = (mức wei, vòng, target, người nhận, salt)`. Một hash có nhãn riêng ràng buộc `id` và cam kết chủ note hoàn `refundOwner`. Với phần góp `v > 1`, `(a,f) = (v−1,1)` và hai trường địa chỉ tổng hợp mang hai nửa hash; `tag = 1`. Với `v = 1`, không có chân phí: địa chỉ và tag khác 0 mang **223 bit** của hash. Hai địa chỉ tổng hợp **không được chuyển tiền**; `a+f` chuyển toàn bộ `v` sang ký quỹ. Đây là adapter cho AIR cũ, **không phải binding đủ cho ngưỡng 256 bit**.

<!-- page-break -->

## 3. Hàng đợi, quyết toán và hoàn note

Một lô được định danh bởi **số wei chính xác** `A` và số vòng `r`. Mỗi mức chỉ có một vòng đang hoạt động. Giao dịch giữ chỗ đầu tiên **qua verifier** mở vòng mới, chọn `k ∈ [5,100]` và đặt hạn 24 giờ theo timestamp chain. Các phần chi sau phải khớp `A`, vòng và `k`. Một ticket có thể góp nhiều phần; chỉ khi tổng đạt đúng `A` mới tăng sĩ số `m`. Không thể đếm một ticket hai lần hoặc góp quá phần còn thiếu. Với `reserve`, số wei dịch chuyển từ sổ shielded sang sổ ký quỹ và hai commitment dư được ghi ngay.

```mermaid
stateDiagram-v2
    state "Mở · m < k" as Open
    state "Đủ · m = k" as Ready
    state "Đã trả" as Paid
    state "Hết hạn, chưa trả" as Expired
    state "Hoàn phần góp thành note" as Refund
    [*] --> Open: Phần giữ chỗ hợp lệ đầu tiên
    Open --> Ready: Đủ k lượt trước hạn
    Ready --> Paid: executeBatch trước hạn
    Open --> Expired: Tới hạn
    Ready --> Expired: Tới hạn
    Expired --> Refund: Từng phần chưa trả
    Paid --> Refund: Chỉ phần của lượt chưa đủ
```

*Hình 2. Khi lô đủ, không nhận thêm. Ai cũng có thể gọi `executeBatch` hoặc `refundPart` khi đủ điều kiện. Hoàn từng phần tạo note, không chuyển ETH ra khỏi pool.*

Ví dụ, màn hình **18/26** ở mức **10 ETH** nghĩa là 18 lượt đủ tiền và **còn thiếu 8** lượt, mỗi lượt đúng 10 ETH. Đủ thì giao dịch cuối trả 26 khoản, tổng 260 ETH, không chạy lại proof. Nếu một địa chỉ từ chối, **cả giao dịch bị hoàn tác**. Mỗi `CALL` chuyển ETH yêu cầu 35.000 gas, ngoài stipend theo quy tắc EVM. Keeper chỉ phát giao dịch; không chọn lại người nhận hay ký thay chủ note.

### 3.1 Bất biến sổ cái

Gọi `S` là số wei thuộc sổ shielded, `R` là số wei đã giữ chỗ, `B` là số dư ETH của hợp đồng. Từ trạng thái khởi tạo và với verifier đúng, chuyển trạng thái duy trì các quan hệ sau:

| Thao tác thành công | ΔS | ΔR | ΔB |
| --- | ---: | ---: | ---: |
| Nạp `v` | +v | 0 | +v |
| Rút ngay `v` | −v | 0 | −v |
| Giữ chỗ `v` | −v | +v | 0 |
| Trả lô `k × A` | 0 | −k × A | −k × A |
| Hoàn một phần `v` | +v | −v | 0 |

Khi không có ETH bị ép vào, `B = S + R`; nếu có ETH bị ép vào, `B ≥ S + R` và phần dư không tạo quyền rút. Gọi `L` là số lá đã dùng và `F` là số lá dành trước cho các phần có thể hoàn. Hợp đồng duy trì `L + F ≤ 2^32`. Khi hoàn, marker chi cũ **không** được xóa: hợp đồng giảm ký quỹ, thêm đúng cam kết note hoàn và xóa quyền hoàn của phần đó. Lượt đủ tiền đã trả không thể hoàn. Root và nullifier không hết hạn. Cây hữu hạn; chưa có cơ chế di trú khi hết chỗ.

<!-- page-break -->

## 4. Riêng tư, rủi ro và khả năng hoàn tất

### 4.1 Thông tin nằm ở đâu

| Nơi quan sát | Thấy gì và không thấy gì |
| --- | --- |
| Thiết bị người dùng | Bí mật, blinding, đường Merkle được dựng từ dữ liệu công khai, file backup và opening của note dư/hoàn. Web Worker trên thiết bị nhận witness để tạo proof. |
| Chain và relayer | Giao dịch nạp, số wei, root, nullifier, commitment change/hoàn, proof và các tham số của rút hoặc giữ chỗ. **Recipient của lô đã công khai ở admission**, không đợi tới lúc payout. |
| Keeper | Chỉ cần đọc trạng thái lô và phát `executeBatch`. Không cần opening hay trao đổi dữ liệu riêng với người dùng. |

Ở bản lab, API gửi giao dịch nhận `pool`, `data` và `value` công khai; không có endpoint tải file note. Trình duyệt tải dữ liệu cây, dựng lại root rồi chạy WASM; client kiểm đầu ra prover khớp statement và yêu cầu lưu backup có note dư/hoàn **trước khi gửi**. File JSON **không được mã hóa mặc định**; ai có opening đúng có thể chi note chưa dùng. Client giới hạn file 2 MB (2.000.000 byte), tối đa 4.096 note và 4.096 phần hoàn. Mất opening có thể mất quyền chi. Cần tin thiết bị, mã trang và nguồn phân phối WASM; chạy local không bảo vệ khỏi extension, máy đã bị xâm phạm hay kênh phụ.

### 4.2 Không định nghĩa sĩ số là tập vô danh

Lô làm những khoản đầu ra cùng có giá trị `A` và nằm trong cùng một giao dịch. Nó không xóa dấu vết giao dịch nạp và giữ chỗ. Đối thủ có thể dùng số tiền hiếm, root đã chọn, thời điểm nạp/giữ chỗ, địa chỉ dùng lại, gas payer, log và lưu lượng mạng, hoặc hành vi chi tiêu sau đó để rút hẹp tập ứng viên. Một người có thể tạo nhiều ticket hoặc dùng lại cùng recipient; hợp đồng không xác minh danh tính hay sự độc lập. **26 lượt không hàm ý 26 người, 26 ứng viên ngang xác suất hay một độ ẩn danh đã đo.**

### 4.3 Mô hình đối thủ và giới hạn

- **Prover hoặc relayer không đáng tin.** Mục tiêu là không chi khi thiếu witness hoặc sai điều khoản; dựa vào soundness, binding của các cam kết, verifier đã ghim và cách EVM thực thi. Nullifier chống chi lại trong trạng thái pool. Sao chép proof vào giao dịch khác không cho phép đổi đích, nhưng thứ tự mempool có thể ảnh hưởng việc vào lô. Không có khóa quản trị để đổi verifier hay khôi phục file note.
- **Liveness của lô.** Một người có thể mở vòng bằng một phần góp hợp lệ hoặc dùng recipient từ chối nhận để lô đầy không trả được. Không thể đổi đích hoặc loại một ticket đủ tiền để cứu lô. Hết hạn mở quyền gọi hoàn, không tự hoàn; cần chain tiến và có người gửi giao dịch. Đổi vòng/target có thể buộc tạo proof mới.
- **Biên Ethereum.** Chữ ký của ví nạp không cấp quyền chi note. Chữ ký giao dịch, tài khoản nhận và đồng thuận Ethereum vẫn có giả thiết mật mã, finality và liveness riêng. ZK của proof, dưới giả thiết của đúng cấu hình, không đồng nghĩa với tính không liên kết của cả giao thức. Chưa có cận hậu lượng tử cho toàn vòng đời ETH.

<!-- page-break -->

## 5. Soundness và yêu cầu hậu lượng tử

**NotBefore A là cấu hình legacy, không đạt ngưỡng phát hành.** Dùng NOXP format 7, Keccak-256, DEEP-FRI radix 8, domain `2^23`, rate 1/64 và 19 query. Ba tham số grind của DEEP, fold, query lần lượt là 19, 21 và 28. Upstream công bố khoảng **80,1 bit cổ điển ở vòng fold giới hạn** [[3]][upstream]. Con số 142 bit theo giả thuyết proximity cho pha query không thay cận đã chứng minh. Cận tương tác theo từng vòng và cận không tương tác Fiat–Shamir là hai kết quả riêng [[4]][fri] [[5]][concrete].

| Profile | Field / hash / query | Trạng thái |
| --- | --- | --- |
| NotBefore A | Fp² / Keccak-256 / 19 | Verify chi note trong devnet 31337; không đạt ngưỡng release. |
| HCFR v1 | Fp⁶ / BLAKE2b-512 / 88 | FRI-only, đối chứng lịch sử; không cấp quyền chi. |
| HCFR v2 | Fp⁸ / BLAKE2b-512 / 144 | FRI-only, đã chạy EVM local; không nhận note, không thay A. |

### 5.1 Sàng lọc tham số v2

HCFR v2 dùng `Fp[t]/(t⁸−7)`, domain `N = 2^24`, cận số hệ số `D = 2^18`, sáu fold radix 8 và digest Merkle/transcript đủ 512 bit. 144 vị trí query được lấy có hoàn lại. Mỗi challenge lấy tám `u64` little-endian, bỏ mẫu nếu có limb `≥ p`, tối đa tám lần thử; không lấy dư modulo. BLAKE2b-512 dùng precompile EIP-152 [[9]][blakepre]. Với `ρ = D/N = 1/64`, worksheet theo bán kính chứng minh được dùng hạng tử Johnson `εJ = (m+1/2)^7 N²/(3ρ^(3/2)p⁸)` ở `m = 3`, cộng sáu hạng tử fold `7εJ` và hạng tử query `(7/48)^144`, không tính grinding. Bảng tính còn cấp ngân sách cho copy, composition, kiểm ngoài domain (OOD) và DEEP của AIR chi note **chưa triển khai**.

Tổng sai số **có điều kiện** cho `−log₂ ε ≈ 399,98` trước Fiat–Shamir; phép chiếu theo mô hình oracle ngẫu nhiên cổ điển (ROM) ở `Q = 2^48` truy vấn cho khoảng `351,98`. Bản v1 lần lượt cho `244,43` và `196,43`. Đây là phép sàng lọc tham số, **không phải cận của proof chi note hay work factor ở ngân sách `2^256`**. Hệ thống vẫn trả `releaseAllowed = false`.

### 5.2 Không chia đôi số bit của cả STARK

Với hash lý tưởng `n` bit, Grover cho khoảng `2^(n/2)` quantum query tìm tiền ảnh cố định. Tìm *cặp va chạm bất kỳ* là bài toán khác: birthday cổ điển khoảng `2^(n/2)`, còn BHT khoảng `2^(n/3)` quantum query với giả định bộ nhớ thích hợp [[7]][bht]. Với 512 bit, mốc va chạm lý tưởng là 256 bit cổ điển và khoảng 170,7 bit theo số query lượng tử, **không phải độ an toàn của pool**. Trong mô hình oracle ngẫu nhiên lượng tử (QROM), cận BCS thích hợp phải tính sai số IOP, truy vấn oracle và cam kết Merkle [[6]][qrom]. Ở `t = 2^128`, `λ = 512`, hạng tử `t³/2^λ` đã là `2^-128` trước hệ số và các sai số khác. Không thể suy ra mục tiêu 128 bit từ riêng digest. NIST Category 5 so sánh tài nguyên với tìm khóa AES-256, không chứng nhận pool [[8]][nist].

<!-- page-break -->

## 6. Bằng chứng thực nghiệm và giới hạn EVM

Các đo đạc dưới đây thực hiện trên máy ảo Ethereum local. “Proof thật” nghĩa là proof đã tạo và kiểm bằng stack legacy, ETH thử chuyển số dư thật **trong VM**. Không phải giao dịch công khai, audit độc lập hay cận trên cho mọi người nhận.

### 6.1 Luồng chi note legacy trong VM

| Kiểm tra | Kết quả quan sát |
| --- | --- |
| Nạp nhiều note, rút chính xác | `20,000000000000000001 ETH` chia hai note. WASM không dùng cache rút đúng **7 wei**, giữ đúng tiền dư. |
| Rút ngay bằng proof WASM | **94.760 byte**, 203 giây; **8.190.666 gas**. Đổi đích và replay bị từ chối. Lần chạy lại sau khóa 31337: **1.234.567 wei**, 94.952 byte / 8.209.444 gas. |
| Lô năm lượt có proof thật | Giữ chỗ **8,47–8,92 triệu gas/phần**; không trả trước khi đủ. Một giao dịch thanh toán cả năm: **243.487 gas**. |
| Chi trả 100 lượt | **4.016.580 gas** cho một giao dịch. **Giữ chỗ bằng proof giả trong fixture**, không phải 100 proof thật. Test khác cho thấy một recipient từ chối làm cả lô lùi lại. |
| Trình duyệt và hoàn | Chromium đã nạp, backup/nhập file, prove trong worker, giữ chỗ và đọc **1/26**. Bộ kiểm EVM riêng phủ giữ chỗ 1 wei, sai điều khoản và hoàn khi hết hạn. |

Đo lô năm lượt cho thấy sự khác biệt giữa **chi phí giữ chỗ** và **chi phí chi trả**: gom năm lần xác minh legacy cỡ 8,5 triệu gas vào một giao dịch sẽ vượt trần, dù năm khoản chuyển cuối vẫn có thể nằm cùng giao dịch. Đây là lý do thiết kế tách hai thời điểm; khả năng trả 100 lượt với fixture không chứng minh mọi luồng 100 lượt với proof thật đã chạy.

### 6.2 HCFR v2: thử riêng phần kiểm bậc thấp

| Chỉ số | Mẫu FRI-only trên EDR Osaka |
| --- | --- |
| Proof | **1.189.320 byte** cho một đa thức không hằng có chu kỳ ngắn trên domain `2^24`; không có witness chi note. |
| Verifier | **6.944 / 6.916 byte** initcode/runtime. Header v2 khác v1 và NOXP; kiểm đúng thứ tự đủ 144/144 query. |
| Xác minh chia phần | Mở phiên **118.351 gas**; 48 giao dịch × 3 query, **10.221.347–10.242.712 gas/giao dịch**; tổng **490.876.558 gas**. |
| So với trần giao dịch | Chỉ calldata của mẫu nếu gom một giao dịch đã có sàn **47.454.270 gas**, vượt `2^24` theo EIP-7825. EIP-7623 tính sàn calldata; EIP-170 và EIP-3860 giới hạn kích thước code [[10]][eipcap]. |

Mẫu tham chiếu mất khoảng **0,5 giây Node / 2,2 giây Chromium 131** và cho cùng chuỗi byte. Đây không phải tốc độ tạo proof chi note. Riêng một codeword Fp⁸ lưu đầy đủ cần **1 GiB** trước Merkle và trace. `open` chưa xác nhận proof hoàn tất và verifier nghiên cứu không nối với escrow. Việc chia xác minh nhiều giao dịch không đổi yêu cầu **trả cả lô nguyên tử**.

<!-- page-break -->

## 7. Điều kiện phát hành và tái lập

Cổng phát hành mặc định từ chối: `build:pool`, `build:pool:256` và `pool:eth` không sinh hoặc tự bật pool chi note. NotBefore A chỉ bật qua `:legacy` cho **ETH thử**; hợp đồng kiểm cả chain ID cấu hình lẫn chain đang chạy thuộc dải lab 31337–31339. Không có profile được duyệt hay đường di trú note cũ sang verifier mới.

1. **Hoàn tất quan hệ chi và binding.** Ghim AIR cho quyền sở hữu, membership, nullifier, bảo toàn số wei, tiền dư và các điều khoản rút/hoàn. Nối lớp FRI đầu với trace, copy, composition, kiểm ngoài domain và DEEP; phân tích masking và entropy. Thiết kế lại note, cây, digest, miền và binding để không kế thừa mức an toàn của legacy.
2. **Có cận cho đúng hệ thống.** Chứng minh ≥256 bit cổ điển cho proof chi note và phân tích riêng mục tiêu lượng tử 128 bit. Nêu xác suất thành công và ngân sách đối thủ; xét knowledge soundness, transcript, commitment, nhiều mục tiêu và lựa chọn statement thích nghi. Cần rà soát độc lập trước khi mở khóa.
3. **Đo và kiểm luồng tiền.** Prover local với witness thật, kiểm độc lập proof–verifier–bytecode đã pin, test tiền thử nạp, rút ngay, giữ chỗ, chi nguyên tử và hoàn note, kiểm phá binding và replay. Không trừ tiền hoặc đánh dấu đã chi trước khi toàn bộ phiên xác minh hợp lệ và điều kiện hiện hành đã được kiểm lại. Không nới trần EVM để làm mẫu chạy.

### 7.1 Tái lập tại máy

Từ gốc repo, với Node.js ≥22.13 và Git. Nhóm đầu chạy test trạng thái, FRI-only và bảng tham số, không dùng RPC ngoài:

```sh
npm --prefix hcmtrail-native ci --ignore-scripts
npm --prefix hcmtrail-native run test:pool
npm --prefix hcmtrail-native run test:pool:256
npm --prefix hcmtrail-native run report:pool:256
```

Để tạo proof chi note thật cho **lab**, cài Rust 1.88.0 có target WASM rồi build bản explicit legacy. Mỗi proof có thể mất vài phút; byte và gas có thể đổi giữa các lần do witness/ngẫu nhiên và máy chạy.

```sh
rustup toolchain install 1.88.0 --profile minimal --target wasm32-unknown-unknown
RUSTC="$(rustup which --toolchain 1.88.0 rustc)" \
  npm --prefix hcmtrail-native run build:pool:legacy:wasm
npm --prefix hcmtrail-native run test:pool:fresh
```

Không đưa opening thật vào test. Xem [runbook ETH Pool](ETH-POOL.md) để chạy UI, [hồ sơ 256/QROM](ETH-POOL-STARK256.md) để đối chiếu tham số và số đo.

<!-- page-break -->

## Tài liệu tham khảo

1. Ben-Sasson et al. [*Zerocash: Decentralized Anonymous Payments from Bitcoin*][zerocash]. 2014. Mô hình note và nullifier.
2. Ben-Sasson et al. [*Scalable, Transparent, and Post-Quantum Secure Computational Integrity*][stark]. 2018.
3. NON-OS. [*12. Soundness*][upstream]. Phân tích NotBefore tại revision prover `a47d23ae969e…`.
4. Block et al. [*Fiat–Shamir Security of FRI and Related SNARKs*][fri]. 2023.
5. Block và Tiwari. [*On the Concrete Security of Non-interactive FRI*][concrete]. 2024.
6. Chiesa, Manohar và Spooner. [*Succinct Arguments in the Quantum Random Oracle Model*][qrom]. TCC 2019, Theorem 8.6 của bản mở rộng.
7. Brassard, Høyer và Tapp. [*Quantum Algorithm for the Collision Problem*][bht]. 1997.
8. NIST. [*Call for Additional Digital Signature Schemes*][nist]. 2022, tiêu chí các category.
9. Saarinen và Aumasson. [RFC 7693][blake]; Ethereum [EIP-152][blakepre]. BLAKE2b và precompile.
10. Ethereum. [EIP-7825][eipcap], [EIP-7623][calldata], [EIP-170][codecap], [EIP-3860][initcap].

### Mã nguồn và thông số đối chiếu

| Thành phần | Nguồn trong `hcmtrail-native/` |
| --- | --- |
| Giao thức ETH | `contracts/ethereum/EthShieldedPool.sol`, `pool/protocol.mjs`; các test `test/eth-pool*.test.mjs`. |
| Prover/verifier legacy | [NON-OS/STARKs][prover] (AGPL-3.0-or-later) và [L1-Shield][verifier] (MIT), ghim theo [notice của vendor](../contracts/vendor/nonos/NOTICE.md). |
| Thử nghiệm v2 | `contracts/research/stark256/`, `pool/stark256-profile.mjs`, `test/stark256.test.mjs`; solc 0.8.24, Paris, viaIR, optimizer 200, không metadata hash; EDR Osaka. |
| Khóa phát hành | `pool/release-policy.mjs`; mặc định `approvedSpendProfile = null`. |

[zerocash]: https://eprint.iacr.org/2014/349
[stark]: https://eprint.iacr.org/2018/046
[upstream]: https://github.com/NON-OS/STARKs/blob/a47d23ae969e23b5f841e30b49a1d483a80a6b02/docs/12-soundness.md
[fri]: https://eprint.iacr.org/2023/1071
[concrete]: https://eprint.iacr.org/2024/1161
[qrom]: https://eprint.iacr.org/2019/834
[bht]: https://arxiv.org/abs/quant-ph/9705002
[nist]: https://csrc.nist.gov/csrc/media/Projects/pqc-dig-sig/documents/call-for-proposals-dig-sig-sept-2022.pdf
[blake]: https://www.rfc-editor.org/rfc/rfc7693
[blakepre]: https://eips.ethereum.org/EIPS/eip-152
[eipcap]: https://eips.ethereum.org/EIPS/eip-7825
[calldata]: https://eips.ethereum.org/EIPS/eip-7623
[codecap]: https://eips.ethereum.org/EIPS/eip-170
[initcap]: https://eips.ethereum.org/EIPS/eip-3860
[prover]: https://github.com/NON-OS/STARKs/tree/a47d23ae969e23b5f841e30b49a1d483a80a6b02
[verifier]: https://github.com/NON-OS/L1-Shield/tree/9d17ad969812ed953143e5d832816a3e20dc7834
