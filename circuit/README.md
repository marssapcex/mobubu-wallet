# `circuit/` — proof system hậu lượng tử (Rust, không phụ thuộc gì)

Mã nguồn cho zk-STARK của pool note ETH. **Không có dependency ngoài**: `crates.io` không
truy cập được trong sandbox build, và một hệ chứng minh không dựng lại được từ toolchain trần
là hệ chứng minh không ai audit được. Mọi primitive viết từ đặc tả, kèm known-answer test.

## Build & test

```bash
# rustc 1.88.0 (6b00bc388 2025-06-23) + std wasm32-unknown-unknown
export PATH=$HOME/.local/rust188/sysroot/bin:$PATH

cargo test --offline          # 22 test
cargo run --offline --bin kat # in KAT + bảng release gate
cargo build --offline --release --target wasm32-unknown-unknown --lib   # cho prover trên browser
```

## Module

| File | Nội dung | Kiểm bằng |
|---|---|---|
| `src/blake2b512.rs` | BLAKE2b-512 (RFC 7693), streaming, domain tag 1 byte | KAT `"abc"`, chuỗi rỗng, biên 127/128/129 byte, streaming = one-shot |
| `src/field.rs` | Goldilocks p = 2^64−2^32+1, Fp2 = Fp[x]/(x²−7) | 10.000 phép nhân so với `u128 % p`; 7 là non-residue; nghịch đảo; Fp2 là trường |
| `src/merkle.rs` | cây nhị phân depth 32, frontier, path + verify | mọi lá verify được, sai dữ liệu/sai index/sửa sibling bị từ chối |
| `src/transcript.rs` | Fiat–Shamir trên BLAKE2b-512, rejection sampling | cùng label ⇒ cùng challenge, khác label ⇒ khác, index đúng khoảng |
| `src/lib.rs` | `PROTOCOL_LABEL`, `ReleaseGate` | bảng bit ở `kat` |
| `src/bin/kat.rs` | in KAT + bảng soundness | — |

## Giá trị KAT hiện tại

```
blake2b512("abc") : ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d1
                    7d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923
blake2b512("")    : 786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419
                    d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce
merkle root (4 lá): 01f2a64423f6074cf483dc5afe7a35faa0648b6a4610912f5c8fbf5dccace8d4
                    46f6197e6f10a8a93a18952a56c3812b3ce784cacd4f98643a864db26098fac2
```

## Bảng soundness (in bởi `kat`)

| Truy vấn | Rate | Trường | Cổ điển | Lượng tử | Kết luận |
|---|---|---|---|---|---|
| 19 | 1/8 | 64 bit | 57 | 28 | ❌ như hiện tại |
| 19 | 1/8 | 512 bit | 57 | 28 | ❌ trường to không cứu được số truy vấn |
| 86 | 1/8 | 512 bit | 258 | 129 | ✅ profile mục tiêu |
| 86 | 1/8 | 256 bit | 256 | 128 | ✅ mức tối thiểu |

## Việc tiếp theo

Xem `docs/PQ-PROFILE.md` §6. Thứ tự: Fp4/Fp8 → Poseidon-Fp8 + AIR rút note → FRI 86 truy vấn
→ verifier Solidity → ML-KEM/ML-DSA/LMS.

## Cảnh báo

Chưa có gì ở đây được tuyên bố an toàn. Chưa có AIR, chưa có FRI, chưa có proof. Đây là nền
móng đã kiểm bằng test, không phải hệ thống dùng được.
