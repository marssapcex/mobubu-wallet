# HCMTrail ETH Vault V3 — lab

Pool ETH native có note riêng tư, phí **9 bps**, chạy trên ba làn lab (Ethereum `31337`,
Arbitrum `31338`, Base `31339`), cộng staking HCMT và relayer có cap. Proof là **zk-STARK**
(Goldilocks, không trusted setup), verifier Solidity kiểm trên chain, prover chạy off-chain
trong Web Worker.

Đây là **lab**, không phải bản phát hành: `pool/release-policy.mjs → releaseAllowed: false`,
`scripts/build-pool-wasm.sh` chỉ chấp nhận `--legacy-devnet`, và proof hiện tại là statement
`not-before` (join-split 2-vào/2-ra) của NON-OS, không phải statement riêng của HCMTrail.
Đọc [SECURITY.md](SECURITY.md) trước khi dùng với tiền thật.

## Kiến trúc sáu lớp (đối chiếu tornado-core)

| Lớp | Tornado Cash | Repo này | Trạng thái |
| --- | --- | --- | --- |
| 1. Hợp đồng | `contracts/Tornado.sol`, `ETHTornado.sol`, `MerkleTreeWithHistory.sol` | [`contracts/ethereum/`](contracts/ethereum) `EthShieldedPool`, `EthPoolState`, `EthNetworkState`, `EthFeeStaking`, `HcmtToken`, `RollupMessageTransport` + [`contracts/vault/`](contracts/vault) note tree/deposits | ✅ viết + test |
| 1b. Bảng rút | (không có) | [`pool/board.mjs`](pool/board.mjs) + `reserve`/`executeBatch`: mỗi bảng **3–30 ghế**, cùng mệnh giá, cùng net, relayer tự chi khi đầy — [docs/ETH-BOARD.md](docs/ETH-BOARD.md) | ✅ 5 test |
| 2. Circuit/AIR | `circuits/withdraw.circom`, `merkleTree.circom` (Circom) | **Rust AIR upstream** (`STARKs/stark_proofs/src/shield/join/*`) — **không vendor source**, chỉ vendor chương trình đã biên dịch | ⚠️ dùng của NON-OS |
| 3. Verifier chương trình | `contracts/Verifier.sol` (snarkjs sinh) | [`contracts/vendor/nonos/`](contracts/vendor/nonos) `StarkProofReader`, `NbStraightEvaluatorAt`, `WalkNb_A`, `chunk0..2.hex` + [`contracts/vault/NativeStark.sol`](contracts/vault/NativeStark.sol) (ghim image/params/offset) | ✅ vendored MIT, ghim hash |
| 4. Chương trình + vector | — | [`contracts/vendor/nonos/spec/not-before/`](contracts/vendor/nonos/spec/not-before): `program.bin`, `image.bin`, `blob0/1.bin`, `params.json`, và **một proof thật 94,7 KB** + `request/publics` | ✅ commit, `npm run check:stark` |
| 5. Prover | `src/` + snarkjs | [`pool/prover-wasm.rs`](pool/prover-wasm.rs) (shim Rust 57 dòng) + [`pool/wasm.mjs`](pool/wasm.mjs) + [`apps/eth-pool/proof-worker.mjs`](../apps/eth-pool/proof-worker.mjs) (Web Worker, ở gốc repo) | ⚠️ **`prover.wasm` không nằm trong git** — build cần rustc 1.88.0 |
| 6. Client/CLI | `src/cli.js`, `config.js` | [`pool/`](pool) (`protocol.mjs`, `local.mjs`, `view.mjs`, `keeper`, `relayer`, `cli.mjs`) + UI ở gốc repo [`apps/eth-pool/`](../apps/eth-pool) | ✅ module + CLI (`npx hcmtrail`) |
| 7. Test/Deploy | `test/`, `migrations/` | [`test/`](test) (28 test JS + fixtures), [`audit/solidity/`](audit/solidity) (34 test Forge), `scripts/build-vault.mjs` | ✅; deploy thật chưa có |

Khác biệt cốt lõi so với Tornado: Tornado commit **source circuit** và Verifier do snarkjs
sinh. Ở đây source circuit nằm ở repo Rust riêng (AGPL-3.0), repo này chỉ commit **chương
trình đã biên dịch + vector**, nên nhìn vào repo không thấy `*.circom` tương ứng — xem
[LICENSES.md](LICENSES.md) và [docs/HANDOFF-STARK.md](docs/HANDOFF-STARK.md).

## Cây thư mục thật

