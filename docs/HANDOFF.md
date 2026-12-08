# Bàn giao — trạng thái, thiếu gì, tối ưu gì, và cách dựng lại công cụ

Tài liệu cho agent tiếp theo. Đọc hết trước khi viết dòng nào. Mọi con số dưới đây là **số đo
trong repo này**, không phải ước lượng từ tài liệu; chỗ nào là ước lượng thì ghi rõ.

- Nhánh làm việc: `arena/8247af36-mobubu-wallet`, base `main` = `3d2901a`.
- Trạng thái hiện tại: **73 test Rust xanh**, **6 test Solidity mới xanh**, `cargo build` không
  warning, `wasm32-unknown-unknown` release lib build được.
- Nguyên tắc bất di bất dịch: **không tuyên bố điều chưa đo**. Không nói "an toàn hậu lượng tử",
  không nói "CNSA 2.0 compliant" cho proof system, không dùng số ước lượng như số đo.

---

## 1. Đã viết được gì

### 1.1 Rust — `circuit/` (2.9k dòng, không dependency ngoài)

| File | Nội dung | Test |
|---|---|---|
| `src/blake2b512.rs` | BLAKE2b-512 (RFC 7693), streaming, tách miền bằng **`personal` 16 byte** (`hcmtrail-pq-v02` ‖ tag), wipe state khi drop | 11: KAT RFC + `hashlib` (abc, rỗng, 127/128 byte), 5 vector personalization đối chiếu `hashlib.blake2b(person=)`, 256 tag, `tagged_is_not_a_prefix`, streaming = one-shot, drop wipe |
| `src/field.rs` | Goldilocks p = 2^64−2^32+1, Fp2 = Fp[x]/(x²−7) | 6 |
| `src/fp8.rs` | Fp4 = Fp2[y]/(y²−(2+3x)), Fp8 = Fp4[z]/(z²−y), inverse qua liên hợp/norm, serialize 64 byte | 11: tiên đề trường, non-residue, liên hợp×norm, nghịch đảo luỹ đẳng, **limb ghim khớp Python + Solidity** |
| `src/batch.rs` | Mở khoá Merkle **gộp**: mỗi vị trí/node gửi một lần, encoding chuẩn (thừa/thiếu node bị từ chối), root khớp `fri::Commitment` | 8 |
| `src/fri.rs` | FRI trên Fp8: `Params { blowup_log2, queries, grinding_bits }`, tầng cuối **hằng số**, PoW grinding (`TAG_FRI_GRIND = 0x22`), transcript replay một lượt, `verify_release` là cổng riêng | 21 |
| `src/merkle.rs` | Cây nhị phân depth 32, frontier, path + verify | 5 |
| `src/transcript.rs` | Fiat–Shamir trên BLAKE2b-512, rejection sampling | 6 |
| `src/lib.rs` | `PROTOCOL_LABEL` (v0.2), `ReleaseGate` (soundness = queries×log2(blowup) + grinding, cap bởi field) | 2 |
| `src/bin/kat.rs` | KAT + bảng soundness + **số đo FRI** theo profile và theo domain | — |

Số đo FRI (release, digest 64 byte, `batched` = layout gộp trong `src/batch.rs`):

| blowup | queries | grind | bit | vòng | per-query | batched | verify |
|---|---|---|---|---|---|---|---|
| 2^3 | 86 | 0 | 258/129 | 13 | 1.575.868 B | 516.196 B | 8,7 ms |
| **2^5** | **48** | **18** | **258/129** | **11** | 812.284 B | **333.380 B** | **4,6 ms** |
| 2^3 | 43 | 0 | 129/64 | 13 | 788.452 B | 314.156 B | 4,4 ms (dưới cổng) |

Theo domain với profile 2^5/48/18: 512 → 42.052 B · 4.096 → 128.276 B · 16.384 → 215.460 B ·
65.536 → **333.380 B**.

### 1.2 Solidity — mới thêm

| File | Nội dung |
|---|---|
| `contracts/research/stark256/Fp8Tower.sol` | Bản Solidity của tháp Fp8 (Fp/Fp2/Fp4/Fp8, add/sub/mul/neg/inv/conj/norm), nghịch đảo qua norm chứ không Fermat 512-bit. Cùng non-residue với Rust: `x²=7`, `y²=2+3x`, `z²=y` |
| `audit/solidity/Fp8Tower.t.sol` | 6 test pure: `y²=U`, `z²=y`, product và inverse **khớp limb ghim**, `a·a⁻¹=1`, `a·ā` nằm trong Fp4, tiên đề trường, inverse trên 11 mẫu |

