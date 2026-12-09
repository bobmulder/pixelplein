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
| `pixelplein-backup.service` / `.timer` | Elke nacht om 4 uur (Nederlandse tijd) een kopie van de database |
| `terugzetten.sh` | Zet een kopie van de database terug (`/usr/local/bin/pixelplein-terugzetten`) |
| `Caddyfile` | https via Let's Encrypt en doorsturen naar de server, ook de websocket |

## Op de server

- Welke versie draait: `https://pixelplein.madebybob.dev/version.txt`
- Logboek: `journalctl -u pixelplein -u pixelplein-update -f`
- Nu uitrollen zonder te wachten: `sudo pixelplein-update`
- Terug naar een vorige versie: `ln -sfn /opt/pixelplein/releases/<sha> /opt/pixelplein/current && systemctl restart pixelplein`
  (de laatste drie versies blijven bewaard).
- Database: `/var/lib/pixelplein/pixelplein.db` (blijft staan bij uitrollen).
- Back-ups: zie hieronder.
- Beheercommando's draaien als gebruiker `pixelplein` met dezelfde database:

  ```bash
  alias pp='sudo -u pixelplein env PIXELPLEIN_DB=sqlite:///var/lib/pixelplein/pixelplein.db /opt/pixelplein/current/pixelplein-server'
  pp beheerder NAAM          # beheerder maken (NAAM weg: weer speler)
  pp knopen NAAM 10000       # Knopen geven, met een regel 'beheer' in transactions
  ```

## Back-ups

De database wordt op twee momenten gekopieerd naar
`/var/lib/pixelplein/backups/`:

- **Elke nacht om 4 uur** (`pixelplein-backup.timer`): `nacht-<tijd>.db`, de
  nieuwste zeven blijven staan. Stond de server om 4 uur uit, dan gebeurt
  het zodra hij weer aan is.
- **Vlak voor elke uitrol** (`update.sh`): `voor-uitrol-<tijd>.db`, de
  nieuwste drie blijven staan. Zo kan een migratie die iets stuk maakt
  altijd terug.

De tijd in de naam is UTC. Een kopie maakt de server zelf met
`VACUUM INTO`, terwijl hij gewoon doordraait; elke kopie is één los
bestand dat is gecontroleerd (`PRAGMA integrity_check`) voordat het zijn
naam krijgt. Er komt geen betaalde dienst aan te pas: alles staat op de
Droplet zelf. Dat beschermt tegen fouten in het spel en in migraties, niet
tegen het kwijtraken van de hele Droplet; haal daarvoor af en toe een
kopie naar je eigen computer:

```bash
scp root@pixelplein.madebybob.dev:/var/lib/pixelplein/backups/nacht-*.db .
```

Op de server:

```bash
sudo pixelplein-terugzetten                    # welke kopieën er zijn
sudo pixelplein-terugzetten nacht-2026-12-09T030000Z.db   # die terugzetten
sudo systemctl start pixelplein-backup         # nu een extra kopie maken
systemctl list-timers pixelplein-backup        # wanneer de volgende komt
journalctl -u pixelplein-backup                # hoe de vorige ging
```

Terugzetten controleert de kopie eerst (`pixelplein-server controleer`),
stopt de server even, zet de huidige database opzij in
`/var/lib/pixelplein/voor-terugzetten-<tijd>/` en start de server weer. Een
oudere kopie krijgt bij het starten vanzelf de nieuwere migraties. Ruim die
`voor-terugzetten-`-mappen zelf op als alles goed is.

Met Docker: `docker compose exec pixelplein /app/pixelplein-server backup /data/backups`.

## Een nieuwe server inrichten

Maak een Droplet met Ubuntu 24.04 en zet bij *User data* (of draai als root):

```bash
#!/bin/bash
curl -fsSL https://raw.githubusercontent.com/bobmulder/pixelplein/main/deploy/setup.sh | bash
```

Wijs daarna het A-record `pixelplein.madebybob.dev` naar het IP-adres.
