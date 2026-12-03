# Licenses

Repo này trộn ba giấy phép. Không gộp chúng thành một.

| Phần | License | Nguồn |
| --- | --- | --- |
| `contracts/ethereum/`, `contracts/vault/`, `pool/`, `apps/`, `test/`, `audit/`, `docs/` | **MIT** (theo repo) | HCMTrail |
| `contracts/vendor/nonos/**` (verifier, Poseidon, chunk, `spec/not-before/`) | **MIT** | [NON-OS/L1-Shield](https://github.com/NON-OS/L1-Shield) @ `9d17ad969812ed953143e5d832816a3e20dc7834`, xem `contracts/vendor/nonos/LICENSE` |
| Engine chứng minh (`nonos-stark`, `stark_proofs`, `nox_prover`) — **không** nằm trong repo, chỉ được biên dịch vào `prover.wasm` | **AGPL-3.0-or-later** | [NON-OS/STARKs](https://github.com/NON-OS/STARKs) @ `a47d23ae969e23b5f841e30b49a1d483a80a6b02` |

## Hệ quả cần biết trước khi thương mại hoá

`prover.wasm` là **tác phẩm phái sinh của mã AGPL-3.0**. Phân phối wasm đó (kể cả nhúng
trong app/web) kéo theo nghĩa vụ AGPL: phải cung cấp source tương ứng cho người nhận, và
AGPL áp cả khi chạy như dịch vụ mạng. Ba cách xử lý:

1. Chấp nhận AGPL cho phần prover (phát hành source prover kèm sản phẩm).
2. Giữ prover ở phía server của mình, không phân phối binary ra ngoài.
3. Viết lại proof system (không dùng NON-OS) — khi đó mọi pin/offset/vector trong repo phải
   làm lại, xem `docs/HANDOFF-STARK.md` mức 3.

Hợp đồng Solidity và verifier là MIT, không bị ràng buộc bởi AGPL.