Ba implementation (Rust, Solidity, Python) cùng ghim một cặp limb:
`a·b = [13623, 6905, 8013, 3715, 9038, 4430, 1852, 408]`,
`a⁻¹ = [6920800431979381708, …]`. Lệch một limb là lộ ngay.

Phần Solidity cũ (43 file) không đổi: `contracts/ethereum/*`, `contracts/vault/*`,
`contracts/vendor/nonos/*` (verifier DEEP-FRI vendored), 11 file audit cũ.

---

## 2. Còn thiếu gì (theo thứ tự phải làm)

| # | Việc | Tiêu chí nghiệm thu | Ghi chú |
|---|---|---|---|
| 1 | **Nối `batch` vào `prove/verify`** | `verify(&proof, label)` không cần `answers`; số đo `batched_size` trở thành kích thước proof thật; test cũ vẫn xanh | Hiện `verify` vẫn nhận `Vec<Vec<Step>>` per-query, còn `batched_size` chỉ là đường đo |
| 2 | **Quyết định L1 hay L2** trước khi viết verifier | ghi vào `docs/PQ-PROFILE.md` §5b: chọn digest 32 byte (~170 KB, trần va chạm lượng tử 128 bit) **hoặc** off-chain/L2 + checkpoint root | 333 KB ⇒ calldata ~5,3 M gas, vượt ngân sách 4 M; wrap Groth16 bị loại vì hồ sơ cấm pairing |
| 3 | **Verifier Solidity thật**: `FriBlake2b.sol` + `NativeStark256.sol` | verify một proof do Rust sinh ra, trên devnet; gas đo được | Bắt buộc: BLAKE2b-512 trên EVM (chưa có precompile 512-bit — EIP-152 là BLAKE2**F** 512 nhưng chỉ thay vòng nén; cần bọc đúng), ω⁻¹ cộng dồn, không nghịch đảo Fp8 mỗi bước |
| 4 | **AIR cho quan hệ rút note** | proof cho một lần rút thật (nullifier + đường Merkle + giá trị) | Quyết định kiến trúc còn treo: cây Solidity hash BLAKE2b ⇒ đường Merkle **trong mạch** là BLAKE2b-in-AIR (rất đắt), hoặc đổi hash của cây sang hash đại số (đụng vào hợp đồng + hồ sơ cấm Poseidon trên đường tới hạn) |
| 5 | **Client note**: AES-256-GCM at-rest, CSPRNG | KAT cho AES, không `Math.random` | Chưa có dòng nào |
| 6 | **ML-KEM-1024 / ML-DSA-87 / LMS** | KAT cho từng thuật toán | Không có dependency ⇒ phải viết tay hoặc vendor; đây là khối lớn nhất còn lại |
| 7 | **Test đối chiếu BLAKE2b toàn dải** | 0…1100 byte × 3 kiểu nạp, so với `hashlib` | Người review đã chạy bằng Python; trong repo chưa có, nên thêm script CI |
| 8 | **Audit độc lập + `releaseAllowed: false`** | giữ nguyên `false` cho tới khi có audit | `pool/release-policy.mjs` |

---

## 3. Tối ưu gì thêm (có số, không phỏng đoán)

1. **Proof size**: 333 KB. Ba đòn tiếp theo, ước tính theo số đo hiện có:
   - digest 32 byte cho node Merkle ⇒ ~170 KB (giảm ~49%), đánh đổi trần va chạm lượng tử còn 128 bit;
   - bỏ Fp8 khỏi đường mở khoá (giá trị là 64 byte/leaf ⇒ 512 bit; nếu dùng Fp4 cho tầng cuối thì bớt được nhưng soundness cap xuống 256 bit);
   - chọn blowup lớn hơn nữa (2^6, q≈40, grind 18): chưa đo, phải đo trước khi tuyên bố.
2. **Prover**: FRI dùng DFT O(n²) chỉ trong test; prover thật cần NTT trên Goldilocks (có 2^32 nghiệm đơn vị nên làm được). Chưa viết.
3. **Verify gas (on-chain)**: né nghịch đảo Fp8 mỗi bước bằng ω⁻¹ cộng dồn; batch mở khoá đã có sẵn trong `src/batch.rs` để port.
4. **`Transcript`**: chưa wipe buffer; nếu sau này transcript giữ secret (nullifier) thì phải wipe như `blake2b512`.
5. **`Fp8::inverse`**: hiện 3 lần Fermat 64-bit; có thể dùng bảng/bậc thang cố định cho exponent p−2 (giống `pow` với exponent hằng) — chưa đo, đừng tối ưu mù.

---

## 4. Công cụ: đang có gì, và cách dựng lại

