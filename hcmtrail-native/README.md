# HCMTrail ETH Vault V3 — lab

Pool ETH native có note riêng tư, phí **9 bps**, **chỉ trên Ethereum L1** (lab: chain
`31337`), cộng staking HCMT và relayer có cap. Proof là **zk-STARK** (Goldilocks, không
trusted setup), verifier Solidity kiểm trên chain, prover chạy off-chain trong Web Worker.

**Không có Arbitrum, Base hay bất kỳ làn thứ hai nào.** Bản trước có sáu tuyến rút liên mạng
qua hai rollup; toàn bộ phần đó (hợp đồng, thông điệp, test, tài liệu) **đã bị xoá**: nó nhân
đôi bề mặt audit và buộc người dùng tin vào sequencer/bridge tập trung của hai rollup — một
niềm tin không thể chứng minh bằng code trong repo này.

Đây là **lab**, không phải bản phát hành: `pool/release-policy.mjs → releaseAllowed: false`,
`scripts/build-pool-wasm.sh` chỉ chấp nhận `--legacy-devnet`, và proof hiện tại là statement
`not-before` (join-split 2-vào/2-ra) của NON-OS, không phải statement riêng của HCMTrail.
Đọc [SECURITY.md](SECURITY.md) trước khi dùng với tiền thật.

## Kiến trúc sáu lớp (đối chiếu tornado-core)

| Lớp | Tornado Cash | Repo này | Trạng thái |
| --- | --- | --- | --- |
| 1. Hợp đồng | `contracts/Tornado.sol`, `ETHTornado.sol`, `MerkleTreeWithHistory.sol` | [`contracts/ethereum/`](contracts/ethereum) `EthShieldedPool`, `EthPoolState`, `EthFeeStaking`, `HcmtToken` + [`contracts/vault/`](contracts/vault) note tree/deposits | ✅ viết + test |
| 1b. Bảng rút | (không có) | [`pool/board.mjs`](pool/board.mjs) + `reserve`/`executeBatch`: mỗi bảng **3–30 ghế**, cùng mệnh giá, cùng net, relayer tự chi khi đầy — [docs/ETH-BOARD.md](docs/ETH-BOARD.md) | ✅ 13 test |
| 2. Circuit/AIR | `circuits/withdraw.circom`, `merkleTree.circom` (Circom) | **Rust AIR upstream** (`STARKs/stark_proofs/src/shield/join/*`) — **không vendor source**, chỉ vendor chương trình đã biên dịch | ⚠️ dùng của NON-OS |
| 3. Verifier chương trình | `contracts/Verifier.sol` (snarkjs sinh) | [`contracts/vendor/nonos/`](contracts/vendor/nonos) `StarkProofReader`, `NbStraightEvaluatorAt`, `WalkNb_A`, `chunk0..2.hex` + [`contracts/vault/NativeStark.sol`](contracts/vault/NativeStark.sol) (ghim image/params/offset) | ✅ vendored MIT, ghim hash |
| 4. Chương trình + vector | — | [`contracts/vendor/nonos/spec/not-before/`](contracts/vendor/nonos/spec/not-before): `program.bin`, `image.bin`, `blob0/1.bin`, `params.json`, và **một proof thật 94,7 KB** + `request/publics` | ✅ commit, `npm run check:stark` |
| 5. Prover | `src/` + snarkjs | [`pool/prover-wasm.rs`](pool/prover-wasm.rs) (shim Rust 57 dòng) + [`pool/wasm.mjs`](pool/wasm.mjs) + [`apps/eth-pool/proof-worker.mjs`](../apps/eth-pool/proof-worker.mjs) (Web Worker, ở gốc repo) | ✅ **CI build + ghim hash** — `prover.wasm` 768.261 B, sha256 `8478b5b0…89f0`, build lại hai lần phải trùng; không nằm trong git |
| 6. Client/CLI | `src/cli.js`, `config.js` | [`pool/`](pool) (`protocol.mjs`, `local.mjs`, `view.mjs`, `keeper`, `relayer`, `cli.mjs`) + UI ở gốc repo [`apps/eth-pool/`](../apps/eth-pool) | ✅ module + CLI (`npx hcmtrail`) |
| 7. Test/Deploy | `test/`, `migrations/` | [`test/`](test) (37 test JS + fixtures), [`audit/solidity/`](audit/solidity) (24 test Forge), `scripts/build-vault.mjs` | ✅; deploy thật chưa có |

