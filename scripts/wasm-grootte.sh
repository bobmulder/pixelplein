#!/usr/bin/env sh
# Trunk-hook na het bouwen (zie Trunk.toml): zet de echte grootte van de
# wasm in index.html, in <meta name="pixelplein-wasm-bytes">. Het laadscherm
# rekent daarmee de voortgang uit. Trunk geeft zelf de grootte van vóór
# wasm-opt door, en Content-Length zegt met compressie alleen hoe groot de
# gecomprimeerde download is.
set -eu
dir="${1:-${TRUNK_STAGING_DIR:?draai via trunk, of geef de map mee}}"
wasm="$(ls "$dir"/*_bg.wasm | head -n 1)"
bytes="$(wc -c <"$wasm" | tr -d ' ')"
sed "s|<meta name=\"pixelplein-wasm-bytes\" content=\"[0-9]*\"|<meta name=\"pixelplein-wasm-bytes\" content=\"$bytes\"|" \
  "$dir/index.html" >"$dir/index.html.nieuw"
grep -q "content=\"$bytes\"" "$dir/index.html.nieuw" || { echo "pixelplein-wasm-bytes niet gevonden in index.html" >&2; exit 1; }
mv "$dir/index.html.nieuw" "$dir/index.html"
echo "wasm: $bytes bytes"
