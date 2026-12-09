# Toolchain: what is blocked, and the four channels that are not

Snapshot 2026-11-18. Everything below was executed end-to-end from an empty home
directory: the bootstrap takes ~50 s on a cold npm cache and ends with rustc 1.88.0,
cargo 1.88.0, std for `x86_64` + `wasm32`, forge/cast 1.7.1, solc 0.8.24 and
Echidna 2.0.2 installed, `cargo test --offline` green and the two Solidity suites green.

```bash
bash docs/toolchain-bootstrap.sh        # installs into ~/.local/pqtools
source ~/.local/pqtools/env.sh          # in every new shell
```

## 1. The rule

Direct downloads fail. Do not fight it — route every artefact through a registry that is
reachable and that hashes what it serves.

| Blocked | Reachable substitute |
|---|---|
| `static.rust-lang.org`, `sh.rustup.rs` | npm packages `@rustbin/*` (official dist re-packed) |
| `crates.io`, `index.crates.io` | none needed — this repo has **zero** crate dependencies, so `cargo --offline` builds it |
| GitHub **release assets**, Actions artefacts | npm/PyPI packages that embed the same binary |
| `binaries.soliditylang.org` | `git clone` of `ethereum/solc-bin` (the official binary repo) + sparse checkout |
| `deb.debian.org` (so no apt) | everything lives under `$HOME` or `/tmp` |

Reachable: `registry.npmjs.org`, `pypi.org`, `files.pythonhosted.org`, `github.com`,
`codeload.github.com`, `api.github.com`.

## 2. Rust without rustup

The official `rustc`/`cargo`/`rust-std` dist tarballs are published on npm as
`@rustbin/<component>-<version>-<target>`. Each tarball contains the stock
rust-installer `install.sh`, so assembly is one flag, not hand-copied sysroots:

```bash
npm pack @rustbin/rustc-1.88.0-x86_64-unknown-linux-gnu
npm pack @rustbin/cargo-1.88.0-x86_64-unknown-linux-gnu
npm pack @rustbin/rust-std-1.88.0-x86_64-unknown-linux-gnu
npm pack @rustbin/rust-std-1.88.0-wasm32-unknown-unknown
# extract each, then:
package/install.sh --prefix=$HOME/.local/pqtools/rust/sysroot --disable-ldconfig
```

Total ~217 MB of tarballs. Integrity: npm verifies the publisher's sha512, and the
**rustc commit hash must read `6b00bc388`** for 1.88.0 — check it against the official
release notes. `docs/toolchain-bootstrap.sh` does that check automatically and refuses to
pretend it passed if it did not.

## 3. Foundry without `foundryup`

```bash
npm install --prefix ~/.local/pqtools/foundry @foundry-rs/forge @foundry-rs/cast
# binaries:
#   .../node_modules/@foundry-rs/forge-linux-amd64/bin/forge
#   .../node_modules/@foundry-rs/cast-linux-amd64/bin/cast
```

`forge` needs a solc; `foundry.toml` pins `0.8.24`, and `--use $SOLC` overrides whatever it
would otherwise try to download.

## 4. solc without `binaries.soliditylang.org`

```bash
git clone --depth 1 --filter=blob:none --sparse https://github.com/ethereum/solc-bin
git -C solc-bin sparse-checkout set linux-amd64
chmod +x solc-bin/linux-amd64/solc-linux-amd64-v0.8.24+commit.e11b9ed9
```

The filename carries the compiler commit hash, which is the same identifier the official
release list uses — that is your integrity check.

## 5. Python crypto stack (all wheels, no compiler)

```bash
pip install pycryptodome sympy galois cryptography pynacl ecdsa base58 pqcrypto
```

| Package | Used for |
|---|---|
| `hashlib` (stdlib) | BLAKE2b-512 **with `person=`** — the source of every pinned KAT in `circuit/` |
| `galois`, `sympy` | tower-field and number-theory cross-checks against `fp8.rs` |
| `pycryptodome`, `cryptography` | AES-256-GCM / ChaCha20-Poly1305 for the note client, plus independent BLAKE2b |
| `pqcrypto` | ML-KEM / ML-DSA / SPHINCS+ reference vectors (wheels for all three) |
| `pynacl`, `ecdsa`, `base58` | curve and encoding cross-checks |