```
contracts/
  ethereum/   EthShieldedPool · EthPoolState · EthNetworkState · EthFeeStaking · HcmtToken
              RollupMessageTransport
  vault/      NativeNoteDeposits · NativeNoteTree · NativeStark
  vendor/nonos/  verifier MIT + chunk0..2.hex + spec/not-before (chương trình + vector)
  research/stark256/  FRI nghiên cứu (không dùng cho tiền thật)
pool/         protocol · local · view · keeper · relayer · cli · release-policy · wasm · prover-wasm.rs
# (gốc repo, ngoài thư mục này)
apps/eth-pool/  proof-worker.mjs (Web Worker, 18 dòng) + pool.mjs + index.html
test/         *.test.mjs (28: pool, staking, token, relayer, clearing, 256-FRI, note-tree, cli) + fixtures/*.sol
audit/        solidity/ (34 test Forge, 3 campaign) + CHECKLIST.md + medusa/echidna config
docs/         AUDIT-SOLIDITY · HANDOFF-STARK · HANDOVER · ETH-POOL · ETH-FEE-STAKING · …
scripts/      build-vault.mjs (npm solc) · build-pool-wasm.sh (rustc 1.88.0) · check-stark-pins
```

## Chạy

```bash
npm i
npm run build:pool:legacy      # 40.957 B init+args · 24.504 B runtime · 8.731 B staking
npm test                       # 41/41 (đã đo: ~150–190 s)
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
# 34 test Solidity (cần Foundry + solc 0.8.24)
forge test --root . --match-path 'audit/solidity/*' --no-match-contract '^StatefulInvariantTest$'

# proof thật end-to-end (cần rustc 1.88.0 + wasm32-unknown-unknown)
npm run build:pool:legacy:wasm
npm run test:pool:key          # ~330 s, proof ~95 KB, withdraw ~8,2 M gas

# prover trong Chromium thật (cần playwright-core + @sparticuz/chromium)
PROVER_BROWSER=1 CHROMIUM_LIBS=<dir chứa libnss3.so> npm run test:prover:browser
```

## Trạng thái và giới hạn

- Solidity: **34 test Forge + 41 test JS**, coverage 75/83 hàm / 513/586 dòng (87,5%).
- Bảng rút: 3–30 ghế, mỗi bảng một mệnh giá; **6 ghế 1,1 ETH = 309.773 gas**,
  **30 ghế 0,1 ETH = 1.262.981 gas** trong một giao dịch. Một ví lấp được cả bảng —
  chain không phân biệt được với 6 người, nên UI chỉ hiện "ghế", không hiện "người"
  ([docs/ETH-BOARD.md](docs/ETH-BOARD.md)). Bảng một mình thì sống **1 tuần** rồi tự hoàn;
  có **từ 2 ghế trở lên thì không hạn**, và ai cũng bấm rời được bất cứ lúc nào (ghế bị rút
  khỏi hàng đợi, hạn đặt lại khi còn dưới 2 ghế).
- Hồ sơ gas: `hash2` **153.790** gas, nạp **4,73 M**, reserve **5,00 M**, hoàn vé **4,52 M**,
  chi 3 ghế **190.875**, chi 30 ghế **1.262.981**. Thao tác người dùng bị chi phối bởi cây
  Merkle 32 tầng chứ không phải verifier. Join chắc chắn revert (trùng địa chỉ nhận) giờ tốn
  **61.350** gas thay vì ~5 M: kiểm tra trước khi hash.
- F-7 **đã sửa**: root chỉ sống 100 lần publish (giống Tornado), proof trên root cũ bị
  `UnknownRoot`. Đổi lại runtime pool là **24.504 B**, chỉ còn **72 B** dưới trần EIP-170
  — mọi thay đổi tiếp theo phải đo lại kích thước trước khi thêm code.
- zk-STARK: verifier + chương trình + vector đã ghim và kiểm bằng hash; prover phải tự build.
- **Chưa có**: statement riêng cho HCMTrail (batch clearing + luật 9 bps), tối ưu gas
  (8,24 M → mục tiêu 3,86 M), hạn hoàn cho khoá cross-lane (F-3), `notAfter` cho proof
  (F-9), chạy Echidna/Medusa, test trên chain thật, audit độc lập.
- Chi tiết: [docs/AUDIT-SOLIDITY.md](docs/AUDIT-SOLIDITY.md),
  [audit/CHECKLIST.md](audit/CHECKLIST.md), [docs/HANDOVER.md](docs/HANDOVER.md).

## Tài liệu

[Bảng rút](docs/ETH-BOARD.md) · [Luồng sáu chiều](docs/ETH-CLEARING.md) · [Runbook khoá note](docs/ETH-POOL.md) ·
[Staking](docs/ETH-FEE-STAKING.md) · [Relayer + lô 20 địa chỉ](docs/ETH-RELAYER.md) ·
[Verifier pins](docs/VAULTS.md) · [HCFR v2 nghiên cứu](docs/ETH-POOL-STARK256.md) ·
[Bàn giao](docs/HANDOVER.md) · [Cần gì để dựng mixer](docs/BUILD-A-MIXER.md) ·
[Whitepaper](docs/WHITEPAPER.md)
