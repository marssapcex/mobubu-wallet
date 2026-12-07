# Muốn dựng một mixer ETH **L1-only**, zk kháng lượng tử — cần những gì

Danh sách đầy đủ, chia theo lớp. Cột **"repo này"** cho biết cái nào đã có, cái nào còn
thiếu. Số dòng là **ước lượng** cho một bản dùng được, không phải cam kết.

> **Phạm vi đã chốt: Ethereum L1 only.** Arbitrum, Base, packet transport và mọi đường
> rút liên mạng đã bị xoá khỏi repo. Hai rollup đó buộc người dùng tin vào sequencer/bridge
> tập trung và nhân đôi bề mặt audit; đổi lại, danh sách dưới đây không còn mục nào cho
> tầng cross-chain. Mục 3 giữ lại như một ghi chú lịch sử, đánh dấu là **ngoài phạm vi**.

## 0. Nói trước: "zk kháng lượng tử" nghĩa là gì, và không nghĩa là gì

| Thành phần | Kháng lượng tử? | Vì sao |
| --- | --- | --- |
| STARK (hash-based FRI, Goldilocks) | **Có, trên lý thuyết** | Không cần trusted setup; an toàn dựa trên hash + low-degree test. FRI được xem là PQ-plausible, không có chứng minh hình thức. |
| Poseidon trên Goldilocks | **Có điều kiện** | Chỉ bị tăng tốc Grover (√). Digest 256 bit → ~128 bit lượng tử. Đủ, nhưng tham số chưa được ai audit độc lập. |
| Chữ ký giao dịch ECDSA (secp256k1) | **KHÔNG** | Shor phá được. Đây là lỗ lớn nhất và **không sửa được ở tầng mixer** — thuộc về Ethereum. |
| Địa chỉ nhận tiền | **KHÔNG** (nếu tái dùng) | Địa chỉ suy từ khoá ECDSA. Rút về địa chỉ mới mỗi lần, hoặc dùng smart account có chữ ký hash-based (chưa có chuẩn chín). |
| Cầu nối cross-chain (bridge) | **Tuỳ** | Cầu optimistic/ZK rollup canonical: phụ thuộc dispute game + hash → tạm ổn. Cầu multisig/validator: chữ ký ECDSA → không PQ. |
| Kênh mã hoá note (nếu có) | **KHÔNG** với ECIES | Phải dùng ML-KEM (Kyber) hoặc không mã hoá, chỉ dựa vào kênh truyền. |

Kết luận thẳng: **"mixer zk kháng lượng tử" chỉ đúng ở tầng proof.** Người dùng vẫn ký
giao dịch bằng ECDSA trên Ethereum hôm nay. Bán được ý tưởng này thì phải nói rõ ranh giới
đó, nếu không là nói dối.

## 1. Mật mã và proof system — phần phải **viết** nhiều nhất

| # | Phải viết gì | Ngôn ngữ | Ước lượng | Repo này |
| --- | --- | --- | --- | --- |
| 1.1 | Chọn field + hash (Goldilocks + Poseidon2 / Rescue-Prime), sinh tham số, kiểm tính canonical của limb | Rust | 800–1.500 dòng | ⚠️ dùng của NON-OS, chỉ vendor kết quả |
| 1.2 | Định nghĩa statement: 2-in/2-out join-split, ràng buộc giá trị, phí, `recipient`, `notBefore`, `asset_id` | Rust + spec | 300 dòng spec | ⚠️ statement của NON-OS (`not-before`), **chưa** phải của HCMTrail |
| 1.3 | AIR: layout trace, transition constraints, boundary constraints, logup/permutation cho nullifier | Rust | 3.000–8.000 dòng | ❌ (dùng AIR upstream) |
| 1.4 | Trace generator + witness builder từ note secret (Merkle path 32 tầng, chọn lá) | Rust | 1.000–2.000 | ❌ |
| 1.5 | Fiat–Shamir transcript, domain separation, ràng buộc publics ↔ statement | Rust | 300–500 | ❌ |
| 1.6 | Prover: FRI, Merkle commitment, NTT/Fp arithmetic tối ưu, build `wasm32` | Rust | upstream, ~30k dòng | ⚠️ shim 57 dòng, wasm phải tự build |
| 1.7 | Verifier Solidity: đọc proof theo offset, kiểm image/params, sinh thách thức, gọi evaluator | Solidity | 800–1.200 | ✅ vendor MIT + ghim hash |
| 1.8 | Khoá/ghim phiên bản: image, params, hash chunk, vector vàng, script kiểm | Solidity + Node | 200 | ✅ `scripts/check-stark-pins.mjs` |
| 1.9 | **Statement riêng** cho nghiệp vụ: gom lô, luật phí 9 bps, chống gộp chéo mệnh giá | Rust + Solidity | 4–8 tuần người | ❌ đây là việc còn lại lớn nhất |
| 1.10 | Kiểm âm: proof sai, statement bị sửa, proof của shape khác, proof replay | Rust + JS | 300 | ⚠️ có một phần (`Fixture`, `WrongTestProof`) |