Sandbox **không** ra được: `crates.io`, `static.rust-lang.org`, `deb.debian.org`,
`raw.githubusercontent.com`, release asset của GitHub, artifact của GitHub Actions.
Ra được: `github.com`, `codeload.github.com`, `api.github.com`, `registry.npmjs.org`,
`pypi.org`, `files.pythonhosted.org`.

### 4.1 Rust 1.88.0 + std wasm32 (đã cài, ~620 MB)

Không có rustup. Toolchain lấy từ **npm mirror của Rust dist** (`@rustbin/*`), giải nén và tự
ghép sysroot:

```bash
mkdir -p /tmp/rustdl && cd /tmp/rustdl
npm pack @rustbin/rustc-1.88.0-x86_64-unknown-linux-gnu
npm pack @rustbin/cargo-1.88.0-x86_64-unknown-linux-gnu
npm pack @rustbin/rust-std-1.88.0-x86_64-unknown-linux-gnu
npm pack @rustbin/rust-std-1.88.0-wasm32-unknown-unknown
for t in *.tgz; do mkdir -p "${t%.tgz}" && tar xzf "$t" -C "${t%.tgz}"; done

ROOT=$HOME/.local/rust188
mkdir -p "$ROOT/sysroot"
# rustc: bin/ lib/ libexec/ share/  — chép đè lên sysroot
cp -r rustc-1.88.0-x86_64-unknown-linux-gnu/package/rustc/* "$ROOT/sysroot/" 2>/dev/null \
  || cp -r rustc-1.88.0-x86_64-unknown-linux-gnu/package/* "$ROOT/sysroot/"
# cargo
mkdir -p "$ROOT/sysroot/bin"
cp cargo-1.88.0-x86_64-unknown-linux-gnu/package/bin/cargo "$ROOT/sysroot/bin/" 2>/dev/null || true
# std cho cả hai target
mkdir -p "$ROOT/sysroot/lib/rustlib"
cp -r rust-std-1.88.0-x86_64-unknown-linux-gnu/package/lib/rustlib/* "$ROOT/sysroot/lib/rustlib/" 2>/dev/null || true
cp -r rust-std-1.88.0-wasm32-unknown-unknown/package/lib/rustlib/* "$ROOT/sysroot/lib/rustlib/" 2>/dev/null || true

export PATH=$ROOT/sysroot/bin:$PATH
rustc -V && cargo -V && rustc --print sysroot
```

Bố cục hiện tại để đối chiếu (nếu lệnh trên lệch, sửa đường dẫn cho khớp):

```
$HOME/.local/rust188/{rustc,cargo,rust-std-x86_64-unknown-linux-gnu,rust-std-wasm32-unknown-unknown}/
$HOME/.local/rust188/sysroot/{bin,etc,lib,libexec}
$HOME/.local/rust188/sysroot/lib/rustlib/{x86_64-unknown-linux-gnu,wasm32-unknown-unknown}
```

Dùng:

```bash
export PATH=$HOME/.local/rust188/sysroot/bin:$PATH
cd circuit
cargo test --offline                     # 73 test, không cần mạng
cargo run --offline --release --bin kat   # KAT + bảng đo
cargo build --offline --release --target wasm32-unknown-unknown --lib
```

`--offline` là bắt buộc: `crates.io` bị chặn, và crate này cố tình không có dependency nào.

### 4.2 Foundry (forge 1.7.1, cast 1.7.1)

```bash
npm install --prefix /tmp/foundry @foundry-rs/forge @foundry-rs/cast
FORGE=/tmp/foundry/node_modules/@foundry-rs/forge-linux-amd64/bin/forge
CAST=/tmp/foundry/node_modules/@foundry-rs/cast-linux-amd64/bin/cast
$FORGE --version
```

### 4.3 solc 0.8.24

`binaries.soliditylang.org` chặn. Lấy qua git sparse-checkout của repo `solc-bin`:

```bash
cd /tmp
git clone --depth 1 --filter=blob:none --sparse https://github.com/ethereum/solc-bin
cd solc-bin && git sparse-checkout set linux-amd64
SOLC=/tmp/solcbin/linux-amd64/solc-linux-amd64-v0.8.24+commit.e11b9ed9
chmod +x $SOLC && $SOLC --version
```

(Hiện tại thư mục là `/tmp/solcbin`, tức đã chuyển/đổi tên từ `solc-bin` sau khi clone.)

Chạy test Solidity:

