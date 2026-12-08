# PROMPT 2: từ ZIP 2005 ra code (bản vá cho agent bị kẹt vì sai repo)

Dùng khi agent đã đọc spec nhưng chưa có repo. Copy nguyên khối.

---

## 0. BẠN ĐANG Ở SAI REPO — SỬA TRƯỚC

Bạn vừa tìm `circuit/src/recover.rs` trong `~/claw-code` và `/tmp`. Đúng là nó không có ở
đó. Repo đích nằm trên GitHub:

```bash
git clone https://github.com/marssapcex/mobubu-wallet "$HOME/zip2005-recovery"
cd "$HOME/zip2005-recovery"
git checkout -b feat/zip2005-recovery
git log --oneline -3
ls circuit/src/            # blake2b512.rs field.rs fp8.rs merkle.rs transcript.rs fri.rs batch.rs
cargo test --offline       # BASELINE phải ra: 73 passed; 0 failed
```

`docs/toolchain-bootstrap.sh` chỉ dành cho máy bị chặn mạng. Máy này đã có
`~/.cargo/bin/cargo` và `~/.foundry/bin/forge` — dùng luôn, đừng cài lại.

Đọc trước khi viết code, theo thứ tự: `docs/HANDOFF.md`, `docs/PQ-PROFILE.md`,
`docs/ZCASH-PQ-GAP.md`, `circuit/src/blake2b512.rs`, `circuit/src/merkle.rs`,
`circuit/src/fri.rs`.

## 1. LUẬT CỦA VÒNG NÀY

Giữ nguyên toàn bộ Pha 0 của nhiệm vụ gốc. Thêm ba luật mới, vì đây là lúc dễ nói dối nhất:

**L1. Không được giả vờ đã kiểm cái mình không kiểm.** Recovery statement của ZIP 2005 có
hai tầng:

- **Tầng H (hash-only, post-quantum thật):** `pre_rcm` → `rcm` (BLAKE2b), leaf của cây
  re-hash, đường Merkle tới `anchor`, ràng buộc `rcm` với `(g★d, pk★d, v, ρ, ψ)`.
- **Tầng P (bắt buộc Pallas):** `cm = NoteCommit(...)` (Sinsemilla), `nf = Extract_P(PRF^nf
  || ψ)`, `ivk/pk_d/rivk_ext` từ `ak/nk`, `SoK^qsk`, RedDSA.

Tầng H viết được ngay trong repo này. Tầng P **không** viết được bằng FRI trên Goldilocks
nếu không có non-native arithmetic cho Pallas. Vì vậy: mọi chỗ cần Tầng P phải trả về
`Err(Unsupported::PallasRequired { step })` — **không** được bịa một giá trị thay thế, không
được "giả định là đúng rồi bỏ qua" mà không có cờ và test.

**L2. Mỗi giả định phải có enum + test.** Định nghĩa
`pub enum Assumption { LeafIsHashOfRhoAndCmx, CmIsCheckedElsewhere, NfIsCheckedElsewhere }`,
một hàm `assumptions() -> &'static [Assumption]`, và một test khẳng định danh sách đó khớp
với mục D8 trong docs. Thêm giả định mới mà không cập nhật D8 = fail CI.

**L3. Không được bỏ qua bước đo.** Mỗi milestone phải commit kèm một dòng số đo
(`rows`, `proof bytes`, `prove ms`, `verify ms`) lấy từ lệnh đã chạy.

## 2. SCOPE: CÁI GÌ LÀM ĐƯỢC NGAY, CÁI GÌ KHÔNG

Định nghĩa leaf theo đúng gợi ý của ZIP 2005: khi re-hash cây, leaf có thể là
`MerkleCRH(ρ, cm★x)` — nếu chọn vậy thì **kiểm tra inclusion không cần elliptic curve**,
chỉ cần đọc 32 byte `cm★x` từ chain. Ghi rõ lựa chọn này trong ADR, kèm phương án thay thế
(leaf = `cm★x` thuần) và đánh đổi.

Hệ quả trung thực: mạch của bạn chứng minh được *"tôi biết một note mà `rcm` ràng buộc đúng
các field của nó, và `(ρ, cm★x)` của note đó nằm trong cây tại `anchor`"*. Nó **không**
chứng minh `cm★x` được tính đúng từ các field, và **không** chứng minh `nf`. Viết đúng như
vậy trong D8, không hơn.

## 3. MILESTONE (mỗi cái: commit + test xanh + số đo)

**M0 — Baseline.** `cargo test --offline` ra 73/73; `cargo build --release --target
wasm32-unknown-unknown --lib` xanh. Commit `chore: baseline before zip2005`.

**M1 — `circuit/src/zip2005.rs`.**
- `pub const ZIP2005_PERSONAL: &[u8; 16] = b"Zcash_ExpandSeed";` — **khác** personal của
  repo (`hcmtrail-pq-v02||tag`). Đây là điểm dễ sai nhất: `PRF^expand` của Zcash dùng
  personalization riêng, không phải tag của ta.
