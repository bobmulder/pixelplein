#!/usr/bin/env bash
# Zet een verse (cloud)machine klaar om Pixelplein te bouwen en te testen.
# Bedoeld als setupscript van de Claude Code-cloudomgeving, maar werkt ook
# op elke Debian/Ubuntu-machine. Draait als root of met sudo; mag vaker
# draaien: wat er al is, wordt overgeslagen.
#
#   bash scripts/cloud-setup.sh
#
# Installeert: de Bevy-systeembibliotheken, de Rust-toolchain met het
# wasm32-doel (uit rust-toolchain.toml), trunk, wasm-bindgen en wasm-opt.
# Daarna haalt `cargo fetch` alle crates alvast op.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

TRUNK_VERSION=0.22.2
BINARYEN_VERSION=131
AUDIT_VERSION=0.23.0
BIN=/usr/local/bin

step() { printf '\n==> %s\n' "$*"; }
SUDO=""
if [[ $(id -u) -ne 0 ]]; then SUDO=sudo; fi

step "Systeembibliotheken voor Bevy"
PAKKETTEN=(pkg-config libudev-dev libasound2-dev libwayland-dev libxkbcommon-dev brotli)
if ! dpkg -s "${PAKKETTEN[@]}" >/dev/null 2>&1; then
  $SUDO apt-get update -qq
  DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y -qq --no-install-recommends "${PAKKETTEN[@]}"
fi

step "Rust-toolchain en wasm32-doel (rust-toolchain.toml)"
rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install
rustup show active-toolchain

# Haalt een release-tarball op en zet één bestand in $BIN.
haal() { # url, pad-in-tarball, naam
  local tmp
  tmp=$(mktemp -d)
  curl -sSfL "$1" | tar -xz -C "$tmp"
  $SUDO install -m 0755 "$tmp/$2" "$BIN/$3"
  rm -rf "$tmp"
}

step "trunk $TRUNK_VERSION"
if ! trunk --version 2>/dev/null | grep -q "$TRUNK_VERSION"; then
  haal "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz" trunk trunk
fi
trunk --version

# Trunk gebruikt een wasm-bindgen in PATH als de versie gelijk is aan die in
# Cargo.lock; anders haalt het hem bij elke verse machine opnieuw op.
WB_VERSION=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')
step "wasm-bindgen $WB_VERSION"
if ! wasm-bindgen --version 2>/dev/null | grep -q "$WB_VERSION"; then
  haal "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WB_VERSION}/wasm-bindgen-${WB_VERSION}-x86_64-unknown-linux-musl.tar.gz" \
    "wasm-bindgen-${WB_VERSION}-x86_64-unknown-linux-musl/wasm-bindgen" wasm-bindgen
fi
wasm-bindgen --version

# Dezelfde versie die trunk $TRUNK_VERSION zelf zou ophalen, zodat het deze pakt.
step "wasm-opt (binaryen $BINARYEN_VERSION)"
if ! wasm-opt --version 2>/dev/null | grep -q "version $BINARYEN_VERSION"; then
  tmp=$(mktemp -d)
  curl -sSfL "https://github.com/WebAssembly/binaryen/releases/download/version_${BINARYEN_VERSION}/binaryen-version_${BINARYEN_VERSION}-x86_64-linux.tar.gz" \
    | tar -xz -C "$tmp"
  $SUDO install -m 0755 "$tmp/binaryen-version_${BINARYEN_VERSION}/bin/wasm-opt" "$BIN/wasm-opt"
  rm -rf "$tmp"
fi
wasm-opt --version

# Zoekt bekende lekken in de afhankelijkheden; scripts/check.sh draait hem.
step "cargo-audit $AUDIT_VERSION"
if ! cargo-audit --version 2>/dev/null | grep -q "$AUDIT_VERSION"; then
  haal "https://github.com/rustsec/rustsec/releases/download/cargo-audit%2Fv${AUDIT_VERSION}/cargo-audit-x86_64-unknown-linux-musl-v${AUDIT_VERSION}.tgz" \
    "cargo-audit-x86_64-unknown-linux-musl-v${AUDIT_VERSION}/cargo-audit" cargo-audit
fi
cargo-audit --version

step "cargo fetch"
cargo fetch --locked

printf '\nKlaar. Snelle controle: scripts/check.sh --snel\n'
