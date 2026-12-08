# `circuit/` — proof system hậu lượng tử (Rust, không phụ thuộc gì)

Mã nguồn cho zk-STARK của pool note ETH. **Không có dependency ngoài**: `crates.io` không
truy cập được trong sandbox build, và một hệ chứng minh không dựng lại được từ toolchain trần
là hệ chứng minh không ai audit được. Mọi primitive viết từ đặc tả, kèm known-answer test.

## Build & test

```bash
# rustc 1.88.0 (6b00bc388 2025-06-23) + std wasm32-unknown-unknown
export PATH=$HOME/.local/rust188/sysroot/bin:$PATH

cargo test --offline          # 63 test
cargo run --offline --release --bin kat     # KAT + bảng soundness + số đo FRI
cargo build --offline --release --target wasm32-unknown-unknown --lib   # cho prover trên browser
```

Số đo phải chạy `--release`; bản debug chậm hơn khoảng 8–10 lần và không dùng để báo cáo.

## Module

| File | Nội dung | Kiểm bằng |
|---|---|---|
| `src/blake2b512.rs` | BLAKE2b-512 (RFC 7693), streaming, domain tag 1 byte | KAT `"abc"`, chuỗi rỗng, biên 127/128/129 byte, streaming = one-shot |
| `src/field.rs` | Goldilocks p = 2^64−2^32+1, Fp2 = Fp[x]/(x²−7) | 10.000 phép nhân so với `u128 % p`; 7 là non-residue; nghịch đảo; Fp2 là trường |
| `src/fp8.rs` | tháp Fp ⊂ Fp2 ⊂ Fp4 ⊂ Fp8 = Fp4[z]/(z²−y), U = 2+3x | U và y là non-square (kiểm bằng luỹ thừa (pᵏ−1)/2); tiên đề trường; liên hợp × norm; nghịch đảo luỹ đẳng; serialize 64 byte, từ chối limb ≥ p |
| `src/fri.rs` | FRI trên Fp8, cam kết Merkle BLAKE2b-512, tầng cuối là hằng số | 20 test: honest verify ở n=64/512, bắt degree vượt, sửa lá / sibling / index / hằng số cuối, bỏ truy vấn, 0 truy vấn, replay shape, sai label, ω bậc 2^32 |
| `src/batch.rs` | mở khoá Merkle gộp: mỗi vị trí và mỗi sibling gửi một lần, encoding chuẩn (thừa/thiếu node bị từ chối) | 8 test: root khớp `fri::Commitment`, mọi vị trí đơn, 4 tập gộp, trùng lặp, sửa value/sibling/root, node thừa, cây 1 lá |
| `src/merkle.rs` | cây nhị phân depth 32, frontier, path + verify | mọi lá verify được, sai dữ liệu/sai index/sửa sibling bị từ chối |
| `src/transcript.rs` | Fiat–Shamir trên BLAKE2b-512, rejection sampling | cùng label ⇒ cùng challenge, khác label ⇒ khác, index đúng khoảng |
| `src/lib.rs` | `PROTOCOL_LABEL`, `ReleaseGate` | bảng bit ở `kat` |
| `src/bin/kat.rs` | KAT + bảng soundness + **số đo FRI thật** | — |

## Tháp trường (đã kiểm, không phải giả định)

```
Fp  = Goldilocks, p = 2^64 − 2^32 + 1
Fp2 = Fp[x]/(x² − 7)             7 là non-square
Fp4 = Fp2[y]/(y² − (2 + 3x))     U = 2+3x là non-square trong Fp2
Fp8 = Fp4[z]/(z² − y)            y là non-square trong Fp4
```

`y² = U` và `z² = y` được kiểm trong `fp8::tests::z_squared_is_the_declared_nonresidue`. Chọn
sai non-residue không làm test "trường có nghịch đảo" fail ngay — nó tạo ước của 0, và cái
fail là test tiên đề trường sau vài nghìn mẫu. Lần đầu chọn `1 + x` và nó **là** số chính
phương trong Fp2; đây là lý do test non-square tồn tại.

Nghiệm đơn vị: p − 1 = 2^32 · 3 · 5 · 17 · 257 · 65537, nên ω bậc 2^32 nằm ngay trong trường
cơ sở, domain FRI tới 2^32 không cần mở rộng. Hằng số đã ghim:

```
ROOT_OF_UNITY_2_32 = 1753635133440165772      (kiểm: w^(2^31) = −1, w^(2^32) = 1)
```

## Thiết kế FRI (mốc 2)

- Blowup 2³, degree cam kết d = n/8; mỗi vòng gấp `g + β·h` với
  `g(ωⁱ) = (f[i]+f[i+n/2])/2`, `h(ωⁱ) = (f[i]−f[i+n/2])/(2ωⁱ)`.
- Gấp cho tới khi domain còn **8 phần tử = blowup**, đúng điểm mà cận bậc còn **1**. Vì vậy
  tầng cuối **phải là hằng số**, và prover chỉ gửi một Fp8. Đây là chỗ bắt lỗi degree: một
  word bậc 20 gấp xuống vẫn "honest" ở mọi vòng (gấp là phép tuyến tính), và 8 giá trị bất kỳ
  đều nội suy được thành đa thức — bản nháp đầu gửi 8 hệ số nên **chấp nhận** degree 20.
- Truy vấn mở cả hai nửa ở mọi vòng, tự tính lại phép gấp, mang giá trị xuống các vòng, so với
  hằng số cuối. Index kỳ vọng ở mỗi vòng do verifier tự suy ra, không nhận từ prover.
