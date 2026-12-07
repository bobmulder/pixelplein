#!/usr/bin/env bash
# All checks a milestone PR must pass. Run from anywhere in the repo.
# Set SKIP_TRUNK=1 to skip the (slow) trunk release build.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

step() { printf '\n==> %s\n' "$*"; }

step "cargo fmt --check"
cargo fmt --all --check

step "cargo clippy (-D warnings)"
cargo clippy --workspace --all-targets -- -D warnings

step "cargo test"
cargo test --workspace

step "wasm32 build van de client"
cargo build -p pixelplein-client --target wasm32-unknown-unknown

if [[ "${SKIP_TRUNK:-0}" != "1" ]]; then
  step "trunk build --release"
  trunk build --release
fi

printf '\nAlle controles groen.\n'