Khác biệt cốt lõi so với Tornado: Tornado commit **source circuit** và Verifier do snarkjs
sinh. Ở đây source circuit nằm ở repo Rust riêng (AGPL-3.0), repo này chỉ commit **chương
trình đã biên dịch + vector**, nên nhìn vào repo không thấy `*.circom` tương ứng — xem
[LICENSES.md](LICENSES.md) và [docs/HANDOFF-STARK.md](docs/HANDOFF-STARK.md).

## Cây thư mục thật

```
contracts/
  ethereum/   EthShieldedPool · EthPoolState · EthFeeStaking · HcmtToken
  vault/      NativeNoteDeposits · NativeNoteTree · NativeStark
  vendor/nonos/  verifier MIT + chunk0..2.hex + spec/not-before (chương trình + vector)
  contracts/research/stark256/  FRI nghiên cứu (không dùng cho tiền thật)
pool/         protocol · local · view · keeper · relayer · cli · release-policy · wasm · prover-wasm.rs
# (gốc repo, ngoài thư mục này)
apps/eth-pool/  proof-worker.mjs (Web Worker, 18 dòng) + pool.mjs + index.html
test/         *.test.mjs (37: pool, board, staking, token, relayer, 256-FRI, note-tree, cli, preview) + fixtures/*.sol
audit/        solidity/ (24 test Forge, 3 campaign) + CHECKLIST.md + medusa/echidna config
docs/         AUDIT-SOLIDITY · HANDOFF-STARK · HANDOVER · ETH-POOL · ETH-FEE-STAKING · …
scripts/      build-vault.mjs (npm solc) · build-pool-wasm.sh (rustc 1.88.0) · check-stark-pins
```

## Chạy

```bash
npm i
npm run build:pool:legacy      # 30.640 B init+args · 16.248 B runtime · 8.843 B staking
npm test                       # 37/37 (đã đo: ~115 s)
npm run check:stark            # sha256 mọi pin + đối chiếu 37 word, không cần toolchain
```

Lệnh nhanh (offline, không cần RPC):

```bash
npx hcmtrail quote 0.25                          # phí 9 bps + cách chia note
npx hcmtrail note --amount 0.02 --chain-id 31337 --pool 0x…
npx hcmtrail check --key hceth3.… --chain-id 31337 --pool 0x…
npx hcmtrail board --rpc <url> --pool 0x…         # bảng rút, xếp theo độ đầy
npx hcmtrail seats                               # 3..30 ghế
npx hcmtrail prover                              # wasm có sẵn hay phải build
npx hcmtrail pins                                # = npm run check:stark
npx hcmtrail status --rpc <url> --pool 0x…       # cần RPC
```

Tuỳ chọn (cần cài thêm):

```bash
# 24 test Solidity (cần Foundry + solc 0.8.24)
forge test --root . --match-path 'audit/solidity/*' --no-match-contract '^StatefulInvariantTest$'

# proof thật end-to-end (cần rustc 1.88.0 + wasm32-unknown-unknown)
npm run build:pool:legacy:wasm
npm run test:pool:key          # ~330 s, proof ~95 KB, withdraw ~8,2 M gas

# prover trong Chromium thật (cần playwright-core + @sparticuz/chromium)
PROVER_BROWSER=1 CHROMIUM_LIBS=<dir chứa libnss3.so> npm run test:prover:browser
```

## Trạng thái và giới hạn