## 2. Hợp đồng on-chain

| # | Phải có | Repo này |
| --- | --- | --- |
| 2.1 | Note tree depth 32, cập nhật tăng dần, root ring hữu hạn (100) | ✅ `NativeNoteTree` (F-7 đã sửa) |
| 2.2 | Tập nullifier chống chi hai lần, tách domain theo chain | ✅ |
| 2.3 | Verifier adapter + mã hoá publics 37 word, offset cố định | ✅ `NativeStark` |
| 2.4 | Kế toán wei chính xác: nạp, phí 9 bps, hoàn, không rơi wei | ✅ + 24 test Forge |
| 2.5 | Nhánh rút trực tiếp / theo lô / hoàn về note | ✅ |
| 2.5b | **Bảng rút công khai 3–30 ghế**, cùng mệnh giá, cùng net, cùng 35k gas, xếp theo độ đầy rồi tới tiền đã khoá, relayer tự chi khi đầy; bảng một mình sống 1 tuần, từ 2 ghế thì không hạn và ai cũng rời được | ✅ `pool/board.mjs` + 13 test, `docs/ETH-BOARD.md` |
| 2.6 | Staking chia phí 30 ngày | ✅ |
| 2.7 | Cross-lane: khoá ở nguồn, chi ở đích, xác thực transport | **Đã xoá** cùng Arbitrum/Base (F-3 không còn) |
| 2.8 | ~~Hạn hoàn cho khoá cross-lane~~ | không còn áp dụng |
| 2.9 | **`notAfter` cho proof** (F-9) | ❌ (root ring đã giảm nhẹ rủi ro) |
| 2.10 | Tối ưu gas: rút 8,24 M → **4,04–4,11 M** (chèn lá theo lô + `commitRoot`); phần còn lại đi theo kích thước proof (~20 gas/byte) | ✅ không còn đường cắt bằng Solidity |
| 2.11 | Kiểm kích thước ≤ EIP-170 (hiện 16.248 / 24.576 B) | ✅ assert trong build |
| 2.12 | Không admin / hoặc timelock + multisig, không proxy nâng cấp tuỳ tiện | ✅ không owner; phải giữ |
| 2.13 | Cổng phát hành (`releaseAllowed`), chặn mainnet cho tới khi audit | ✅ |
| 2.14 | Pause/khẩn cấp | ❌ — quyết định thiết kế: pause = quyền kiểm duyệt |

## 3. Tầng cross-chain — **ngoài phạm vi**

Không còn mục nào ở đây là việc phải làm. Nếu sau này muốn mở lại, đây là danh sách tối
thiểu (và là lý do bản trước bị bỏ): chọn canonical messenger hay lock-and-mint; domain
separation; chính sách finality; thanh khoản mỗi làn + chứng minh solvency; reorg/timeout/
retry/refund; phí cầu; xác minh địa chỉ bridge chính thức. Mọi mục trong đó đều thêm niềm
tin vào một bên thứ ba mà code trong repo này **không** kiểm được.

## 4. Client / ví

| # | Phải viết | Repo này |
| --- | --- | --- |
| 4.1 | Sinh note bằng CSPRNG, không log, không telemetry | ✅ `testnet/notes-core.mjs` |
| 4.2 | Khoá backup văn bản `hceth3` + checksum + giới hạn kích thước | ✅ |
| 4.3 | Prover trong Web Worker, tiến trình, huỷ, lỗi | ✅ (cần `prover.wasm`) |
| 4.4 | Đọc root **lúc bắt đầu** sinh proof (bắt buộc sau F-7) | ✅ |
| 4.5 | Quét note, phát hiện note đã chi, khôi phục sau reorg | ⚠️ có `view.mjs` |
| 4.6 | Keeper tự chi lô khi đủ người | ✅ |
| 4.7 | Relayer + rebate | ✅ |
| 4.8 | CLI | ✅ `pool/cli.mjs` |
| 4.9 | Mobile/SDK, deep link, QR khóa note | ❌ |
| 4.10 | Chống phishing khóa note (cảnh báo, không autofill) | ⚠️ có cảnh báo text |
| 4.11 | Chữ ký PQ cho smart account (nếu muốn "PQ toàn phần") | ❌ không thuộc mixer, cần ví ERC-4337 + hash-based sig |

## 5. Vận hành

