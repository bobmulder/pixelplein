# Testserver: pixelplein.madebybob.dev

Pixelplein draait online op een kleine DigitalOcean-Droplet (Ubuntu 24.04,
1 vCPU, 1 GB, Amsterdam, $6 per maand).

## Hoe een uitrol werkt

1. Een push naar `main` start de workflow **Deploy** (`.github/workflows/deploy.yml`).
2. Die bouwt de server (`cargo build --release`) en de browserclient
   (`trunk build --release`) en zet ze, samen met deze map, als
   `pixelplein.tar.gz` in de GitHub-release `main-latest`.
3. Op de server kijkt `pixelplein-update.timer` elke minuut naar
   `version.txt` in die release. Is die nieuw, dan haalt `update.sh` de
   tarball op, installeert de bestanden uit `deploy/` (Caddy, systemd, het
   script zelf) en herstart de server.
4. De workflow wacht tot `https://pixelplein.madebybob.dev/version.txt` de
   nieuwe commit noemt.

Er staan geen geheimen in GitHub: de server haalt zelf op uit de publieke
repo. Bouwen gebeurt op GitHub (gratis voor publieke repo's), dus de
Droplet hoeft niet te compileren.

## Bestanden

| Bestand | Wat |
|---|---|
| `setup.sh` | Eenmalige inrichting van een verse server: Caddy, firewall, gebruiker, timer |
| `update.sh` | Haalt de nieuwste build op en rolt hem uit (`/usr/local/bin/pixelplein-update`) |
| `pixelplein.service` | De server, luistert op `127.0.0.1:8080`, database in `/var/lib/pixelplein` |
| `pixelplein-update.service` / `.timer` | Draait `update.sh` elke minuut |
| `Caddyfile` | https via Let's Encrypt en doorsturen naar de server, ook de websocket |

## Op de server

- Welke versie draait: `https://pixelplein.madebybob.dev/version.txt`
- Logboek: `journalctl -u pixelplein -u pixelplein-update -f`
- Nu uitrollen zonder te wachten: `sudo pixelplein-update`
- Terug naar een vorige versie: `ln -sfn /opt/pixelplein/releases/<sha> /opt/pixelplein/current && systemctl restart pixelplein`
  (de laatste drie versies blijven bewaard).
- Database: `/var/lib/pixelplein/pixelplein.db` (blijft staan bij uitrollen).
- Beheercommando's draaien als gebruiker `pixelplein` met dezelfde database:

  ```bash
  alias pp='sudo -u pixelplein env PIXELPLEIN_DB=sqlite:///var/lib/pixelplein/pixelplein.db /opt/pixelplein/current/pixelplein-server'
  pp beheerder NAAM          # beheerder maken (NAAM weg: weer speler)
  pp knopen NAAM 10000       # Knopen geven, met een regel 'beheer' in transactions
  ```

## Een nieuwe server inrichten

Maak een Droplet met Ubuntu 24.04 en zet bij *User data* (of draai als root):

```bash
#!/bin/bash
curl -fsSL https://raw.githubusercontent.com/bobmulder/pixelplein/main/deploy/setup.sh | bash
```

Wijs daarna het A-record `pixelplein.madebybob.dev` naar het IP-adres.