```bash
export FORGE=/tmp/foundry/node_modules/@foundry-rs/forge-linux-amd64/bin/forge
export SOLC=/tmp/solcbin/linux-amd64/solc-linux-amd64-v0.8.24+commit.e11b9ed9
$FORGE test --use $SOLC --match-contract Fp8TowerAudit        # 6 test, ~10 ms
FOUNDRY_PROFILE=stateful $FORGE test --use $SOLC               # 31/31, ~152 s (campaign cũ)
```

`foundry.toml` đặt `src = "audit/solidity"`; hợp đồng trong `contracts/` được import bằng đường
dẫn tương đối (`../../contracts/...`), **không** cần thêm vào `src`.

### 4.4 Echidna 2.0.2 + Halmos 0.3.3

```bash
npm install --prefix /tmp/ech @crytic/echidna
/tmp/ech/node_modules/.bin/echidna --version
```

Ghi chú: gói PyPI tên `echidna`/`medusa` là **name-squat**, đừng cài. Medusa không có đường cài
trong sandbox này.

### 4.5 Thứ đã thử và thất bại (đừng thử lại)

| Đường | Kết quả |
|---|---|
| `rustup` tự cài | không chạy được trong sandbox; phải ghép sysroot tay như §4.1 |
| `static.rust-lang.org`, `crates.io`, `index.crates.io` | bị chặn |
| Release asset GitHub, artifact Actions (`gh run download`) | EOF / bị chặn |
| `binaries.soliditylang.org` | bị chặn ⇒ dùng `solc-bin` sparse checkout |
| `deb.debian.org` | bị chặn ⇒ không `apt-get` |
| `/opt` ghi được | không; mọi toolchain nằm ở `$HOME/.local` hoặc `/tmp` |

`/tmp` **không được giữ giữa các phiên** trong một số trường hợp — nếu `forge`/`solc` biến mất,
chạy lại §4.2–§4.4, đừng đi tìm chỗ khác.

---

## 5. Bất biến: đụng vào là hỏng hết

| Hằng số | Giá trị | Ở đâu |
|---|---|---|
| `PROTOCOL_LABEL` | `hcmtrail/pq-stark/v0.2-cnsa2` | `circuit/src/lib.rs` — đổi bất cứ tag/hash/tham số nào thì bump |
| Personalization | `hcmtrail-pq-v02` (15 byte) ‖ tag | `blake2b512.rs` |
| Domain tag | leaf `0x00`, node `0x01`, empty `0x02`, transcript `0x10`, digest `0x11`, FRI leaf `0x20`, FRI node `0x21`, grind `0x22` | `merkle.rs`, `transcript.rs`, `fri.rs` |
| Tháp trường | `x²=7`, `y²=2+3x`, `z²=y` | `fp8.rs` **và** `Fp8Tower.sol` — sửa một bên là proof cũ vô hiệu |
| `ROOT_OF_UNITY_2_32` | `1753635133440165772` | `fri.rs` (search only as existence proof) |
| Profile | blowup 2^5, 48 queries, 18 bit grinding ⇒ 258/129 bit | `Params::PROFILE` |
| Merkle root KAT (4 lá) | `b3b54218…c27be31` | `kat` + `circuit/README.md` |
| Nonos vendored | image `0x4364151e…2429`, params `0xccba76ed…adb5`, `MAX_PROOF_BYTES 128_000`, `prover.wasm` sha256 `8478b5b0…e289f0` | `contracts/vendor/nonos/` |

Đổi bất kỳ dòng nào ở trên: bump `PROTOCOL_LABEL`, chạy `kat`, cập nhật **cả**
`circuit/README.md`, `docs/PQ-PROFILE.md` và mọi limb ghim trong `Fp8Tower.t.sol` + `fp8.rs`.

---

## 6. Luật viết cho agent tiếp theo

1. Không tuyên bố gì chưa đo. Nếu chưa chạy, viết "chưa đo".
2. Test trước, tài liệu sau; mỗi lỗi tìm ra phải có một test khoá lại, và ghi vào bảng lỗi trong
   `circuit/README.md`.
3. Comment phải đúng thuật ngữ. Đã có ba chỗ sai bị bắt: "no Merkle–Damgård" (thực ra là HAIFA),
   "no structure with SHA-2" (IV trùng IV SHA-512), và "domain tag 1 byte" (giờ là `personal`).
4. Không thêm dependency: `crates.io` chặn, và hệ chứng minh phải dựng lại được từ toolchain trần.
5. Không dùng thuật toán đã bị loại trong `docs/PQ-PROFILE.md` §4 (đường cong 256-bit, pairing,
   RSA/DSA, HAWK, Poseidon trên đường tới hạn, QKD, hybrid X25519+ML-KEM).
6. Mọi số gas/kích thước phải kèm lệnh sinh ra nó.
