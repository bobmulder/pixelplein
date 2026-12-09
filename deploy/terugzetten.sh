#!/usr/bin/env bash
# Zet een back-up van de database terug (als root). Geïnstalleerd als
# /usr/local/bin/pixelplein-terugzetten.
#
#   sudo pixelplein-terugzetten                 # laat de back-ups zien
#   sudo pixelplein-terugzetten NAAM            # zet die back-up terug
#
# NAAM is een bestand uit /var/lib/pixelplein/backups of een volledig pad.
# Eerst wordt de back-up gecontroleerd; pas als die in orde is, stopt de
# server even. De database van dat moment blijft bewaard in
# /var/lib/pixelplein/voor-terugzetten-<tijd>/, zodat ook dit terug kan.
set -euo pipefail

DATA=/var/lib/pixelplein
DB="$DATA/pixelplein.db"
MAP="$DATA/backups"
SERVER=/opt/pixelplein/current/pixelplein-server

if [[ $EUID -ne 0 ]]; then
  echo "Draai dit als root: sudo pixelplein-terugzetten $*" >&2
  exit 1
fi

if [[ $# -eq 0 ]]; then
  echo "Back-ups in $MAP (nieuwste onderaan):"
  if compgen -G "$MAP/*.db" >/dev/null; then
    ls -1tr "$MAP"/*.db | while read -r f; do
      printf '  %-40s %s\n' "$(basename "$f")" "$(du -h "$f" | cut -f1)"
    done
  else
    echo "  (nog geen)"
  fi
  echo
  echo "Terugzetten: sudo pixelplein-terugzetten NAAM"
  exit 0
fi

bron="$1"
[[ -f "$bron" ]] || bron="$MAP/$1"
if [[ ! -f "$bron" ]]; then
  echo "Geen back-up gevonden: $1" >&2
  exit 1
fi

# Een kopie naast de database, van de gebruiker pixelplein. Die wordt
# gecontroleerd en straks op zijn plek gezet (mv binnen één map is in één keer).
klaar="$DATA/.terugzetten.db"
rm -f "$klaar" "$klaar-wal" "$klaar-shm" "$klaar-journal"
install -o pixelplein -g pixelplein -m 0600 "$bron" "$klaar"
trap 'rm -f "$klaar" "$klaar-wal" "$klaar-shm" "$klaar-journal"' EXIT

echo "Controleren: $bron"
runuser -u pixelplein -- "$SERVER" controleer "$klaar"

veilig="$DATA/voor-terugzetten-$(date -u +%Y-%m-%dT%H%M%SZ)"
echo "Server stoppen..."
systemctl stop pixelplein
install -d -o pixelplein -g pixelplein -m 0700 "$veilig"
for f in "$DB" "$DB-wal" "$DB-shm"; do
  if [[ -e "$f" ]]; then mv "$f" "$veilig/"; fi
done
mv "$klaar" "$DB"
echo "Server starten..."
systemctl start pixelplein

sleep 2
if systemctl is-active --quiet pixelplein; then
  echo "Teruggezet: $(basename "$bron")."
  echo "De database van daarvoor staat in $veilig."
else
  echo "De server start niet. Logboek: journalctl -u pixelplein -n 50" >&2
  echo "De database van daarvoor staat in $veilig." >&2
  exit 1
fi
