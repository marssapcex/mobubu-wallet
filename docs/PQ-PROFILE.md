# Hồ sơ hậu lượng tử — chọn công nghệ, và cái gì bị loại

Tài liệu này là bản ghi quyết định. Mọi thứ trong `circuit/` phải khớp với bảng ở đây; đổi
bảng thì đổi version trong `PROTOCOL_LABEL`.

## 1. Nguyên tắc

1. Bí mật và tính không-thể-giả-mạo chỉ dựa trên **hash** và **lattice đã chuẩn hoá**
   (FIPS 203/204). Không đường cong, không pairing, không trusted setup.
2. Không có "hybrid cho chắc": profile CNSA 2.0 không dùng hybrid X25519+ML-KEM, và hybrid
   làm tăng bề mặt lỗi cài đặt — thứ giết hệ thống nhiều hơn toán học bị phá.
3. Mọi tham số là hợp đồng: đổi hash, đổi trường, đổi số truy vấn ⇒ đổi `PROTOCOL_LABEL`,
   đổi vector, đổi ghim trong Solidity, đo lại gas.

## 2. Ánh xạ CNSA 2.0 → dự án này

| Chức năng | CNSA 2.0 quy định | Ở đây | Trạng thái |
|---|---|---|---|
| Trao đổi khoá client ↔ relayer | ML-KEM-1024 | ML-KEM-1024, không hybrid | mốc 5 |
| Chữ ký đa dụng (manifest phát hành, auth relayer) | ML-DSA-87 | ML-DSA-87 | mốc 5 |
| Chữ ký firmware / root of trust | LMS hoặc XMSS (SP 800-208), ưu tiên LMS SHA-256/192 | LMS SHA-256/192 ký manifest + ghim codehash | mốc 5 |
| Hash dùng chung | SHA-384 hoặc SHA-512 | **BLAKE2b-512** (lý do ở §3) | ✅ primitive xong |
| Mã hoá đối xứng | AES-256-GCM | AES-256-GCM cho note at-rest | mốc 4 |
| Sinh số ngẫu nhiên | CSPRNG theo SP 800-90A | CSPRNG của nền tảng, không `Math.random` | mốc 4 |
| Hệ chứng minh zk | **CNSA 2.0 không có mục nào** | FRI transparent trên Fp8, cam kết BLAKE2b-512 | ✅ FRI chạy được (mốc 2), AIR còn ở mốc 3 |

Điểm phải nói rõ: FAQ của NSA liệt kê *distributed ledgers, PIR, PSI, IBE, ABE, HE, group
signature, ring signature, threshold signature* là **chưa có giải pháp được duyệt**. Nghĩa là
một zk-STARK cho mixer **không thể** tự nhận "CNSA 2.0 compliant" — CNSA không phủ nó. Ta chỉ
được phép nói: các primitive *bên trong* tuân theo CNSA 2.0, còn bản thân proof system là lựa
chọn kỹ thuật của dự án, phải tự phân tích soundness và phải audit độc lập.

## 3. Vì sao BLAKE2b-512

- Đầu ra 512 bit ⇒ kháng va chạm 2^256: đúng trần của mọi hash tiêu chuẩn, không có hash nào
  vượt (Skein-1024 có 1024 bit nhưng không chuẩn hoá, ít phân tích, ít triển khai).
- Không nối theo Merkle–Damgård ⇒ không length-extension như SHA-512.
- Grover chỉ cho √: preimage lượng tử vẫn 256 bit; tìm va chạm lượng tử (BHT) ~2^170 cho digest
  512 bit, cao hơn mục tiêu 128 bit.
- Không nằm trong danh sách HashSmash, và không cùng họ cấu trúc với SHA-2/SHA-3 nên một cú
  phá ở họ kia không lan sang.
- SHA3-512/Keccak-512 ngang số bit; chọn BLAKE2b vì tốc độ và vì transcript của ta chạy hàng
  trăm nghìn lần trong prover.

## 4. Cái gì bị loại, và vì sao

| Bị loại | Lý do |
|---|---|
| P-256, X25519, Ed25519 | đường cong 256-bit: CNSA 1.0 đã bỏ, khuyến cáo 2026 đọc như dấu hiệu yếu hơn nhiều so với tưởng; tấn công được cho là cổ điển, không cần lượng tử |
| secp256k1 (chữ ký Ethereum) | cùng nhóm 256-bit; con số "~85 bit" đang lưu hành là ước đoán, nhưng không có lý do bám vào |
| BN254, BLS12-381 | pairing: Shor phá thẳng; ngoài ra BN254 ước ~78–110 bit, BLS12-381 ~117–120 bit cổ điển |
| Groth16, PLONK+KZG | pairing + trusted setup; cả hai đều không hậu lượng tử |
| Poseidon làm transcript / hash ngoài mạch | hash trẻ nhất trong hệ, tham số đặt theo kinh nghiệm, tấn công đại số trên bản rút gọn đang hoạt động |
| SHA-256 một mình | kháng va chạm 128 bit cổ điển, ~85 bit lượng tử — dưới ngưỡng phát hành |
| Trường 64-bit (Goldilocks trần) | trần lượng tử ≈ 32 bit; FRI không bao giờ đạt 128 bit lượng tử dù tăng truy vấn |
| QKD | NSA không khuyến nghị cho hệ thống an ninh; không giải quyết xác thực |
| Hybrid X25519+ML-KEM | profile CNSA 2.0 không có; thêm phức tạp, thêm lỗi cài đặt |