- Transcript: shape → (root, β) từng vòng → hằng số cuối → vị trí truy vấn. Verifier phải
  replay **đúng thứ tự đó trong một lượt**; hút root mà bỏ β ở giữa sẽ ra transcript khác.

## Số đo thật (release, máy sandbox, 86 truy vấn, BLAKE2b-512 64 byte/digest)

| n | degree | vòng | per-query | **batched** | prove | verify |
|---|---|---|---|---|---|---|
| 512 | 64 | 6 | 496.560 B | **55.840 B** | 2,1 ms | 4,0 ms |
| 1.024 | 128 | 7 | 617.720 B | **89.776 B** | 4,3 ms | 4,9 ms |
| 2.048 | 256 | 8 | 749.888 B | **132.832 B** | 9,1 ms | 5,9 ms |
| 4.096 | 512 | 9 | 893.064 B | **181.120 B** | 19,3 ms | 7,0 ms |
| 16.384 | 2.048 | 11 | 1.212.440 B | **330.448 B** | — | — |
| 65.536 | 8.192 | 13 | 1.575.848 B | **508.400 B** | — | — |
| 262.144 | 32.768 | 15 | 1.983.288 B | **748.688 B** | — | — |

"batched" là số đo bằng `src/batch.rs` (module đã implement và test), không phải ước lượng:
mỗi vòng dựng cây trên codeword, mở hợp các vị trí mà 86 truy vấn chạm tới, mỗi node gửi một
lần. **Verifier FRI hiện vẫn dùng layout per-query** — nối `batch` vào `prove`/`verify` là việc
kế tiếp, và khi đó con số 508 KB mới là kích thước thật của proof.

Các dòng từ 16.384 trở lên đo bằng word hằng (degree 0): kích thước proof chỉ phụ thuộc shape,
không phụ thuộc đa thức, nên đây là số đo hợp lệ cho shape đó, không phải ngoại suy.

**Kết luận audit quan trọng nhất của mốc này:** ước lượng cũ "~420 KB" là **sai**; ở trace
2^16, FRI-512 với 86 truy vấn là **1,58 MB** ở layout per-query và **508 KB** khi gộp opening
(đo, không suy ra). Nghĩa là:

- 94 KB proof của verifier vendored tốn 4,0–4,1 M gas ⇒ ~43 gas/byte. 1,58 MB ⇒ **~68 M gas**
  (quá block limit); 508 KB ⇒ **~22 M gas** — vừa block limit nhưng vẫn **5× ngân sách 4 M**
  của thiết kế hiện tại. Kết luận: profile này **không verify được trên L1**.
- Ba đường còn lại, phải chọn có ý thức: (a) digest 32 byte ⇒ ~254 KB, ~11 M gas, kèm ghi chú
  trần va chạm lượng tử 128 bit; (b) verify off-chain/L2 rồi checkpoint root lên L1; (c) đệ quy
  (verify FRI trong một STARK khác). Mốc 4 không được bắt đầu trước khi chọn xong.

## Bảng soundness (in bởi `kat`)

| Truy vấn | Rate | Trường | Cổ điển | Lượng tử | Kết luận |
|---|---|---|---|---|---|
| 19 | 1/8 | 64 bit | 57 | 28 | ❌ như hiện tại |
| 19 | 1/8 | 512 bit | 57 | 28 | ❌ trường to không cứu được số truy vấn |
| 86 | 1/8 | 512 bit | 258 | 129 | ✅ profile mục tiêu |
| 86 | 1/8 | 256 bit | 256 | 128 | ✅ mức tối thiểu |

`MIN_QUERIES = 86` được **thực thi trong code**: `prove` và `verify` đều trả `TooFewQueries`
dưới ngưỡng. Bản nháp đầu không có kiểm tra này, nên một proof với 0 truy vấn được chấp nhận
— mọi vòng lặp rỗng, mọi assert đúng. Đó là lỗi soundness thật, không phải lý thuyết.

## Lỗi tìm thấy trong chính mốc này (ghi lại để không tái diễn)

| Lỗi | Triệu chứng | Sửa |
|---|---|---|
| `Fp8::inverse` bỏ liên hợp | `a·a⁻¹ ≠ 1`; FRI fail gián tiếp | `c1: c1.neg().mul(n)` — dấu trừ trên phần z là toàn bộ định danh |
| Tầng cuối gửi 8 hệ số | degree 20 lọt qua | bắt buộc tầng cuối là hằng số, gửi 1 Fp8 |
| Replay transcript thiếu β | proof honest bị `QueryMismatch` | replay một lượt: root → β → … → hằng số cuối |
| 0 truy vấn được chấp nhận | proof rỗng verify OK | `MIN_QUERIES` chặn ở cả `prove` và `verify` |
| Vị trí cuối `start >> rounds` | sai vị trí trong domain cuối | giữ index đã rút gọn qua từng vòng |
| `1usize << 32` trong `omega_of_order` | wasm32 không build (`arithmetic_overflow`) | so sánh trong `u64` |
| ω dựng lại trong vòng lặp truy vấn | verify chậm, on-chain sẽ thảm hoạ | một ω mỗi vòng, tính trước |

## Việc tiếp theo

Xem `docs/PQ-PROFILE.md` §6. Thứ tự: AIR cho quan hệ rút note (không cần Poseidon: cam kết
bằng BLAKE2b trong mạch) → dedupe opening để đo lại kích thước → quyết định on-chain hay L2 →
verifier Solidity → ML-KEM/ML-DSA/LMS.

## Cảnh báo

Chưa có gì ở đây được tuyên bố an toàn. Chưa có AIR, chưa có proof cho giao dịch thật, chưa có
verifier Solidity. Đây là primitive + FRI đã kiểm bằng test, không phải hệ thống dùng được.
