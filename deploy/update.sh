#!/usr/bin/env bash
# Haalt de nieuwste build van main op (de release `main-latest` op GitHub)
# en rolt hem uit als hij nieuw is. Draait elke minuut via
# pixelplein-update.timer. Er zijn geen geheimen nodig: de repo is publiek.
set -euo pipefail

REPO="${PIXELPLEIN_REPO:-bobmulder/pixelplein}"
BASE="https://github.com/${REPO}/releases/download/main-latest"
ROOT=/opt/pixelplein
CURRENT_FILE="$ROOT/current/VERSION"

want="$(curl -fsSL --retry 2 "$BASE/version.txt" | tr -dc '0-9a-f')" || exit 0
[[ -n "$want" ]] || exit 0
have="$(cat "$CURRENT_FILE" 2>/dev/null || true)"
[[ "$want" == "$have" ]] && exit 0

echo "Nieuwe versie: ${want:0:7} (was ${have:0:7})"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 2 -o "$tmp/pixelplein.tar.gz" "$BASE/pixelplein.tar.gz"
mkdir -p "$tmp/x"
tar -xzf "$tmp/pixelplein.tar.gz" -C "$tmp/x"
got="$(cat "$tmp/x/VERSION")"
if [[ "$got" != "$want" ]]; then
  echo "Tarball is $got, verwacht $want: upload nog bezig, volgende keer opnieuw."
  exit 0
fi

dest="$ROOT/releases/$want"
rm -rf "$dest"
mkdir -p "$ROOT/releases"
mv "$tmp/x" "$dest"
cp "$dest/VERSION" "$dest/dist/version.txt"

# Systeembestanden uit deze versie installeren (Caddy, systemd, dit script).
# De Caddyfile alleen als Caddy hem goedkeurt; anders blijft de oude staan.
if caddy validate --adapter caddyfile --config "$dest/deploy/Caddyfile" >/dev/null 2>&1; then
  install -m 0644 "$dest/deploy/Caddyfile" /etc/caddy/Caddyfile
else
  echo "Caddyfile van $dest keurt Caddy af; de oude blijft staan." >&2
fi
install -m 0644 "$dest/deploy/pixelplein.service" /etc/systemd/system/
install -m 0644 "$dest/deploy/pixelplein-update.service" /etc/systemd/system/
install -m 0644 "$dest/deploy/pixelplein-update.timer" /etc/systemd/system/
install -m 0644 "$dest/deploy/pixelplein-backup.service" /etc/systemd/system/
install -m 0644 "$dest/deploy/pixelplein-backup.timer" /etc/systemd/system/
install -m 0755 "$dest/deploy/update.sh" /usr/local/bin/pixelplein-update
install -m 0755 "$dest/deploy/terugzetten.sh" /usr/local/bin/pixelplein-terugzetten
systemctl daemon-reload
systemctl enable --quiet --now pixelplein-backup.timer

# Eerst een kopie van de database, voor het geval een migratie van de nieuwe
# versie iets stuk maakt. De nieuwe server maakt hem zonder te migreren; de
# nieuwste drie blijven staan. Mislukt het, dan gaat de uitrol toch door.
DATA=/var/lib/pixelplein
if [[ -f "$DATA/pixelplein.db" ]]; then
  install -d -o pixelplein -g pixelplein -m 0700 "$DATA/backups"
  runuser -u pixelplein -- env PIXELPLEIN_DB="sqlite://$DATA/pixelplein.db" \
    "$dest/pixelplein-server" backup "$DATA/backups" 3 voor-uitrol \
    || echo "Kopie voor de uitrol mislukt; de uitrol gaat door."
fi

ln -sfn "$dest" "$ROOT/current.new"
mv -T "$ROOT/current.new" "$ROOT/current"
systemctl enable --quiet pixelplein
systemctl restart pixelplein
systemctl reload caddy || systemctl restart caddy

# Alleen de laatste drie versies bewaren.
ls -1dt "$ROOT"/releases/*/ | tail -n +4 | xargs -r rm -rf
echo "Uitgerold: ${want:0:7}"