Goldilocks **vẫn dùng**, nhưng chỉ làm trường cơ sở của tháp mở rộng, không phải trường của
tuyên bố bảo mật.

## 5. Tham số mục tiêu

| Thành phần | Giá trị | Ghi chú |
|---|---|---|
| Trường | Fp8 = Goldilocks^8 (512 bit) | Fp4 (256 bit) là mức tối thiểu; Fp8 để dư |
| Rate FRI | 1/8 | 3 bit mỗi truy vấn |
| Số truy vấn | **86** | 86 × 3 = 258 bit cổ điển ⇒ 129 bit lượng tử |
| Hash | BLAKE2b-512, domain tag 1 byte | leaf 0x00, node 0x01, empty 0x02, transcript 0x10 |
| Độ sâu cây | 32 | 2^32 note, khớp cây Solidity hiện tại |
| Kích thước proof | **đo được, xem §5b** | ước lượng cũ 420 KB đã bị số đo bác bỏ |

### 5b. Số đo FRI thật (mốc 2)

`cargo run --release --bin kat` in ra bảng này; đơn vị byte, digest 64 byte, 86 truy vấn:

| n | degree | vòng | per-query | batched (đo) |
|---|---|---|---|---|
| 512 | 64 | 6 | 496.560 | 55.840 |
| 4.096 | 512 | 9 | 893.064 | 181.120 |
| 16.384 | 2.048 | 11 | 1.212.440 | 330.448 |
| **65.536** | 8.192 | 13 | **1.575.848** | **508.400** |
| 262.144 | 32.768 | 15 | 1.983.288 | 748.688 |

"batched" đo bằng `circuit/src/batch.rs` (mở khoá gộp, đã implement + 8 test). Verifier FRI
chưa nối sang layout đó; khi nối, 508 KB là kích thước proof thật ở trace 2^16.

Ước lượng "~420 KB, ~7–8 M gas" ở bảng trên là **sai** và giờ đã có số thay thế:

- 1,58 MB ở trace 2^16; gộp opening còn 508 KB (32%) — vẫn 4× mục tiêu 128 KB.
- Neo gas duy nhất ta có là verifier vendored: 94 KB ⇒ 4,0–4,1 M gas, khoảng 43 gas/byte
  (chủ yếu calldata). Tuyến tính: 1,58 MB ⇒ **~68 M gas** (quá block limit 30 M), 508 KB ⇒
  **~22 M gas** — vừa block limit nhưng vẫn **5× ngân sách 4 M** của thiết kế hiện tại.
- Vì vậy **mốc 4 (verify on-chain L1) không thể bắt đầu** trước khi chọn một trong ba:
  (a) digest 32 byte ⇒ ~254 KB (~11 M gas) và ghi rõ trần va chạm lượng tử 128 bit;
  (b) verify off-chain/L2, chỉ checkpoint root lên L1; (c) đệ quy FRI trong một STARK khác.

Con số này là kết quả audit, không phải thất bại cần che: một hệ chứng minh không lắp được vào
ngân sách gas thì phải biết trước khi viết verifier Solidity, không phải sau.

## 6. Lộ trình (dài hạn, mỗi mốc có tiêu chí nghiệm thu)

| Mốc | Nội dung | Nghiệm thu |
|---|---|---|
| **1** | Primitive: BLAKE2b-512, Goldilocks + Fp2, Merkle 32, transcript | ✅ `cargo test` 22/22, KAT RFC 7693 khớp |
| **2** | Fp4/Fp8; mở khoá Merkle gộp; FRI 86 truy vấn với cam kết BLAKE2b-512, tầng cuối hằng số, transcript đầy đủ; **bỏ Poseidon khỏi đường tới hạn** | ✅ `cargo test` 63/63; honest proof verify ở n=64 và n=512; degree 20, lá/sibling/index bị sửa, 0 truy vấn, replay shape đều bị từ chối; wasm32 build |
| 3 | AIR cho quan hệ rút note (BLAKE2b trong mạch), dedupe opening, quyết định L1 vs L2 | proof cho một lần rút thật; kích thước sau dedupe; quyết định được ghi vào §5b |
| 4 | Verifier Solidity `Fp8Fri.sol` + `NativeStark256.sol` + note client (AES-256-GCM) | proof thật verify on-chain trên devnet |
| 5 | ML-KEM-1024, ML-DSA-87, LMS cho manifest; bỏ mọi đường cong khỏi luồng mới | KAT cho từng thuật toán, không còn ECDSA/X25519 trong code mới |
| 6 | Đo gas, ghim toàn bộ hash, viết báo cáo soundness | số đo trên CI, không phải ước lượng |

## 7. Điều không được tuyên bố

- Không được nói "an toàn hậu lượng tử" khi chưa có mốc 3 + audit độc lập.
- Không được nói "CNSA 2.0 compliant" cho proof system — CNSA không phủ zk proof.
- Không được dùng số ước lượng ở §5 như số đo — §5b là chỗ duy nhất có số đo.
- Không được nói "verify on-chain được" khi chưa có verifier và chưa có số gas; hiện tại chính
  số đo kích thước cho thấy profile 512-bit/86 truy vấn không lắp vào ngân sách L1 (§5b).