| # | Phải có | Repo này |
| --- | --- | --- |
| 5.1 | Script deploy theo chain + verify explorer | ❌ chỉ có build devnet |
| 5.2 | Cấu hình một chain (RPC, chain ID, token) | ✅ `testnet/networks.mjs` |
| 5.3 | Giám sát: độ trễ proof, root sắp hết hạn, độ đầy của bảng rút | ❌ |
| 5.4 | Quản lý khoá vận hành (deployer, relayer) — multisig, không hot key | ❌ |
| 5.5 | Runbook sự cố (reorg L1, proof sai) | ⚠️ có runbook ý định, chưa có on-call |
| 5.6 | Chi phí: 1 proof ≈ 6 phút CPU trình duyệt; nếu server-side thì hạ tầng | ⚠️ đo được, chưa lập kế hoạch |

## 6. Kiểm thử và audit

| # | Phải có | Repo này |
| --- | --- | --- |
| 6.1 | Unit + integration JS trên EVM thật (EDR) | ✅ 36 |
| 6.2 | Forge: fuzz, invariant stateful, kịch bản sâu | ✅ 24 |
| 6.3 | Symbolic (Halmos) cho token | ✅ 15 đường |
| 6.4 | Echidna/Medusa chạy thật | ❌ config có, chưa chạy |
| 6.5 | Fork test trên Ethereum L1 | ❌ |
| 6.6 | E2E testnet: nạp → chờ → proof → rút trên L1 | ❌ |
| 6.7 | Kiểm âm cho circuit: giả proof, sửa publics, đổi shape | ⚠️ một phần |
| 6.8 | Audit độc lập: circuit + verifier (chuyên gia STARK), hợp đồng, kinh tế | ❌ chưa có, bắt buộc trước tiền thật |
| 6.9 | Bug bounty | ❌ |
| 6.10 | Đo coverage và ghi lại | ✅ 87,5% |

## 7. Pháp lý và tuân thủ (không được bỏ qua)

Mixer ẩn danh là **đúng loại sản phẩm đã bị OFAC trừng phạt** (Tornado Cash, 8/2022). Ở
Mỹ, vận hành hoặc tiếp thị mixer có thể bị coi là rửa tiền; ở nhiều nước khác chưa rõ.
Phải quyết định **trước khi viết thêm code**:

| # | Phải quyết | Hệ quả kỹ thuật |
| --- | --- | --- |
| 7.1 | Có sàng lọc (screening / proof-of-innocence) hay không | Thêm module chứng minh "khoản nạp không nằm trong danh sách cấm" → sửa statement, mất một phần ẩn danh |
| 7.2 | Có deny-list địa chỉ ở tầng front-end/relayer | Thêm danh sách + cập nhật, và tranh cãi về tập trung hoá |
| 7.3 | Có giới hạn mệnh giá để tăng anonymity set | **Đã có ladder** 0,05 / 0,1 / 0,25 / 0,5 / 1,1 / 2 ETH; số ghế **không** thay thế được việc gộp người thật |
| 7.4 | Ai chịu trách nhiệm vận hành relayer | Nếu tự vận hành, tự chịu nghĩa vụ pháp lý |
| 7.5 | Không tuyên bố "không thể truy vết" khi chưa có phân tích | Rủi ro pháp lý + danh tiếng |

## 8. Thứ tự làm (nếu chỉ có một mình)

1. **Statement riêng** (§1.9) — không có nó thì "mixer" vẫn là demo của NON-OS.
2. ~~Tối ưu gas~~ (§2.10) — đã xong, còn lại là proof nhỏ hơn (đổi shape) chứ không phải Solidity.
3. **`notAfter` cho proof** (§2.9) — khoá cross-lane không còn nên §2.8 đã bỏ.
4. **Testnet e2e + fork test** (§6.5, §6.6) — trước khi nói "chạy được".
5. **Audit độc lập** (§6.8) — điều kiện cần để bật `releaseAllowed`.
6. **Quyết định pháp lý** (§7) — trước khi có người dùng thật.
7. Chỉ sau đó: mobile/SDK (§4.9), giám sát (§5.3), rebalance (§3.4).

## 9. Bảng "cần viết" gộp theo ngôn ngữ

| Ngôn ngữ | Viết gì | Ước lượng |
| --- | --- | --- |
| Rust | AIR, trace, witness, Fiat–Shamir, prover build, statement riêng | 8.000–15.000 dòng (phần lớn là của upstream nếu tái dùng) |
| Solidity | verifier adapter, pool, tree, nullifier, staking | 2.000–3.000 dòng (đã có phần lớn; xem `contracts/`) |
| JavaScript | client, keeper, relayer, CLI, prover glue, test | 3.000–4.000 dòng (đã có **1.568** dòng pool/scripts/testnet + 1.946 dòng test) |
| Tài liệu | spec statement, threat model, runbook, báo cáo audit | 100–200 trang |

**Không có thành phần nào trong danh sách này mà repo hiện tại đã bỏ qua một cách im
lặng**: những mục ❌ ở trên đều nằm trong `SECURITY.md`, `audit/CHECKLIST.md` và
`docs/HANDOVER.md`.
