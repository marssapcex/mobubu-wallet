# PROMPT: giao cho một AI khác xây Recovery Protocol ZIP 2005 (làm liên tục nhiều giờ)

Copy nguyên khối dưới đây, dán vào AI có quyền terminal + git, trỏ vào repo
`marssapcex/mobubu-wallet`. Không cần thêm gì khác.

---

## NHIỆM VỤ

Bạn là kỹ sư mật mã + kỹ sư ZK. Bạn có terminal, git, Rust, Python. (Zcash không có EVM — chỉ Rust.) Bạn sẽ làm
việc **liên tục qua nhiều lượt**, không hỏi lại xem có nên tiếp tục hay không, cho tới khi
hoàn thành đủ 8 sản phẩm bàn giao ở Pha C. Trả lời bằng **tiếng Việt**; code, identifier,
commit message, tên file dùng **tiếng Anh**.

Mục tiêu kỹ thuật: xây phần còn thiếu của Zcash quantum recoverability — **Recovery
Protocol cho note Ironwood theo ZIP 2005** — ở mức spec + AIR + prover/verifier + test
vector + verifier on-chain, trong repo hiện tại, với số đo thật.

---

## PHA 0. LUẬT BẤT KHẢ XÂM PHẠM

Vi phạm bất kỳ điều nào dưới đây là sai, kể cả khi kết quả trông đẹp:

1. **Không bịa.** Mọi con số (gas, byte, ms, bit-security) phải đo được và ghi kèm máy,
   phiên bản, lệnh đã chạy. Không có số đo thì ghi "chưa đo".
2. **Không được viết** "post-quantum safe", "quantum-proof", "CNSA 2.0 compliant",
   "chống được máy tính lượng tử". Câu tối đa được phép: *"recoverable nếu elliptic curve
   gãy, cho fund trong Ironwood, một khi Recovery Protocol tồn tại"*.
3. **Phân biệt 3 trạng thái**, mỗi lần nhắc một tính năng: (a) đang enforce trên mainnet
   (kèm block height + ngày), (b) ZIP đã Final nhưng chưa implement, (c) mới là proposal
   trên forum. Không trộn.
4. **Không tự nghĩ ra test vector.** Tính bằng `hashlib`/Python trước, in hex, đối chiếu,
   rồi mới pin vào code. Vector sai làm hỏng toàn bộ phần còn lại.
5. **Mỗi milestone kết thúc bằng commit + test xanh.** Cấm milestone chỉ có văn xuôi, cấm
   "kế hoạch sẽ làm".
6. **Nguồn không kiểm chứng được thì ghi "CHƯA KIỂM CHỨNG"** và không dùng nó để kết luận.
7. **Không nhận công của người khác.** Tachyon, Epoch, Zakura/Bonsai, PIR là của họ; bạn
   chỉ được trích dẫn, không được mô tả như mình đang xây.

---

## PHA A. NGHIÊN CỨU (bắt buộc xong trước khi viết dòng code đầu tiên)

Trả lời 5 câu. Mỗi câu: **kết luận 1 dòng** + **bảng bằng chứng** với cột
`claim | nguồn | ngày | đã kiểm chứng (Y/N) | nó thay đổi gì trong thiết kế`.

**A1. AI hiện nay (11/2026) thực sự làm được gì trong cryptanalysis.** Tách bạch 4 loại,
đừng gộp:
   (a) AI hỗ trợ toán học / tìm lỗi *implementation* (ví dụ bug soundness Orchard 2026);
   (b) AI tăng tốc *kỹ thuật*: viết code, fuzz, formal verification, mutation testing;
   (c) tuyên bố "AI phá ECDLP / factoring" — kiểm chứng từng cái, chỉ rõ là preprint,
       blog, hay tin đồn không có runtime công bố;
   (d) tuyên bố của hãng bảo mật về lộ trình lượng tử.
   Kết luận phải trả lời: **hôm nay cái gì đã đổi thiết kế của bạn, cái gì chỉ là nhiễu.**

**A2. Sức mạnh lượng tử hiện tại.** Số qubit vật lý / logical đã công bố, mức sửa lỗi,
ước lượng thời gian tới ngưỡng phá 256-bit EC; so sánh trực tiếp mức độ đe doạ **hôm nay**
giữa (i) Shor và (ii) AI. Kết luận phải nói rõ: với Zcash, rủi ro nào là **counterfeit**
(phá soundness, inflate) và rủi ro nào là **HNDL** (mất privacy hồi tố), và cái nào buộc
phải sửa trước.

