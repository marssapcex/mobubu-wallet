# `circuit/` — proof system hậu lượng tử (Rust, không phụ thuộc gì)

Mã nguồn cho zk-STARK của pool note ETH. **Không có dependency ngoài**: `crates.io` không
truy cập được trong sandbox build, và một hệ chứng minh không dựng lại được từ toolchain trần
là hệ chứng minh không ai audit được. Mọi primitive viết từ đặc tả, kèm known-answer test.

## Build & test

```bash
# rustc 1.88.0 (6b00bc388 2025-06-23) + std wasm32-unknown-unknown
export PATH=$HOME/.local/rust188/sysroot/bin:$PATH

cargo test --offline          # 73 test
cargo run --offline --release --bin kat     # KAT + bảng soundness + số đo FRI
cargo build --offline --release --target wasm32-unknown-unknown --lib   # cho prover trên browser
```

Số đo phải chạy `--release`; bản debug chậm hơn khoảng 8–10 lần và không dùng để báo cáo.

## Module

| File | Nội dung | Kiểm bằng |
|---|---|---|
| `src/blake2b512.rs` | BLAKE2b-512 (RFC 7693), streaming, **tách miền bằng `personal` 16 byte** thay vì prefix, **xoá state khi drop** | KAT `"abc"`, rỗng, 127/128/129 byte (đối chiếu `hashlib`), 5 vector personalization đối chiếu `hashlib.blake2b(person=)`, 256 tag khác nhau, drop wipe | KAT `"abc"`, chuỗi rỗng, biên 127/128/129 byte, streaming = one-shot |
| `src/field.rs` | Goldilocks p = 2^64−2^32+1, Fp2 = Fp[x]/(x²−7) | 10.000 phép nhân so với `u128 % p`; 7 là non-residue; nghịch đảo; Fp2 là trường |
| `src/fp8.rs` | tháp Fp ⊂ Fp2 ⊂ Fp4 ⊂ Fp8 = Fp4[z]/(z²−y), U = 2+3x | U và y là non-square (kiểm bằng luỹ thừa (pᵏ−1)/2); tiên đề trường; liên hợp × norm; nghịch đảo luỹ đẳng; serialize 64 byte, từ chối limb ≥ p |
| `src/fri.rs` | FRI trên Fp8, cam kết Merkle BLAKE2b-512, tầng cuối hằng số, **tham số hoá blowup/truy vấn/grinding + proof-of-work** | 20 test: honest verify ở n=64/512, bắt degree vượt, sửa lá / sibling / index / hằng số cuối, bỏ truy vấn, 0 truy vấn, replay shape, sai label, ω bậc 2^32 |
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


## Giá trị KAT hiện tại (in bởi `kat`)

```
protocol label    : hcmtrail/pq-stark/v0.2-cnsa2
blake2b512("abc") : ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d1
                    7d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923
blake2b512("")    : 786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419
                    d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce
merkle root (4)   : b3b54218e06315b34ec1f2bf977e776e90f3e06ec432fbb03729170a9d4bf286
                    ca5afe64641659acab9deb550243bdf569a21217950bee5b16139b699c27be31
ROOT_OF_UNITY_2_32: 1753635133440165772
```

Hash có tag **không** phải `blake2b512(tag ‖ data)`. Tag nằm trong `personal` của parameter
block: `personal = "hcmtrail-pq-v02" (15 byte) ‖ tag`. Vì vậy `hash_tagged(0x00, b"x")` không
bằng `blake2b512` của *bất kỳ* chuỗi nào, kể cả `b"\x00x"` — `tagged_is_not_a_prefix` khoá đúng
điều đó. Cách cũ (ghép byte tag vào đầu message) chỉ tách miền chừng nào không call site nào băm
dữ liệu thô bắt đầu bằng byte trùng tag; `personal` biến nó thành *hàm khác*, không phải *input
khác*.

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

## Số đo thật (release, BLAKE2b-512 64 byte/digest)

Profile đang dùng: **blowup 2^5, 48 truy vấn, 18 bit grinding ⇒ 258/129 bit**. Bảng dưới là các
tổ hợp đã đo ở trace 2^16 (word hằng: kích thước chỉ phụ thuộc shape), `batched` là layout gộp
trong `src/batch.rs`:

| blowup | queries | grind | bit | vòng | per-query | **batched** | prove | verify |
|---|---|---|---|---|---|---|---|---|
| 2^3 | 86 | 0 | 258/129 | 13 | 1.575.868 B | 516.196 B | 366 ms | 8,7 ms |
| 2^3 | 80 | 18 | 258/129 | 13 | 1.465.996 B | 478.836 B | 369 ms | 8,6 ms |
| 2^4 | 64 | 0 | 256/128 | 12 | 1.131.972 B | 410.036 B | 354 ms | 6,3 ms |
| 2^4 | 60 | 18 | 258/129 | 12 | 1.061.284 B | 391.140 B | 594 ms | 5,8 ms |
| 2^5 | 52 | 0 | 260/130 | 11 | 879.900 B | 349.956 B | 355 ms | 4,8 ms |
| **2^5** | **48** | **18** | **258/129** | **11** | 812.284 B | **333.380 B** | 384 ms | **4,6 ms** |
| 2^3 | 43 | 0 | 129/64 | 13 | 788.452 B | 314.156 B | 360 ms | 4,4 ms |

