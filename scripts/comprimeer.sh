#!/usr/bin/env bash
# Zet naast elk groot bestand in dist/ een gecomprimeerde versie (.br en
# .gz). De server stuurt die mee aan browsers die erom vragen (ServeDir
# met precompressed_br/precompressed_gzip), zodat de wasm van ~38 MB als
# ~6 MB over de lijn gaat. Draai na `trunk build --release`.
#
#   scripts/comprimeer.sh [map]     # standaard: dist
#
# Nodig: gzip, en brotli (het programma) voor .br. Zonder brotli komt er
# alleen .gz; dat werkt ook, maar is ruim anderhalf keer zo groot.
set -euo pipefail
dir="${1:-$(git rev-parse --show-toplevel 2>/dev/null || pwd)/dist}"
[[ -d "$dir" ]] || { echo "Geen map $dir: eerst trunk build --release." >&2; exit 1; }

heeft_brotli=0
command -v brotli >/dev/null && heeft_brotli=1
[[ $heeft_brotli == 1 ]] || echo "Let op: brotli niet gevonden, alleen gzip." >&2

shopt -s nullglob
for f in "$dir"/*.wasm "$dir"/*.js "$dir"/*.mjs "$dir"/*.html; do
  gzip -9 -k -f -n "$f"
  [[ $heeft_brotli == 1 ]] && brotli -q 11 -k -f "$f"
  grootte() { [[ -f $1 ]] && wc -c <"$1" | tr -d ' ' || echo -; }
  printf '%-48s %10s  gz %10s  br %10s\n' "$(basename "$f")" "$(grootte "$f")" \
    "$(grootte "$f.gz")" "$(grootte "$f.br")"
done
