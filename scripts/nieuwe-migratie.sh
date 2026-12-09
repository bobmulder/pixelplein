#!/usr/bin/env bash
# Maakt een lege migratie voor de server met het huidige tijdstip (UTC) als
# nummer, zoals crates/server/migrations/20261209193000_huisdieren.sql.
# Gebruik: scripts/nieuwe-migratie.sh <naam in snake_case>
set -euo pipefail
naam="${1:-}"
if [[ ! "$naam" =~ ^[a-z0-9_]+$ ]]; then
  echo "Gebruik: scripts/nieuwe-migratie.sh <naam in snake_case>" >&2
  exit 1
fi
map="$(git rev-parse --show-toplevel)/crates/server/migrations"
bestand="$map/$(date -u +%Y%m%d%H%M%S)_${naam}.sql"
printf -- '-- %s\n' "$naam" > "$bestand"
echo "${bestand#"$(git rev-parse --show-toplevel)/"}"