Profile cũ (2^3/86/0) ⇒ 516 KB; profile chọn (2^5/48/18) ⇒ **333 KB, nhỏ hơn 35% với cùng mức
soundness**, và verify nhanh hơn vì ít hơn 2 vòng gấp. Giá phải trả nằm ở prover: LDE gấp 32 lần
degree thay vì 8 lần.

Theo domain (profile 2^5/48/18): 512 → 42.052 B · 4.096 → 128.276 B · 16.384 → 215.460 B ·
**65.536 → 333.380 B**.

**Kết luận audit quan trọng nhất của mốc này:** ước lượng cũ "~420 KB" là **sai**; số đo ở
trace 2^16 là 1,58 MB (per-query), 503 KB (gộp, profile cũ), **333 KB** (gộp, profile mới). Nghĩa
là:

- Calldata một mình: 333 KB × 16 gas/byte ≈ **5,3 M gas**, đã vượt ngân sách 4 M của thiết kế;
  cộng phép nhân Fp8 và băm (dù BLAKE2F precompile rẻ) thì ước 7–8 M. Benchmark công khai cho
  raw STARK trên L1 là 2,5–5 M gas cho **40–200 KB**, nên 333 KB là quá cỡ.
- Ba đường, phải chọn có ý thức: (a) digest 32 byte ⇒ ~170 KB, ~2,7 M calldata + băm, kèm ghi
  chú trần va chạm lượng tử 128 bit; (b) verify off-chain/L2 rồi checkpoint root lên L1 (đúng
  cách StarkNet/SHARP làm); (c) wrap sang Groth16/PLONK — nhưng **pairing bị loại** trong hồ sơ
  này, nên (c) không dùng được. Mốc 4 bị chặn tới khi chọn (a) hoặc (b).
- Yêu cầu cho verifier Solidity khi làm: **không nghịch đảo Fp8 mỗi bước** — dùng ω^{-i} cộng
  dồn (`ω^{-(i+1)} = ω^{-i}·ω^{-1}`), nếu không gas nổ vì 48×11 phép luỹ thừa.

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

## Tham khảo đã đọc, và đã đổi gì theo

| Nguồn | Nói gì | Đã áp dụng |
|---|---|---|
| `winter-air::ProofOptions` (docs.rs) | soundness = `num_queries × log2(blowup) + grinding`; blowup 4–256; grinding ≤ 32; "tăng blowup có thể giảm số truy vấn sao cho proof **nhỏ hơn**" | công thức bit trong `ReleaseGate::fri_bits(.., grinding, ..)`; `Params` với blowup 2^1..2^8, grinding ≤ 32 |
| ethSTARK (`starkware-libs/ethSTARK`) | 92 truy vấn + 18 bit PoW + log_n_cosets 4 ⇒ 128 bit provable | chọn 18 bit grinding, và **đo** cả 6 tổ hợp blowup×query |
| StarkWare (PoW witness) | nonce 64-bit hash sau toàn bộ commitment, đếm số 0 đầu | `TAG_FRI_GRIND = 0x22`, `grind()`, verifier kiểm lại trước khi rút truy vấn |
| StarkNet / SHARP, các bài benchmark 2026 | raw STARK verify trên L1 = 2,5–5 M gas cho proof 40–200 KB; production phải aggregate hoặc wrap Groth16 | xác nhận kết luận §5b: 333 KB **không** lọt ngân sách 4 M, phải L2/aggregation |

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
| `ReleaseGate::fri_bits` bỏ số hạng grinding | cổng từ chối chính profile vừa đạt chuẩn (240 < 256) | thêm tham số `grinding_bits`; test khoá cả hai chiều |
| Tách miền bằng `tag ‖ data` | `hash_tagged(0, b"x")` **chính là** `blake2b512(b"\x00x")`; chỉ an toàn nhờ không call site nào băm dữ liệu thô | chuyển sang `personal` 16 byte, `tagged_is_not_a_prefix` khoá lại |
| State băm không được xoá | nullifier/secret còn trên stack sau khi drop | `Drop` wipe `h`/`buf`/counter (volatile write + fence), `compress` wipe `m`/`v` |
| Comment sai thuật ngữ | "no Merkle–Damgård", "no structure with SHA-2" | sửa: HAIFA (counter + cờ `last`), IV trùng IV SHA-512, BLAKE3 cùng họ thiết kế và *đang* nằm trong HashSmash |
| `MIN_QUERIES`/`BLOWUP_LOG2` là hằng số toàn cục | không thể đo tổ hợp tham số, không thể chứng minh "blowup to ⇒ proof nhỏ" | `Params` đi cùng proof, ghim vào `fri/shape`, `verify` kiểm khoảng hợp lệ |

## Đối chiếu với Solidity

`contracts/research/stark256/Fp8Tower.sol` là bản Solidity của đúng tháp này, và
`audit/solidity/Fp8Tower.t.sol` ghim **cùng limb** với `fp8::tests::pinned_limbs_match_solidity_and_python`
(Rust) cùng một implementation Python độc lập. Ba bên lệch một limb là test đỏ.

## Việc tiếp theo

Xem `docs/PQ-PROFILE.md` §6. Thứ tự: AIR cho quan hệ rút note (không cần Poseidon: cam kết
bằng BLAKE2b trong mạch) → dedupe opening để đo lại kích thước → quyết định on-chain hay L2 →
verifier Solidity → ML-KEM/ML-DSA/LMS.

## Cảnh báo

Chưa có gì ở đây được tuyên bố an toàn. Chưa có AIR, chưa có proof cho giao dịch thật, chưa có
verifier Solidity. Đây là primitive + FRI đã kiểm bằng test, không phải hệ thống dùng được.