- `pub fn pre_rcm(g_d: [u8;32], pk_d: [u8;32], v: u64, rho: [u8;32], psi: [u8;32]) -> [u8;137]`
  theo đúng `[0x0B] || g★d || pk★d || I2LEOSP64(v) || ρ || I2LEOSP256(ψ)`.
- `pub fn derive_rcm(rseed: [u8;32], ...) -> [u8;64]` = BLAKE2b-512 với personal trên
  `rseed || pre_rcm` (169 byte). Dùng `Blake2b512::with_personal`.
- `pub fn to_scalar_orchard(digest64: [u8;64]) -> [u64;4]` — reduce little-endian 512-bit
  mod `q_Pallas = 0x4000…224698fc0994a8dd8c46eb2100000001`. Viết bằng 4×u64 + u128, **có
  test** với 3 ca biên (0, q−1, q, 2^512−1).
- Test anchor (vector tổng hợp, **không phải note thật**, do `python3 hashlib` sinh):

```
rseed = 00 01 02 … 1f
g★d   = 11 × 32        pk★d = 22 × 32
v     = 1000 (LE64)    ρ = 33 × 32    ψ = 44 × 32
len(pre_rcm) = 137
blake2b-512(person="Zcash_ExpandSeed", rseed||pre_rcm) =
  882e9656611c8b1a3ed622321ee8a9d1533e2a3c7822852c42b8afc996f57383
  fae3e82de366842451ec6ad2c7c2ce31913433e8049c91e82827a550140119bc
ToScalar mod q_Pallas =
  0x227c1dfc87eb700f5201b541156cbd3a7dbee199048bad0f37cbb082d0e556d0
```

Tự sinh lại bằng `python3` trước khi pin; nếu lệch, dừng và báo, đừng sửa vector cho khớp code.

**M2 — `circuit/src/merkle_rehash.rs`.** Cây depth 32, leaf = `H(0x30 ‖ ρ ‖ cm★x)`,
node = `H(0x31 ‖ left ‖ right)`, empty = `H(0x32)`. Tag 0x30–0x32 **mới**, không đụng
0x00/0x01/0x02 đang dùng; ghi vào `docs/HANDOFF.md`. Test: path đúng / sai 1 bit ở leaf /
sai 1 bit ở mỗi nhánh / sai depth / anchor lệch.

**M3 — `circuit/src/recover.rs`.** `struct PublicInputs { anchor, rk, nf }`,
`struct Witness { rseed, g_d, pk_d, v, rho, psi, cm, path, index }`.
`fn check(...) -> Result<(), RecoverError>` chạy Tầng H; mỗi bước Tầng P trả
`Unsupported::PallasRequired`. Tamper matrix: sửa từng field một (`v`, `ρ`, `ψ`, `rseed`,
`cm`, `index`, 1 node bất kỳ, `anchor`) → phải trả đúng lỗi **riêng biệt**, không phải lỗi
chung chung.

**M4 — vector JSON.** `circuit/tests/zip2005_vectors.json` sinh bằng script Python trong
`circuit/tools/gen_zip2005_vectors.py` (dùng `hashlib`), test Rust đọc lại và so. Vector
phải tái lập được bằng `python3 circuit/tools/gen_zip2005_vectors.py | diff - ` .

**M5 — nối vào FRI.** Dựng trace cho Tầng H (các block BLAKE2b của `derive_rcm` + 32 node
Merkle), đếm `rows`, tính degree, chạy `fri` ở profile `2^5/48/18`, báo **proof bytes /
prove ms / verify ms** thật. Nếu `rows` vượt ngưỡng thực dụng, ghi `BLOCKED` + 3 phương án
(cắt bớt bằng cách commit hash thay vì full BLAKE2b trong mạch; recursion; chuyển sang
verifier off-chain), chọn 1, làm tiếp — không dừng.

**M6 — bàn giao.** `docs/CLAIMS.md` (mỗi số + lệnh tái lập), `docs/HANDOFF-ZIP2005.md`,
D8 "cái gì chưa làm" khớp `assumptions()`, và `docs/PROTOCOL-NOTES.md` ghi rõ: "mạch này
chứng minh binding + inclusion; **không** chứng minh `cm` hợp lệ và **không** chứng minh
`nf`; hai phần đó cần arithmetic trên Pallas".

## 4. NHỊP

Không hỏi lại. Không nộp kế hoạch. Bị cắt thì kết thúc bằng:

```
STATUS: M<k> / <việc kế tiếp> / <lệnh chạy lại>
```

Bắt đầu bằng `cargo test --offline` (baseline 73/73) rồi vào M0. Không đọc lại spec từ đầu —
bạn đã có `/tmp/zip2005.txt`.

## 5. BA CÁCH NÓI DỐI SẼ BỊ BẮT NGAY

1. Gọi `hcmtrail-pq-v02` personal là "Zcash PRF^expand" ⇒ sai; phải dùng `Zcash_ExpandSeed`.
2. Trả `Ok(())` cho bước cần `cm`/`nf` mà không có `Unsupported` ⇒ test M3 tamper sẽ lộ.
3. Ghi "proof 300 KB" mà không chạy `fri` sau khi thêm trace ⇒ M5 exit criteria chặn.
