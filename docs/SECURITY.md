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
| ✅ | **Geheugen op bij een golf inlogpogingen.** Elke Argon2-hash kost ongeveer 19 MiB. Inloggen met steeds een andere naam omzeilde de limiet per naam, en er mochten honderden hashes tegelijk lopen: genoeg om de droplet zonder geheugen te zetten. | Hoog | Hoogstens één hash per processorkern tegelijk; de rest wacht. | #30 |
| ✅ | **Limiet per naam te wissen.** Na 10.000 verschillende namen werd de hele tabel met pogingen leeggemaakt, ook de pogingen op het account dat je probeerde te raden. Zo kon je onbeperkt wachtwoorden raden. | Hoog | Alleen namen waarvan de minuut voorbij is worden vergeten; namen die nog tellen blijven staan. | #30 |
| ✅ | **Geen limiet per bezoeker.** Eén bezoeker kon één wachtwoord voor duizenden namen proberen, en met 20 accounts in 10 minuten het registreren voor iedereen blokkeren. | Middel | Per adres: 30 pogingen per minuut op de accountadressen en 3 nieuwe accounts per 10 minuten. Het adres komt van Caddy (`X-Forwarded-For`), alleen geloofd als de verbinding van de machine zelf komt; IPv6 telt per /64. | #30 |
| ✅ | **Eén speler kon anderen uit een plek laten vliegen.** Zwaaien en dansen hadden geen limiet en gaan naar iedereen in de plek. Wie achterloopt met zijn wachtrij (256 berichten) wordt uit de plek gezet: met een vloed gebaren kon je dat bij iedereen op een trage verbinding veroorzaken. Wisselen van plek had ook geen limiet. | Middel | 5 gebaren per 2 s en 10 keer van plek wisselen per 10 s. Daarbij een vangnet: een verbinding die meer dan 60 berichten per seconde stuurt, wordt gesloten. | #38 |
| ✅ | **Onbeperkt veel verbindingen per bezoeker.** Elke verbinding kost geheugen en een gastnaam. | Middel | Hoogstens 8 spelverbindingen tegelijk per adres (`PIXELPLEIN_VERBINDINGEN_PER_ADRES` om dat voor een loadtest te verhogen). Vanaf de machine zelf zonder Caddy geldt geen limiet, zodat de lokale loadtest blijft werken. | #38 |
| ✅ | **Geen beveiligingsheaders.** De site kon in een frame van een andere site (clickjacking), browsers mochten MIME-types raden, en er was geen HSTS. | Laag | Caddy zet HSTS, `nosniff`, `X-Frame-Options: DENY`, `frame-ancestors 'none'`, een Referrer- en Permissions-Policy, en haalt de `Server`-header weg. Lichamen op `/api/*` hoogstens 16 KB. | #46 |
| ✅ | **systemd-dienst weinig afgeschermd** (`systemd-analyze security`: 8,3 *EXPOSED*). | Laag | Geen apparaten, kernel, klok, namespaces of capabilities; alleen IPv4/IPv6/Unix-sockets; geen schrijfbaar-en-uitvoerbaar geheugen; `UMask=0077`. Nu 2,8 *OK*. | #46 |
| ✅ | **Eindeloos Knopen met Kleurvlak.** Twee accounts die stilstaan spelen elk spel gelijk, en gelijkspel is winst voor allebei: 15 Knopen per ~100 s, zo'n 500 per uur per account, zonder iets te doen. | Middel | Hoogstens 8 gewonnen spellen per account per dag leveren Knopen op (120 per dag); daarna een melding. De Markt noemt het. | #52 |
| ✅ | **Meldingen over privéchats telden niet mee voor automatisch dempen.** Wie drie spelers in privéchats pestte, werd niet gedempt; alleen meldingen in een plek telden. En „gelezen tot hier” was een schrijfactie zonder limiet. | Middel | Een melding over een privéchat telt mee zoals in een plek: drie spelers melden binnen 30 minuten, dan automatisch gedempt, met een regel in het logboek en een bericht als ze online zijn. Gelezen-markeringen hoogstens 10 per 2 s. | #78 |
| ✅ | **GitHub Actions op een beweeglijke tag** (`@v4`, `@v2`) en trunk zonder controle gedownload, in een uitrol-workflow met schrijfrechten. Wie zo'n tag of download overneemt, bouwt mee aan wat er op de testserver komt. | Laag | Elke action staat vast op een commit-SHA (met de tag erachter als commentaar); trunk wordt gecontroleerd met zijn SHA-256; `actions/checkout` bewaart het token niet in `.git`. | #86 |
| ✅ | **AI-sleutel bleef geldig na het intrekken van de beheerdersrol.** Een sleutel voor de AI-moderator (`/mcp`) hoorde bij de beheerder die hem maakte, maar bleef werken als die geen beheerder meer was of het account weg was: een oud-beheerder hield zo een AI die mag dempen, bannen en privéchats rond meldingen lezen. | Middel | Een sleutel geldt alleen zolang wie hem maakte beheerder is (en het account bestaat). | #166 |
| ✅ | **Gedempt praten via een bot.** Wie (automatisch of in een plek) gedempt was, kon zijn bot nog nieuwe zinnen geven; de bot zei die dan tegen iedereen. | Middel | Bot-zinnen bewaren weigert de server zolang je gedempt bent, overal of in die plek. | #176 |
| ✅ | **Een bot kon je niet melden.** Wie zijn bot iets lelijks liet zeggen, bleef buiten de meldingen: melden ging alleen over spelers. | Middel | Een bot melden kan nu. De melding gaat over wie de naam en zinnen van de bot gaf (of de eigenaar van de laadpaal bij oude bots), met de zinnen erbij, en telt mee voor automatisch dempen. Je eigen bot melden kan niet, de bots van Pixelplein zelf ook niet. | #177 |
| ✅ | **Elke plek hield bij wie er langskwam.** Met de portier-bot aan werd elk bezoek aan elke plek bewaard, ook waar geen bot stond. Wie later een bot neerzette, hoorde met „wie was er?” wie er de dag ervoor was, zonder dat die bezoekers een portier hadden gezien. | Laag | Bezoek wordt alleen onthouden in een plek waar op dat moment een bot staat. | #190 |

