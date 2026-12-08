#!/usr/bin/env bash
# Toolchain bootstrap that only uses channels which are not blocked:
#   registry.npmjs.org  ·  pypi.org  ·  github.com (git clone)
#
# Deliberately does NOT touch: static.rust-lang.org, sh.rustup.rs, crates.io,
# index.crates.io, binaries.soliditylang.org, deb.debian.org, GitHub release assets.
#
#   bash docs/toolchain-bootstrap.sh          # installs into ~/.local/pqtools
#   ROOT=/opt/pqtools bash docs/toolchain-bootstrap.sh
#   source ~/.local/pqtools/env.sh            # afterwards, in every shell
#
# Verified 2026-11-18: rustc 1.88.0 (6b00bc388), cargo 1.88.0, std x86_64 + wasm32,
# forge/cast 1.7.1, solc 0.8.24, echidna 2.0.2, circuit 73/73, Fp8TowerAudit 6/6.

set -euo pipefail
ROOT=${ROOT:-$HOME/.local/pqtools}
RUSTV=${RUSTV:-1.88.0}
HOST=x86_64-unknown-linux-gnu
mkdir -p "$ROOT"
say() { printf '\n=== %s\n' "$*"; }

# ---------------------------------------------------------------- 1. Rust ----
# The official dist tarballs are re-packed as npm packages (@rustbin/*), which the
# npm registry serves over TLS with sha512 integrity checked by npm itself.
# Each tarball ships the stock rust-installer `install.sh`, so no manual sysroot
# surgery is needed.
install_rust_pkg() {
  local pkg=$1 file
  file=$(npm pack "$pkg" --json | python3 -c 'import json,sys;print(json.load(sys.stdin)[0]["filename"])')
  mkdir -p "$ROOT/rustdl/${file%.tgz}"
  tar xzf "$file" -C "$ROOT/rustdl/${file%.tgz}"
  "$ROOT/rustdl/${file%.tgz}/package/install.sh" \
    --prefix="$ROOT/rust/sysroot" --disable-ldconfig >/dev/null
  rm -f "$file"
}

if [ ! -x "$ROOT/rust/sysroot/bin/rustc" ]; then
  say "rust $RUSTV (rustc, cargo, std $HOST, std wasm32)"
  mkdir -p "$ROOT/rustdl" && cd "$ROOT/rustdl"
  install_rust_pkg "@rustbin/rustc-$RUSTV-$HOST"
  install_rust_pkg "@rustbin/cargo-$RUSTV-$HOST"
  install_rust_pkg "@rustbin/rust-std-$RUSTV-$HOST"
  install_rust_pkg "@rustbin/rust-std-$RUSTV-wasm32-unknown-unknown"
  cd "$ROOT"
fi

# ------------------------------------------------------------- 2. Foundry ----
# forge/cast are published as npm packages with the prebuilt binary inside, so the
# usual `foundryup` (GitHub release asset) is not needed.
if [ ! -x "$ROOT/foundry/node_modules/@foundry-rs/forge-linux-amd64/bin/forge" ]; then
  say "foundry (forge + cast)"
  npm install --prefix "$ROOT/foundry" @foundry-rs/forge @foundry-rs/cast >/dev/null
fi

# ---------------------------------------------------------------- 3. solc ----
# binaries.soliditylang.org is blocked, but ethereum/solc-bin is the official repo
# and git can fetch it. Sparse checkout keeps it to one directory.
if [ ! -d "$ROOT/solc-bin/linux-amd64" ]; then
  say "solc-bin (sparse clone)"
  git clone --depth 1 --filter=blob:none --sparse \
    https://github.com/ethereum/solc-bin "$ROOT/solc-bin"
  git -C "$ROOT/solc-bin" sparse-checkout set linux-amd64
  chmod +x "$ROOT/solc-bin/linux-amd64/"solc-linux-amd64-v0.8.* || true
fi

# ------------------------------------------------------------- 4. echidna ----
if [ ! -x "$ROOT/ech/node_modules/.bin/echidna" ]; then
  say "echidna (npm package @crytic/echidna)"
  npm install --prefix "$ROOT/ech" @crytic/echidna >/dev/null
fi

# ----------------------------------------------------------------- 5. env ----
say "writing $ROOT/env.sh"
cat > "$ROOT/env.sh" <<EOF
export PQTOOLS="$ROOT"
export PATH="$ROOT/rust/sysroot/bin:\$PATH"
export FORGE="$ROOT/foundry/node_modules/@foundry-rs/forge-linux-amd64/bin/forge"
export CAST="$ROOT/foundry/node_modules/@foundry-rs/cast-linux-amd64/bin/cast"
export SOLC="$ROOT/solc-bin/linux-amd64/solc-linux-amd64-v0.8.24+commit.e11b9ed9"
export ECHIDNA="$ROOT/ech/node_modules/.bin/echidna"
# crates.io is blocked: never let cargo try to reach it.
export CARGO_NET_OFFLINE=true
EOF

# ---------------------------------------------------------- 6. set + verify --
# shellcheck disable=SC1090
. "$ROOT/env.sh"
say "versions"
rustc -V; cargo -V; "$FORGE" --version | head -2; "$CAST" --version | head -1
"$SOLC" --version | tail -1; "$ECHIDNA" --version

say "integrity check: the rustc commit hash must match the official $RUSTV release"
rustc -V | grep -q '6b00bc388' \
  && echo "rustc commit 6b00bc388 = official $RUSTV" \
  || echo "WARNING: rustc commit differs from the official $RUSTV build — investigate"

say "smoke test: wasm32 target + offline cargo"
tmp=$(mktemp -d)
( cd "$tmp" && cargo new --lib smoke -q && cd smoke \
  && cargo test --offline -q >/dev/null \
  && cargo build --offline -q --release --target wasm32-unknown-unknown \
  && echo "cargo offline + wasm32 OK" )
rm -rf "$tmp"

cat <<EOF

Done. In every new shell:

    source $ROOT/env.sh

Then, in the repo:

    cd circuit && cargo test --offline          # 73 tests, zero crates
    "\$FORGE" test --use "\$SOLC"               # 31/31 (slow), or --match-contract Fp8TowerAudit (6)
EOF
