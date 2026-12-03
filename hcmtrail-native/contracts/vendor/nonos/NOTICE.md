# NON-OS/L1-Shield (MIT)

The Solidity import closure and `chunk0.hex` through `chunk2.hex` are copied verbatim from [NON-OS/L1-Shield at `9d17ad969812ed953143e5d832816a3e20dc7834`](https://github.com/NON-OS/L1-Shield/tree/9d17ad969812ed953143e5d832816a3e20dc7834), `contracts/shield/` and `spec/not-before/`. See [LICENSE](LICENSE). The chunks are generated evaluator runtime code (not user proofs or keys); `NbStraightEvaluatorAt.sol` pins their hashes.

Only shape A of the NotBefore statement, the verifier dependencies and the note-tree hasher are used. The upstream pool, administrator, policies, routers and attestation adapter are **not** part of the executable vault. The corresponding prover and AIR sources are separately available under AGPL-3.0-or-later in [NON-OS/STARKs](https://github.com/NON-OS/STARKs/tree/a47d23ae969e23b5f841e30b49a1d483a80a6b02). Neither project has been independently audited here.

## `spec/not-before/` (cùng commit, cùng license MIT)

`params.json`, `meta.json`, `image.bin`, `program.bin`, `blob0.bin`, `blob1.bin` và
`transfer-eth-shape1/{request,publics}.json` + `proof.bin` được copy nguyên văn từ
[`spec/not-before/`](https://github.com/NON-OS/L1-Shield/tree/9d17ad969812ed953143e5d832816a3e20dc7834/spec/not-before).
Đây là chương trình STARK đã biên dịch cho statement join-split 2-vào/2-ra (shape A) và một
vector thật (proof 94.760 B) để kiểm offline, không cần prover.

`node scripts/check-stark-pins.mjs` kiểm sha256 của toàn bộ bộ này và của `chunk*.hex`, so
`STARK_IMAGE`/`STARK_PARAMS` trong `NativeStark.sol`, và đối chiếu 37 word công khai với
`request.json`. Chạy lệnh đó trước khi tin bất kỳ con số nào trong tài liệu.