Rule that has already bitten us: **never invent a test vector** — compute it here first.

## 6. Air-gapped transfer

```bash
# on a machine with access
pip download --no-deps -d wheels/ pycryptodome galois pqcrypto
npm pack @rustbin/rustc-1.88.0-x86_64-unknown-linux-gnu   # + the other three
cargo vendor                                               # only if a crate ever needs deps
# on the blocked machine
pip install --no-index --find-links wheels/ pycryptodome galois pqcrypto
npm install ./rustbin-rustc-1.88.0-*.tgz
```

## 7. If you must use rustup / a plain GitHub asset

Two escape hatches, in decreasing order of trustworthiness:

1. **Mirror the dist server** (third-party but widely used, TLS):
   ```bash
   export RUSTUP_DIST_SERVER=https://rsproxy.cn
   export RUSTUP_UPDATE_ROOT=https://rsproxy.cn/rustup
   curl -sSf https://rsproxy.cn/rustup-init.sh | sh
   ```
   Cargo equivalent, `~/.cargo/config.toml`:
   ```toml
   [source.crates-io]
   replace-with = "mirror"
   [source.mirror]
   registry = "sparse+https://rsproxy.cn/index/"
   [registries.mirror]
   index = "sparse+https://rsproxy.cn/index/"
   ```
   Alternatives: `mirrors.tuna.tsinghua.edu.cn/rustup`, `mirrors.ustc.edu.cn/rust-static`,
   `mirrors.sjtug.sjtu.edu.cn`. All of them are **someone else's copy of the toolchain** —
   treat them as untrusted and verify the rustc commit hash and, where available, the
   signature.

2. **Proxy a release asset** (`ghproxy`-style prefix, e.g.
   `https://ghproxy.net/https://github.com/owner/repo/releases/download/…`). This is a
   plain TLS-terminating middleman: it can serve you a different binary. Only use it for
   public tooling, and only with an out-of-band hash (`sha256sum` compared against the
   value published in the project's own repo or notes). Never route a token, a private
   repo, or anything you sign through it.

## 8. What is *not* a workaround

- Building rustc from GitHub sources: the bootstrap `stage0` compiler comes from
  `static.rust-lang.org`. Dead end.
- `apt-get install rustc`: Debian mirrors are blocked, and the packaged compiler is old
  enough to fail the 2021-edition + wasm32 combination used here.
- Copying a toolchain between `/tmp` and `$HOME` and expecting it to survive: `/tmp` is not
  preserved across sessions. `$HOME/.local/pqtools` is; that is why `ROOT` defaults there.

## 9. The `wasm32` target does arrive — and how to prove it

The bootstrap installs `rust-std-1.88.0-wasm32-unknown-unknown` as a *separate* component. When
that one `npm pack` step is missed (or interrupted), the sysroot still looks healthy:

```console
$ rustc --version                       # rustc 1.88.0 (6b00bc388 2025-06-23)
$ ls ~/.local/pqtools/rust/sysroot/lib/rustlib/
components  etc  install.log  manifest-cargo  manifest-rust-std-x86_64-…  rust-installer-version
```

No target directories at all — the host std was linked into the sysroot directly, so the missing
wasm32 std is invisible until something tries to build for it. A document in this repository
once recorded "the sysroot has no targets" from exactly that state; the correct reading was "this
install skipped one component". Re-run the Rust section of `docs/toolchain-bootstrap.sh` and:

```console
$ ls ~/.local/pqtools/rust/sysroot/lib/rustlib/
manifest-rust-std-wasm32-unknown-unknown  wasm32-unknown-unknown  x86_64-unknown-linux-gnu  …
$ cd circuit && cargo build --offline --release --target wasm32-unknown-unknown
    Finished `release` profile [optimized] target(s) in 5.23s
$ ls -l target/wasm32-unknown-unknown/release/hcmtrail_circuit.wasm
-rwxr-xr-x 1 user user 106034 … hcmtrail_circuit.wasm
```

`rustc --print target-list` proves nothing here — it lists targets the compiler *knows about*,
not ones it can link. The only test is a build, and the module is only tested once it runs; see
`circuit/tools/wasm_parity.mjs`. `crate-type = ["rlib", "cdylib"]` in `circuit/Cargo.toml` is
what makes that build emit a loadable module instead of an rlib nobody can instantiate.