- Solidity: **24 test Forge + 37 test JS**. Coverage từng đo 87,5% (75/83 hàm, 513/586 dòng)
  *trước* khi bỏ phần liên mạng; chưa đo lại vì sandbox bàn giao không có Foundry.
- Bảng rút: 3–30 ghế, mỗi bảng một mệnh giá; **6 ghế 1,1 ETH = 309.773 gas**,
  **30 ghế 0,1 ETH = 1.262.981 gas** trong một giao dịch. Một ví lấp được cả bảng —
  chain không phân biệt được với 6 người, nên UI chỉ hiện "ghế", không hiện "người"
  ([docs/ETH-BOARD.md](docs/ETH-BOARD.md)). Bảng một mình thì sống **1 tuần** rồi tự hoàn;
  có **từ 2 ghế trở lên thì không hạn**, và ai cũng bấm rời được bất cứ lúc nào (ghế bị rút
  khỏi hàng đợi, hạn đặt lại khi còn dưới 2 ghế).
- Hồ sơ gas: `hash2` **153.790** gas, nạp **4,71 M** (tự gộp cây), reserve **0,81 M**,
  hoàn vé **0,10 M**, `commitRoot` 2 lá **4,35 M**, rút với proof thật **4.086.837**
  (trước khi gộp cây: 8.238.300), chi 3 ghế **190.875**, chi 30 ghế **1.262.981**. Chèn lá
  giờ chỉ tốn phần carries, 32 phép băm dồn vào một lần `commitRoot` cho mọi lá — nên giao
  dịch của người dùng không còn bị cây Merkle chi phối. Join chắc chắn revert (trùng địa chỉ
  nhận) tốn **61.350** gas thay vì ~5 M: kiểm tra trước khi hash.
- F-7 **đã sửa**: root chỉ sống 100 lần publish (giống Tornado), proof trên root cũ bị
  `UnknownRoot`. Runtime pool sau khi bỏ liên mạng và gộp cây theo lô còn **16.248 B**, cách trần EIP-170
  (24.576 B) **8.328 B** — có chỗ cho tính năng mới, nhưng vẫn phải đo lại trước mỗi commit.
- zk-STARK: verifier + chương trình + vector đã ghim và kiểm bằng hash; prover phải tự build.
- Gas đã tối ưu: rút **4.037.640–4.107.790 gas** với proof 93.096–96.488 B (trước đây
  8.238.300), nhờ chèn lá theo lô + `commitRoot()` permissionless; đánh đổi là note tiền dư chờ
  một lần gộp. Gas đi theo kích thước proof (~20 gas/byte), không theo hợp đồng.
- **Chưa có**: statement riêng cho HCMTrail (batch clearing + luật 9 bps),
  `notAfter` cho proof (F-9), chạy Echidna/Medusa, test trên
  chain thật, audit độc lập. Hợp đồng chỉ chấp nhận chain ID lab `31337`; mọi chain ID công
  khai (1, 11155111, …) bị từ chối ngay trong constructor.
- Chi tiết: [docs/AUDIT-SOLIDITY.md](docs/AUDIT-SOLIDITY.md),
  [audit/CHECKLIST.md](audit/CHECKLIST.md), [docs/HANDOVER.md](docs/HANDOVER.md).

## Tài liệu

[Bảng rút](docs/ETH-BOARD.md) · [Runbook khoá note](docs/ETH-POOL.md) ·
[Staking](docs/ETH-FEE-STAKING.md) · [Relayer + lô 20 địa chỉ](docs/ETH-RELAYER.md) ·
[Verifier pins](docs/VAULTS.md) · [HCFR v2 nghiên cứu](docs/ETH-POOL-STARK256.md) ·
[Bàn giao](docs/HANDOVER.md) · [Cần gì để dựng mixer](docs/BUILD-A-MIXER.md) ·
[Whitepaper](docs/WHITEPAPER.eth-pool.vi.md)