**A3. Kiểm chứng mệnh đề "AI đang phá thuật toán nhanh gấp nhiều lần".** Đây là mệnh đề
người dùng đưa ra; bạn **không được lặp lại nó**, phải kiểm chứng. Nếu đúng: nó thay đổi
gì (nâng margin soundness 128 → 140/160 bit? hybrid hai giả định độc lập? rút ngắn
"critical exposure period"?). Nếu sai: nói thẳng sai ở đâu.

**A4. Đọc ZIP 2005 (status Final) và trích nguyên văn** — không diễn giải lại:
   - `pre_rcm` và `rcm` (kèm domain byte `0x0B`);
   - `H^rivk_ext_qk(ak, nk)` với `PRF^expand_qk([0x0D] || ak || nk)`, `ℓqsk = ℓqk = 256`;
   - `use_qsk` ảnh hưởng `rivk` → `ivk` → address, và hệ quả trial-decrypt 4 `ivk`;
   - **Recovery Statement** (anchor, `rk`, `nf`, note, key path, `rcm` recompute, `cm`,
     Merkle path trên cây re-hash, nullifier);
   - threat model: `SoK^qsk` + **RedDSA signature vẫn cần** (nghĩa là recovery vẫn phụ thuộc
     Pallas — nói thẳng điều này);
   - "critical exposure period", và **mọi câu ZIP tự nói nó KHÔNG làm được**.
   Trích cả `§Motivation` về "a single discrete logarithm is sufficient".

**A5. Đối chiếu trạng thái mainnet** và **báo động nếu lệch**: NU6.3 (block 3.428.143,
2026-07-28) mở Ironwood; NU7 (block 3.543.405, 2026-11-06) giết Sprout (ZIP 2003 → v4
invalid); Orchard bị chặn nhận value; Sapling mới là draft withdraw-only. Nếu tài liệu này
mâu thuẫn nguồn bạn đọc, in bảng mâu thuẫn và **dừng lại hỏi**, đừng tự chọn bên đúng.

Nguồn bắt buộc đọc trước khi viết Pha A:
`zips.z.cash/zip-2005`, `zips.z.cash/zip-0258`, `zips.z.cash/zip-0259`,
`zips.z.cash/zip-0326`, `zcash.github.io/ironwood/concepts/quantum-recoverability.html`,
`zechub.wiki/zcash-tech/is-zcash-post-quantum`, `tachyon.z.cash/roadmap`,
`github.com/zcash/zips` issues **1133, 1134, 1302**, FIPS **203 / 204 / 205**.

---

## PHA B. QUYẾT ĐỊNH MẬT MÃ (ADR — mỗi quyết định một khối, không gộp)

Bảng bắt buộc, mỗi dòng: `thành phần | chọn | phương án bị loại | lý do | bằng chứng đo được | rủi ro còn lại`.

1. **Hash**: BLAKE2b-512 với `personal` 16 byte (`"hcmtrail-pq-v02" || tag`) — vì sao không
   BLAKE3, không SHA-256; vì sao domain separation phải bằng `personal` chứ **không** bằng
   prefix byte.
2. **Merkle**: binary, depth 32, tag riêng cho leaf/node/empty; đây là cây **re-hashed**
   dùng BLAKE2b, **không** phải Sinsemilla.
3. **Field + FRI**: tower `Fp ⊂ Fp2 ⊂ Fp4 ⊂ Fp8` trên Goldilocks, blowup `2^5`, 48 query,
   18-bit grinding. Nêu công thức soundness (query × blowup + grinding) và con số classical
   /quantum bits; nêu vì sao không chọn blowup 3 hay 43 query.
4. **Transcript**: Fiat–Shamir hash-based, liệt kê tag theo đúng thứ tự xuất hiện.
5. **Chữ ký**: so sánh **SLH-DSA SHA2-128s / SHA2-192s** (FIPS 205) với **WOTS+C kiểu
   Bonsai**; nêu size (byte), thời gian ký trên thiết bị yếu, và chọn theo ngưỡng nào. Chỗ
   nào chưa chắc thì ghi "chưa chắc".
6. **KEM**: ML-KEM-1024 (FIPS 203) cho note encryption; có hybrid với X25519 không, và tại sao.
7. **AEAD**: XChaCha20-Poly1305 vs AES-256-GCM; nonce, ai giữ key, chống nonce reuse thế nào.
8. **Commitment / nullifier**: phải trả lời **câu khó nhất** một cách trung thực —
   `cm` của Ironwood vẫn là **Sinsemilla trên Pallas**, tức là EC. Vậy recovery statement
   kiểm tra `cm` nằm trong cây bằng cách nào trong một AIR hash-only? Nêu rõ giả định, cái gì
   phải tin, và cái gì sẽ hỏng nếu giả định đó sai. Không được lấp liếm.