## Automatische moderatie

Wens van Bob: moderatie gaat vooral automatisch. De server dempt een speler zelf, in elke plek en voor privéberichten:

| Wanneer | Hoe lang |
|---|---|
| 3 keer een woord uit het woordfilter binnen 10 minuten | 5 minuten, |
| 4 keer een bericht geweigerd als spam (te snel, steeds hetzelfde) binnen 2 minuten | daarna 10, 20, 40 en hoogstens 60 minuten |
| 3 verschillende spelers melden dezelfde speler binnen 30 minuten (in een plek, een privéchat of een tekening) | als het die dag vaker gebeurt |

Bij elke automatische demping komt er een melding van **Pixelplein (automatisch)** bij de beheerders, met de laatste chatregels, zodat ze kunnen ingrijpen (ban overal). Een beheerder kan een automatische demping opheffen met **Ontdemp**. Alles staat in het **moderatielogboek** (tabel `moderation_log`): automatische dempingen, en dempen, wegsturen en bannen door eigenaars en beheerders, bans overal en afgehandelde meldingen. Lezen kan met `pixelplein-server logboek [AANTAL]` op de server. Status: ✅ #44.

## Gecontroleerd en in orde

- Sessietokens: 32 willekeurige bytes, verlopen na 30 dagen, wachtwoord wijzigen sluit andere sessies.
- Inloggen met een onbekende naam duurt even lang als met een bekende (geen namen raden via de tijd).
- Knopen: kopen en ruilen gebeuren in één transactie met `BEGIN IMMEDIATE`; saldo kan niet onder nul; een aankoopsleutel rekent nooit twee keer af; een ruil controleert bij het ruilen opnieuw of alles nog in de rugzak zit.
- Beheerdersberichten (`GlobalBan`, `ListReports`, `HandleReport`) controleren de beheerdersrol op de server.
- Afhankelijkheden: `scripts/check.sh` (zonder `--snel`, dus vóór elke merge) draait `cargo audit` en faalt bij een bekend lek. `scripts/cloud-setup.sh` installeert cargo-audit.

## Rondes

- 10 dec, 00:20 UTC: bots als ober en portier, voetbal en paard opstappen nagelopen. Gevonden: bezoek werd ook in plekken zonder bot bewaard (opgelost).
- 9 dec, 22:20 UTC: geen nieuwe code buiten de bot-melding. `cargo audit` schoon (alleen `ttf-parser`, unmaintained) en nu vast onderdeel van `scripts/check.sh`.
- 9 dec, 21:20 UTC: bots, dierenvoer, teleporteren en paarden nagelopen. Gevonden: gedempt praten via een bot (opgelost). Daarna: een bot melden gebouwd.
- 9 dec, 19:20 UTC: AI-moderator en MCP-endpoint nagelopen: grenzen in de server (dempen ≤ 1 dag, ban ≤ 7 dagen, 30 acties per uur, nooit beheerders), sleutels als SHA-256. Gevonden: sleutel van een oud-beheerder bleef geldig (opgelost). Let op: wat spelers schrijven komt bij de AI terecht (prompt-injectie); de grenzen hierboven houden de schade klein.
- 9 dec, 18:20 UTC: beheerpaneel nagelopen: rol per route, strikte CSP, spelerstekst als tekst. Kleinigheid: de paneellimiet telt per token, dus verzonnen tokens worden niet afgeremd (raden kan niet).
- 9 dec, 02:20 UTC: `cargo audit`: serde 1.0.229 was teruggetrokken (yanked), bijgewerkt naar 1.0.230. Alleen `ttf-parser` (client, unmaintained) blijft over.
- 9 dec, 01:20 UTC: account-API nagelopen (e-mail, wachtwoord, verwijderen): vraagt het wachtwoord en is begrensd. Geen problemen.
- 9 dec, 00:20 UTC: geen nieuwe servercode; workflows vastgepind.
- 8 dec, 23:20 UTC: zwembad nagelopen: begrensd, gecontroleerd, geen Knopen. Geen problemen.
- 8 dec, 22:20 UTC: nieuwe code nagelopen (gastenlijst en privé-plekken, bewaarde chats, chat melden, whiteboard). Privé-plekken blijven uit de lijsten en zijn dicht voor wie niet op de gastenlijst staat; tekenen is begrensd en gecontroleerd. Gevonden: meldingen over privéchats telden niet mee voor automatisch dempen (opgelost).
- 8 dec, 21:20 UTC: nieuwe code nagelopen (koelkast, zitten en liggen, acht richtingen, interactief spul). Gebruiken van spul valt onder de bouwlimiet (10 per 2 s); geen problemen gevonden.

## Nog op de lijst

Niets open. Elke ronde loopt de nieuwe code sinds de vorige na.
