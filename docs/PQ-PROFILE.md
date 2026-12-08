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
- Không bị length-extension, nhưng **không phải vì "không nối theo Merkle–Damgård"**: BLAKE2 vẫn
  lặp hàm nén trên chaining value; khác biệt là bộ đếm byte 128-bit và cờ khối cuối (kiểu HAIFA).
  Chính cờ `last` làm length-extension không áp dụng được.
- Grover chỉ cho √: preimage lượng tử vẫn 256 bit; tìm va chạm lượng tử (BHT) ~2^170 cho digest
  512 bit, cao hơn mục tiêu 128 bit.
- Không nằm trong danh sách HashSmash. Nhưng đừng nói "không cùng họ cấu trúc với SHA-2": **IV
  của BLAKE2b chính là IV của SHA-512**, chỉ hàm nén khác (ARX kiểu ChaCha). Và BLAKE3 — cùng gốc
  thiết kế với BLAKE2 — lại *nằm* trong danh sách đó. Điều đúng: chưa có tấn công nào trên hàm
  nén đầy đủ của BLAKE2b, và không tấn công SHA-2 nào chuyển sang được.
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
| Blowup (rate) | **2^5 (1/32)** | 5 bit mỗi truy vấn; đổi từ 1/8 sau khi đo §5b |
| Số truy vấn | **48** | 48 × 5 = 240 |
| Grinding (PoW) | **18 bit** | 240 + 18 = 258 bit cổ điển ⇒ 129 bit lượng tử |
| Hash | BLAKE2b-512, tách miền bằng **`personal` 16 byte** = `hcmtrail-pq-v02` + tag | leaf 0x00, node 0x01, empty 0x02, transcript 0x10, digest 0x11, FRI leaf 0x20, FRI node 0x21, grind 0x22 |
| Độ sâu cây | 32 | 2^32 note, khớp cây Solidity hiện tại |
| Kích thước proof | **đo được, xem §5b** | ước lượng cũ 420 KB đã bị số đo bác bỏ |

### 5b. Số đo FRI thật (mốc 2)

`cargo run --release --bin kat` in ra bảng này; đơn vị byte, digest 64 byte, 86 truy vấn:

Đo ở trace 2^16 (word hằng — kích thước chỉ phụ thuộc shape), theo đúng công thức
`queries × log2(blowup) + grinding` mà `winter-air::ProofOptions` và ethSTARK dùng:

| blowup | queries | grind | bit | vòng | per-query | batched (đo) |
|---|---|---|---|---|---|---|
| 2^3 | 86 | 0 | 258/129 | 13 | 1.575.868 | 503.508 |
| 2^4 | 64 | 0 | 256/128 | 12 | 1.131.972 | 417.556 |
| 2^4 | 60 | 18 | 258/129 | 12 | 1.061.284 | 395.412 |
| **2^5** | **48** | **18** | **258/129** | **11** | 812.284 | **333.460** |
| 2^3 | 43 | 0 | 129/64 | 13 | 788.452 | 307.708 (dưới cổng) |

Profile chốt: **blowup 2^5, 48 truy vấn, 18 bit grinding** — nhỏ hơn 34% so với 86 truy vấn ở
blowup 2^3 với cùng mức soundness, verify 6,1 ms thay vì 11,6 ms. Prover trả giá: LDE gấp 32
lần degree thay vì 8. Grinding 18 bit là lựa chọn của ethSTARK; trần 32 bit là của Winterfell.

Theo domain: 512 → 42.900 B · 4.096 → 127.572 B · 16.384 → 217.460 B · 65.536 → 333.460 B.

Ước lượng "~420 KB, ~7–8 M gas" ở bảng trên là **sai** và giờ đã có số thay thế:

- 1,58 MB ở trace 2^16; gộp opening còn 503 KB; đổi sang blowup 32/48 truy vấn còn **333 KB**
  — vẫn vượt mục tiêu 128 KB và vẫn quá ngân sách gas.
- Neo gas duy nhất ta có là verifier vendored: 94 KB ⇒ 4,0–4,1 M gas, khoảng 43 gas/byte
  (chủ yếu calldata). Calldata 333 KB × 16 gas/byte ≈ **5,3 M gas** trước cả phép nhân Fp8 và
  băm; benchmark công khai cho raw STARK trên L1 là 2,5–5 M gas cho proof 40–200 KB.
- Vì vậy **mốc 4 (verify on-chain L1) không thể bắt đầu** trước khi chọn một trong ba:
  (a) digest 32 byte ⇒ ~170 KB, ~2,7 M gas calldata, kèm ghi chú trần va chạm lượng tử 128 bit;
  (b) verify off-chain/L2, chỉ checkpoint root lên L1 — cách StarkNet/SHARP đang làm;
  (c) wrap sang Groth16/PLONK **không dùng được** vì hồ sơ này loại pairing.

Con số này là kết quả audit, không phải thất bại cần che: một hệ chứng minh không lắp được vào
ngân sách gas thì phải biết trước khi viết verifier Solidity, không phải sau.

## 6. Lộ trình (dài hạn, mỗi mốc có tiêu chí nghiệm thu)

| Mốc | Nội dung | Nghiệm thu |
|---|---|---|
| **1** | Primitive: BLAKE2b-512, Goldilocks + Fp2, Merkle 32, transcript | ✅ KAT RFC 7693 + 5 vector personalization đối chiếu `hashlib`, state wipe khi drop |
| **2** | Fp4/Fp8; mở khoá Merkle gộp; FRI tham số hoá + grinding 18 bit (48 truy vấn, blowup 32) với cam kết BLAKE2b-512, tầng cuối hằng số, transcript đầy đủ; **bỏ Poseidon khỏi đường tới hạn** | ✅ `cargo test` 72/72; honest proof verify ở n=64 và n=512; degree 20, lá/sibling/index bị sửa, 0 truy vấn, replay shape đều bị từ chối; wasm32 build |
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
