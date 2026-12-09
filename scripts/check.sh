#!/usr/bin/env bash
# Controles voor Pixelplein. Draai vanaf elke plek in de repo.
#
#   scripts/check.sh --snel   migraties, fmt, clippy (ook voor wasm), tests en rooktest; tijdens het werk
#   scripts/check.sh          alles, met cargo audit en de trunk-releasebuild; vlak voor het mergen
#
# SKIP_TRUNK=1 betekent hetzelfde als --snel (voor oude gewoontes).
# Staat er minder dan PIXELPLEIN_MIN_VRIJ_GB (standaard 4) GB vrij, dan
# ruimt het script eerst target/ op, zodat de schijf niet volloopt.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

SNEL=0
for arg in "$@"; do
  case "$arg" in
    --snel | --fast) SNEL=1 ;;
    -h | --help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Onbekende optie: $arg (probeer --help)" >&2; exit 2 ;;
  esac
done
[[ "${SKIP_TRUNK:-0}" == "1" ]] && SNEL=1

BEGIN=$(date +%s)
step() { printf '\n==> %s  (%ss)\n' "$*" "$(($(date +%s) - BEGIN))"; }

vrij_gb=$(df -Pk . | awk 'NR==2 { print int($4 / 1048576) }')
if (( vrij_gb < ${PIXELPLEIN_MIN_VRIJ_GB:-4} )); then
  step "Nog maar ${vrij_gb} GB vrij: target/ opruimen"
  cargo clean
fi

step "migratienummers"
scripts/migraties.sh

# Server en client hebben elk één testbinary (tests/integratie/); een los
# bestand in tests/ linkt heel Bevy of de server nog een keer.
step "geen losse testbinaries"
losse=$(find crates/server/tests crates/client/tests -maxdepth 1 -name '*.rs' 2>/dev/null || true)
if [[ -n "$losse" ]]; then
  printf 'Zet deze tests in tests/integratie/ en voeg ze toe aan main.rs:\n%s\n' "$losse" >&2
  exit 1
fi

step "cargo fmt --check"
cargo fmt --all --check

step "cargo clippy (-D warnings)"
cargo clippy --workspace --all-targets -- -D warnings

# Controleert de wasm-kant van de client (cfg(target_arch = "wasm32")) zonder
# hem te bouwen: veel sneller dan een echte wasm-build.
step "cargo clippy voor wasm32 (client)"
cargo clippy -p pixelplein-client --target wasm32-unknown-unknown -- -D warnings

step "cargo test"
cargo test --workspace

step "server start op een lege database"
cargo build -p pixelplein-server
scripts/rooktest.sh target/debug/pixelplein-server

if [[ "$SNEL" != "1" ]]; then
  # Bekende lekken (RustSec) in Cargo.lock. Een waarschuwing (bijvoorbeeld
  # een crate zonder onderhoud) laat hem niet falen, een lek wel.
  step "cargo audit"
  if command -v cargo-audit >/dev/null; then
    cargo audit --quiet
  else
    echo "cargo-audit ontbreekt (scripts/cloud-setup.sh installeert hem); overgeslagen."
  fi

  # Bouwt de client echt naar wasm (met fat LTO en wasm-opt), precies zoals
  # de uitrol dat doet.
  step "trunk build --release"
  trunk build --release
fi

if [[ "$SNEL" == "1" ]]; then
  printf '\nSnelle controles groen in %ss. Draai vlak voor het mergen scripts/check.sh zonder --snel.\n' "$(($(date +%s) - BEGIN))"
else
  printf '\nAlle controles groen in %ss.\n' "$(($(date +%s) - BEGIN))"
fi
