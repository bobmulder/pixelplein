#!/usr/bin/env bash
# Start een gebouwde server één keer op een lege database en kijkt of hij
# gezond opstart (alle migraties lopen, hij luistert), en of hij van die
# database een back-up kan maken die de controle doorstaat. De uitrol stopt als
# dit niet lukt, zodat een kapotte main nooit de testserver bereikt.
#
#   scripts/rooktest.sh target/release/pixelplein-server
set -euo pipefail
server="${1:?gebruik: scripts/rooktest.sh PAD-NAAR-SERVER}"
tmp="$(mktemp -d)"
addr="127.0.0.1:${ROOKTEST_POORT:-18089}"
export PIXELPLEIN_ADDR="$addr"
export PIXELPLEIN_DB="sqlite://$tmp/rooktest.db"
"$server" >"$tmp/log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -rf "$tmp"' EXIT

for _ in $(seq 1 60); do
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "De server stopte meteen na het starten:" >&2
    cat "$tmp/log" >&2
    exit 1
  fi
  if "$server" health >/dev/null 2>&1; then
    echo "Server start gezond op een lege database."
    "$server" backup "$tmp/backups" 7 nacht
    "$server" controleer "$tmp"/backups/nacht-*.db
    exit 0
  fi
  sleep 0.5
done
echo "De server werd binnen 30 seconden niet gezond:" >&2
cat "$tmp/log" >&2
exit 1
