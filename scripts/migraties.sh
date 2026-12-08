#!/usr/bin/env bash
# Controleert de migraties van de server: elk nummer komt één keer voor en
# de nummers lopen zonder gat door (0001, 0002, ...). Twee PR's die elk een
# migratie met hetzelfde nummer toevoegen zijn apart groen, maar samen op
# main start de server niet meer. Draai dit na het mergen van main in je
# branch, vlak voor je eigen merge. Snel: geen Rust nodig.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)/crates/server/migrations"

fout=0
verwacht=1
for nummer in $(ls -1 *.sql | sed -E 's/^([0-9]+)_.*/\1/' | sort); do
  if [[ "$((10#$nummer))" -ne "$verwacht" ]]; then
    fout=1
  fi
  verwacht=$((verwacht + 1))
done
dubbel="$(ls -1 *.sql | sed -E 's/^([0-9]+)_.*/\1/' | sort | uniq -d)"
if [[ -n "$dubbel" ]]; then
  for nummer in $dubbel; do
    echo "Migratienummer $nummer komt vaker voor:" >&2
    ls -1 "${nummer}"_*.sql | sed 's/^/  /' >&2
  done
  echo "Geef je eigen migratie het eerstvolgende vrije nummer." >&2
  exit 1
fi
if [[ "$fout" -ne 0 ]]; then
  echo "De migratienummers lopen niet zonder gat door:" >&2
  ls -1 *.sql | sed 's/^/  /' >&2
  exit 1
fi
echo "Migraties in orde: $(ls -1 *.sql | wc -l | tr -d ' ') stuks, 0001 t/m $(printf '%04d' $((verwacht - 1)))."