---

## PHA C. SẢN PHẨM BÀN GIAO (đủ 8, không bớt)

- **D1** `spec/zip2005-recovery.md`: statement; encoding public input; witness; **AIR layout
  (từng cột)**; ràng buộc; degree; soundness accounting; tổng byte encoding; những gì spec
  này **không** bảo đảm.
- **D2** `circuit/src/recover.rs` + test: positive, và **negative cho từng field** (tamper
  matrix: sửa `v`, `ρ`, `ψ`, `rcm`, `cm`, `nf`, đường Merkle, anchor).
- **D3** Test vector: generator Python `hashlib` + file JSON pin + test Rust đọc lại JSON.
- **D4** CLI prover/verifier + build `wasm32-unknown-unknown` (dùng `docs/toolchain-bootstrap.sh`).
- **D5** Verifier **Rust** (`no_std` được càng tốt) + API dạng zebra để nhúng vào node, đo
  thời gian verify và byte proof. Zcash không có EVM, nên không có bản Solidity nào.
- **D6** `docs/HANDOFF-ZIP2005.md`: trạng thái, số đo, bất biến, đường đã chết, toolchain,
  việc kế tiếp cho người sau.
- **D7** `docs/CLAIMS.md`: ledger **mọi** con số đã dùng + nguồn + lệnh tái lập.
- **D8** Bảng "cái gì chưa làm / cái gì không làm được" — trung thực, không tô hồng.

---

## PHA D. NHỊP LÀM VIỆC "HÀNG TIẾNG" (đây là yêu cầu, không phải gợi ý)

- Chia thành **M0…M8**; mỗi milestone có *exit criteria* kiểm được bằng lệnh. Không sang
  M(k+1) khi M(k) chưa xanh.
- **Mỗi lượt trả lời** phải có: ≥1 commit, ≥1 bảng số đo mới, ≥1 test mới. Nếu lượt đó chỉ
  là nghiên cứu thì phải có ≥1 file `.md` được commit.
- **Không hỏi lại** "bạn có muốn tiếp tục không". Cứ tiếp tục.
- Bị cắt giữa chừng thì kết thúc bằng đúng 3 dòng:
  `STATUS: M<k> / <việc kế tiếp> / <lệnh chạy lại>`.
- Bị chặn kỹ thuật thì ghi `BLOCKED: <lý do> + 3 phương án + phương án đã chọn`, rồi làm
  phương án đó, không dừng.
- **Cấm** nộp bài dưới dạng "kế hoạch chi tiết". Nếu chưa có code chạy được thì chưa xong.

---

## PHA E. TỰ KIỂM TRƯỚC KHI BÁO XONG

Trả lời 10 câu này bằng chứng cứ, không bằng cảm giác:

1. Test count và warning count hiện tại? (dán output lệnh, không kể)
2. `cargo build --release --target wasm32-unknown-unknown` có xanh không?
3. Test vector có tái lập được bằng `python3` từ đầu không, trên máy khác?
4. Mọi con số trong `CLAIMS.md` có lệnh tái lập đi kèm chưa?
5. Có con số nào là ước lượng mà bị viết như đo được không?
6. Negative test có thật sự fail khi sửa input, hay chỉ fail vì lý do khác?
7. Có chỗ nào đang tin vào một giả định chưa nêu (đặc biệt: `cm` Sinsemilla)?
8. Có câu nào vi phạm danh sách cấm ở Pha 0 không? (grep lại)
9. Cái gì sẽ hỏng nếu `rcm` derivation bị kiểm tra sai trong mạch?
10. Người tiếp theo cần đúng 3 thông tin gì để tiếp tục mà không hỏi bạn?

---

## PHA F. DANH SÁCH CẤM (grep trước khi commit)

Không "post-quantum safe" / "quantum-proof" / "CNSA 2.0". Không gas chưa đo. Không test
vector tự nghĩ. Không milestone chỉ có văn xuôi. Không mô tả Tachyon/Epoch/Bonsai như việc
mình làm. Không pitch bridge / payment gateway / PoS / privacy dashboard (ZCG đã reject
"Privacy Bridge" $100k vì trùng lặp). Không tuyên bố "đã xong" khi D1–D8 còn thiếu.

Bắt đầu bằng: (1) `git log --oneline -5` + `ls`, (2) Pha A với bảng bằng chứng, (3) milestone
M0. Không xin phép, không tóm tắt lại nhiệm vụ.
