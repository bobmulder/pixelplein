#!/usr/bin/env bash
# Eenmalige inrichting van een verse Ubuntu 24.04-server (als root).
# Daarna rolt pixelplein-update.timer elke nieuwe build van main zelf uit.
#
#   curl -fsSL https://raw.githubusercontent.com/bobmulder/pixelplein/main/deploy/setup.sh | bash
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q caddy curl ufw unattended-upgrades

id pixelplein >/dev/null 2>&1 || useradd --system --home-dir /var/lib/pixelplein --shell /usr/sbin/nologin pixelplein
install -d -o pixelplein -g pixelplein -m 0750 /var/lib/pixelplein
install -d -m 0755 /opt/pixelplein/releases

ufw allow OpenSSH
ufw allow 80/tcp
ufw allow 443/tcp
ufw --force enable

base="https://raw.githubusercontent.com/bobmulder/pixelplein/main/deploy"
curl -fsSL "$base/update.sh" -o /usr/local/bin/pixelplein-update
chmod 0755 /usr/local/bin/pixelplein-update
for unit in pixelplein-update.service pixelplein-update.timer; do
  curl -fsSL "$base/$unit" -o "/etc/systemd/system/$unit"
done
systemctl daemon-reload
systemctl enable --now pixelplein-update.timer
/usr/local/bin/pixelplein-update || true
echo "Klaar. Logboek: journalctl -u pixelplein -u pixelplein-update"
