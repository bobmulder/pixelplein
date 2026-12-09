#!/usr/bin/env bash
# Controleert de migraties van de server.
#
# - De oude reeks 0001 t/m 0029 blijft zoals hij is: zonder gat, elk nummer
#   één keer. Daar komt niets meer bij.
# - Elke nieuwe migratie heet naar het moment waarop je hem maakt, in UTC:
#   JJJJMMDDUUMMSS_naam.sql (maak hem met scripts/nieuwe-migratie.sh). Twee
#   PR's die tegelijk een migratie toevoegen krijgen zo vanzelf verschillende
#   nummers; met de oude 0028, 0029, ... botsten ze steeds op main.
#
# sqlx voert een migratie die later binnenkomt maar een vroeger tijdstip
# heeft gewoon nog uit. Snel: geen Rust nodig.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)/crates/server/migrations"

LAATSTE_OUDE=29
fout=0

nummers="$(ls -1 *.sql | sed -E 's/^([0-9]+)_.*/\1/' | sort)"
dubbel="$(printf '%s\n' "$nummers" | uniq -d)"
if [[ -n "$dubbel" ]]; then
  for nummer in $dubbel; do
    echo "Migratienummer $nummer komt vaker voor:" >&2
    ls -1 "${nummer}"_*.sql | sed 's/^/  /' >&2
  done
  fout=1
fi

verwacht=1
for naam in *.sql; do
  nummer="${naam%%_*}"
  if [[ "$nummer" =~ ^[0-9]{4}$ ]]; then
    if [[ "$((10#$nummer))" -ne "$verwacht" || "$((10#$nummer))" -gt "$LAATSTE_OUDE" ]]; then
      echo "$naam: de oude reeks loopt van 0001 tot en met 00$LAATSTE_OUDE zonder gat." >&2
      fout=1
    else
      verwacht=$((verwacht + 1))
    fi
  elif [[ "$nummer" =~ ^20[0-9]{2}(0[1-9]|1[0-2])(0[1-9]|[12][0-9]|3[01])([01][0-9]|2[0-3])[0-5][0-9][0-5][0-9]$ ]]; then
    :
  else
    echo "$naam: een nieuwe migratie begint met het tijdstip in UTC, JJJJMMDDUUMMSS." >&2
    fout=1
  fi
done
if [[ "$((verwacht - 1))" -ne "$LAATSTE_OUDE" ]]; then
  echo "De oude reeks 0001 t/m 00$LAATSTE_OUDE is niet compleet." >&2
  fout=1
fi

if [[ "$fout" -ne 0 ]]; then
  echo "Maak een nieuwe migratie met: scripts/nieuwe-migratie.sh <naam>" >&2
  exit 1
fi
echo "Migraties in orde: $(ls -1 *.sql | wc -l | tr -d ' ') stuks."
