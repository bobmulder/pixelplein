# Pixelplein — beveiliging

Een doorlopende sessie zoekt en repareert beveiligingsproblemen: elk probleem wordt eerst met een test aangetoond en daarna in een kleine PR opgelost. Dit bestand houdt bij wat er gevonden is, wat er gecontroleerd is en wat nog op de lijst staat.

| Teken | Betekenis |
|---|---|
| ✅ | Opgelost en gemerged op `main` |
| 🟡 | Opgelost in een open PR |
| ⬜ | Gevonden, nog niet opgelost |

## Gevonden en opgelost

| | Probleem | Ernst | Oplossing | PR |
|---|---|---|---|---|
| 🟡 | **Geheugen op bij een golf inlogpogingen.** Elke Argon2-hash kost ongeveer 19 MiB. Inloggen met steeds een andere naam omzeilde de limiet per naam, en er mochten honderden hashes tegelijk lopen: genoeg om de droplet zonder geheugen te zetten. | Hoog | Hoogstens één hash per processorkern tegelijk; de rest wacht. | deze |
| 🟡 | **Limiet per naam te wissen.** Na 10.000 verschillende namen werd de hele tabel met pogingen leeggemaakt, ook de pogingen op het account dat je probeerde te raden. Zo kon je onbeperkt wachtwoorden raden. | Hoog | Alleen namen waarvan de minuut voorbij is worden vergeten; namen die nog tellen blijven staan. | deze |
| 🟡 | **Geen limiet per bezoeker.** Eén bezoeker kon één wachtwoord voor duizenden namen proberen, en met 20 accounts in 10 minuten het registreren voor iedereen blokkeren. | Middel | Per adres: 30 pogingen per minuut op de accountadressen en 3 nieuwe accounts per 10 minuten. Het adres komt van Caddy (`X-Forwarded-For`), alleen geloofd als de verbinding van de machine zelf komt; IPv6 telt per /64. | deze |

## Gecontroleerd en in orde

- Sessietokens: 32 willekeurige bytes, verlopen na 30 dagen, wachtwoord wijzigen sluit andere sessies.
- Inloggen met een onbekende naam duurt even lang als met een bekende (geen namen raden via de tijd).
- Knopen: kopen en ruilen gebeuren in één transactie met `BEGIN IMMEDIATE`; saldo kan niet onder nul; een aankoopsleutel rekent nooit twee keer af; een ruil controleert bij het ruilen opnieuw of alles nog in de rugzak zit.
- Beheerdersberichten (`GlobalBan`, `ListReports`, `HandleReport`) controleren de beheerdersrol op de server.

## Nog op de lijst

| | Wat | Waarom |
|---|---|---|
| ⬜ | Limiet op zwaaien/dansen en op wisselen van plek | Zonder limiet kan één speler de uitgaande wachtrij van iedereen in de plek vullen; wie dan achterloopt, vliegt eruit. |
| ⬜ | Limiet op het totaal aantal berichten per verbinding | Vangnet voor berichten zonder eigen limiet. |
| ⬜ | Hoogstens een paar verbindingen per bezoeker | Elke verbinding kost geheugen; nu onbeperkt. |
| ⬜ | Kleurvlak-beloningen per dag begrenzen | Twee accounts die stil staan spelen gelijk en winnen allebei: zo'n 500 Knopen per uur per account, zonder iets te doen. |
| ⬜ | Beveiligingsheaders in Caddy (HSTS, nosniff, frame-ancestors) | Clickjacking en MIME-sniffing. |
| ⬜ | systemd-dienst verder afschermen | Minder wat een lek in de server zou kunnen. |
| ⬜ | `cargo audit` in CI | Bekende lekken in afhankelijkheden vroeg zien. |
| ⬜ | GitHub Actions vastpinnen op een commit | De uitrol-workflow heeft schrijfrechten. |
