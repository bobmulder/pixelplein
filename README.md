# Pixelplein

Een origineel isometrisch sociaal spel in de browser, gebouwd in Rust: loop met je eigen avatar door plekken, praat in tekstballonnen, richt je eigen plek in en ontmoet je vrienden.

- Ontwerp, architectuur en mijlpalen: [docs/ONTWERP.md](docs/ONTWERP.md)
- Wat er gebouwd is en wat nog niet, met ideeën voor nieuwe features: [docs/FEATURES.md](docs/FEATURES.md)
- Stack: Rust-server (tokio + axum, WebSockets, sqlx/SQLite) en Rust-client (Bevy + bevy_egui, gecompileerd naar WebAssembly).

Pixelplein is geen kopie van een bestaand spel. Alle beelden worden procedureel getekend of zijn zelfgemaakt; zie de originaliteitsregels in het ontwerp.

## Lokaal draaien en testen

### Eenmalig installeren

1. [rustup](https://rustup.rs). De juiste Rust-versie en de wasm-target komen vanzelf uit `rust-toolchain.toml` bij het eerste `cargo`-commando in deze map.
2. [trunk](https://trunkrs.dev) voor de browserclient: `cargo install --locked trunk` (of een kant-en-klare binary van de releasepagina, of `brew install trunk` op macOS).
3. Alleen op Linux: de systeembibliotheken voor Bevy:

   ```sh
   sudo apt-get install pkg-config libudev-dev libasound2-dev libwayland-dev libxkbcommon-dev
   ```

Op Debian of Ubuntu doet `bash scripts/cloud-setup.sh` dit allemaal in één keer (ook trunk, wasm-bindgen en wasm-opt, en `cargo fetch`). Dat script is ook het setupscript van de Claude Code-cloudomgeving; zie [AGENTS.md](AGENTS.md).

### Spelen in de browser

```sh
trunk build --release          # bouwt de browserclient naar dist/ (eerste keer duurt een paar minuten)
cargo run -p pixelplein-server # serveert dist/ en het spel op http://127.0.0.1:8080
```

Open daarna <http://127.0.0.1:8080> in twee browsers (of een gewoon en een privévenster), maak in elk een account en je ziet elkaar op Het Plein. Klik op een tegel om te lopen, typ en druk op Enter om te praten (begin met `!` om te roepen, of met `@naam` om te fluisteren: alleen jij en die speler zien het), sleep om te schuiven en scroll om te zoomen. Op een telefoon of tablet tik je om te lopen, sleep je met één vinger en knijp je met twee om te zoomen; tik op de chatbalk om het toetsenbord te openen. Met de knop **Uiterlijk** in de werkbalk linksonder kies je in drie tabbladen je huid, kapsel, haarkleur en ogen, je kleding (shirt, jas, broek, rok of jurk, schoenen, ook wat je in de Markt kocht) en een hoed of accessoire: je ziet je avatar groot (draai hem rond met de pijltjes, of klik **Verras me**) en bij elke keuze een plaatje van hoe het staat; de anderen zien het meteen, en de browser onthoudt je uiterlijk voor de volgende keer. Met **Acties** ernaast zwaai, dans, zit, spring, klap, wijs, lach, knipoog of slaap je, of trek je een verbaasd, verdrietig of boos gezicht; in de chat kan het ook met `/zwaai`, `/dans`, `/lach` en zo verder. Wie twee minuten niets doet, valt in slaap.

Met **Plattegrond** in de werkbalk linksonder ga je naar een andere plek: de plekken van het Plein, de drukste plekken van spelers, je eigen plekken, of zoek op naam. Onder *Het Plein* staan ook de zes Pleinplekken die Pixelplein zelf inricht: **Koffiehuis Het Kopje**, **Het Stadspark**, **De Lounge**, **De Speelhal** (met deurmatten naar Kleurvlak, Stoelendans en de Quiz), **De Leeszaal** en **Buitenbad De Plons**. Je komt er ook lopend: op het terras achter op Het Plein ligt voor elk een deurmat, en in elke plek ligt naast de deur een mat terug. In de **Proefplek** (dubbelklik op de blauwe teleportplaat op Het Plein, of kies hem in de Plattegrond) mag iedereen spul neerzetten. Klik daar op **Bouwen** (de hamer in de werkbalk): kies iets uit je rugzak en klik op de vloer om het neer te zetten (rechts klikken draait het, Esc stopt; rood betekent dat het daar niet past). Klik tijdens het bouwen op spul om het te draaien, te verplaatsen of op te pakken. Loop je naar een stoel, bank of bed, dan ga je zitten. De Proefplek begint een minuut nadat de laatste vertrekt weer zoals nieuw.

Met een account maak je onder **Plattegrond → Mijn plekken → Nieuwe plek** je eigen plek, uit zes plattegronden of een klein **tekenvel** om zelf verder te tekenen (hoogstens tien plekken per account). Spul in je eigen plek blijft staan, ook als de server opnieuw start. In je eigen plek staat de knop **Plek aanpassen**: naam, omschrijving, de deur (open, op slot of met wachtwoord), hoeveel bezoekers erin passen, de kleur van muur en vloer, en wie er mag bouwen (typ de naam van een speler met een account en klik op **Geef rechten**). Met **Plattegrond tekenen** teken je de vorm van je plek zelf, van bovenaf gezien en hoogstens 24 bij 24 tegels: kies **Vloer**, **Gat**, **Hoger**, **Lager** of **Deur** en klik of sleep over de tegels. Paarse tegels zijn een los deel: daar kom je lopend niet vanaf de deur (een stap omhoog is hoogstens één hoogte). Dat mag: zet een teleportplaat in het losse deel en een bij de deur, dan koppelen ze vanzelf. Na **Bewaar** ziet iedereen in de plek meteen de nieuwe vorm; spul op een tegel die weg is, gaat terug naar de rugzak van wie het neerzette, en wie daar stond, staat bij de deur.

**Muurspul** (schilderij, raam, wandplank, klok, lichtslinger, prikbord) hang je aan de achterste muren: kies het uit je rugzak en klik op een tegel langs de muur; rechts klikken kiest de andere muur.

**Strand**: een ligstoel, zandkasteel, surfplank, strandbal, emmertje en een ijskar staan op de Markt onder Strand. Dubbelklik op het zandkasteel voor een vlag, op de bal om hem weg te schoppen en op de ijskar voor een ijsje.

**Winter**: een sneeuwpop die zijn hoed tilt, een slee om op te zitten, een open haard die je aansteekt, cadeautjes die je openmaakt, ski's en een iglo, op de Markt onder Winter.

**Speeltuin**: schommel, glijbaan, wip, zandbak, ballenbak en trampoline, op de Markt onder Speeltuin. In de schommel, zandbak en ballenbak kun je zitten; dubbelklik laat de schommel schommelen, de wip kantelen en de ballen rollen. Op de trampoline kun je staan: zolang je erop staat spring je vanzelf en veert de mat mee.

**Keukenhoek**: eettafel, kookeiland, broodrooster, magnetron, vaatwasser en pedaalemmer, op de Markt onder Keukenhoek. Op de eettafel en het kookeiland zet je ander spul; dubbelklik laat de boterhammen omhoog springen, de magnetron en vaatwasser draaien en het deksel van de pedaalemmer opengaan.

**Gezellig**: discobal, fotohokje, hangmat, zitzak, lavalamp en staande klok, op de Markt onder Gezellig. In de hangmat en de zitzak kun je zitten; dubbelklik zet de discobal en de lavalamp aan, laat het fotohokje flitsen en de slinger van de klok bewegen.

**Kamperen**: tent, kampvuur, klapstoel, koelbox, campinglamp en kano, op de Markt onder Kamperen. Dubbelklik steekt het kampvuur aan, doet het lampje in de tent en de campinglamp aan, en uit de koelbox pak je net als uit de koelkast iets lekkers.

**Feest**: taart, confettikanon, ballonnen, buffettafel, pinata en springkussen, op de Markt onder Feest. Dubbelklik steekt de kaarsjes aan, schiet confetti, laat de ballonnen dobberen, het springkussen veren en de pinata slingeren tot hij openbarst.

**Tuin**: barbecue, sproeier, vijver, vogelhuisje, kruiwagen en tuinkabouter, op de Markt onder Tuin. Dubbelklik steekt de barbecue aan, zet de sproeier aan, laat de vissen zwemmen, een vogeltje bij het huisje zingen en de kabouter zwaaien.

**Sport**: basketbalpaal, boksbal, hometrainer, pingpongtafel, voetbaldoel en halters, op de Markt onder Sport. Dubbelklik op de basketbalpaal of boksbal en je poppetje loopt erheen en gooit de bal door de ring of geeft de zak een paar stoten. Op de hometrainer ga je zitten en trap je de pedalen rond. Dubbelklik schiet de voetbal in het doel en slaat het pingpongballetje over het net.

**Ruimte**: raket, telescoop, robot, ufo, meteoriet en ruimtepak, op de Markt onder Ruimte. Dubbelklik laat de raket opstijgen, de telescoop draaien, de robot zijn armen opsteken, de ufo stralen en de meteoriet gloeien.

**Ouder spul doet nu ook iets**: de tv, de wastafel, de waterkoeler, de printer, de radiator, de kerstboom, de prullenbak, de speaker en de draaitafel gaan aan en uit met dubbelklik. Het aquarium voer je, en de schildersezel toont steeds een ander schilderij. In het **bad** stap je en ga je liggen; dan komt er schuim en loopt de kraan. In de **douche** ga je staan en dan loopt het water. Ook het nachtkastje (lampje), het bureau (computer), de dozen (er kijkt een kat uit), de archiefkast en het dressoir (la open), de cactus (bloeit) en de wereldbol (draait) doen iets.

**Kleuren**: veel spul koop je ook in roze, groen, geel of paars. Kies een kleurrondje boven de kaarten in de Markt; elke kleur kost hetzelfde.

Sommig spul doet iets als je erop dubbelklikt: een **lamp**, **lantaarn** of **bijzettafel met lamp** gaat aan en uit, een **jukebox** (vier liedjes) of **platenspeler** (drie platen) speelt muziek zolang hij aan staat, en elke dubbelklik zet het volgende liedje op tot hij weer uit gaat (de jukebox gaat voor), de **piano** speelt elke keer een ander deuntje, de **parasol** klapt in en uit, uit de **koelkast** pak je iets lekkers dat je avatar een minuut in de hand houdt, de **koffiemachine** pruttelt en dampt, het **fornuis** sist, de **fontein** spuit en de **arcadekast** speelt een deuntje met een balletjesspel op het scherm, een **dobbelsteen** rolt en laat 1 tot 6 zien, steeds een ander getal (iedereen in de plek ziet hetzelfde getal), en een **teleportplaat** brengt je naar de plaat waaraan hij gekoppeld is. Het Plein en de Proefplek hebben er elk een, die met elkaar verbonden zijn. Zet je twee teleportplaten neer in je eigen plekken, dan koppelen ze vanzelf aan elkaar. Een **deurmat** stuurt je naar een andere plek zodra je erop stapt: kies tijdens het bouwen de mat en klik op **Kies bestemming**, en daarna op een plek in de Plattegrond. Staat de deur aan de andere kant op slot, dan blijf je waar je bent. Een lamp die aan staat en de bestemming van een mat blijven bewaard.

Met een account heb je **Knopen**, het geld van Pixelplein. Je begint met 200 Knopen en krijgt er elke dag dat je langskomt 25 bij. Ben je in een plek, dan komen er elke 10 minuten 5 bij, tot 30 per dag. Je saldo staat altijd naast de statusregel bovenaan. In de **Markt** (knop bovenaan) koop je er spul mee; wat je koopt komt in je rugzak. In je eigen plek zet je met **Bouwen** spul uit je rugzak neer, en wat je oppakt gaat terug in je rugzak. Een dubbelklik in de Markt koopt maar één keer, en je saldo kan nooit onder nul. De prijzen staan in `assets/data/markt.ron`. In de Proefplek blijft gratis spul neerzetten voor iedereen mogelijk; het bouwpaneel heet daar **Proberen (gratis)** en wat je neerzet verdwijnt weer.

Met de knop **Vrienden** (onder Account) schuift rechts een lade in met je vrienden: spelers met een account met wie je contact houdt. Typ bovenin een naam en klik op **Vraag**, of klik op iemand in een plek en kies op het visitekaartje **Vriend vragen**; zegt die ja, dan zijn jullie vrienden. Op het tabblad **Verzoeken** zeg je ja of nee tegen wie jou vroeg. In de lade zie je wie online is en in welke plek; met **Ga naar** ga je erheen (de deur van die plek beslist zoals altijd), staat je vriend in dezelfde plek dan kun je **Ruil**en, en met **Chat** open je een gesprek. Het getal op de knop telt open verzoeken.

Elk gesprek opent in een eigen klein venster rechtsonder, in de kleur van die vriend. Met **_** maak je het klein tot een tegeltje met een teller, met **x** sluit je het. De knop **Chats** naast Vrienden toont al je gesprekken, het nieuwste bovenaan, met het aantal ongelezen berichten; het getal op de knop telt alle ongelezen berichten. De server bewaart je gesprekken (de laatste 500 berichten per vriend), dus na opnieuw inloggen staan ze er nog; met **Oudere berichten** lees je verder terug. Een bericht aan een vriend die offline is, wacht tot die weer inlogt. Met **...** in een gespreksvenster meld je het gesprek bij de beheerders (de laatste berichten gaan mee) of stop je als vrienden; het gesprek kun je daarna nog lezen, maar niet meer sturen.

Ruilen gaat zo: zegt de ander ja, dan opent het ruilpaneel: klik op spul uit je rugzak om het in de ruil te leggen (en op je eigen spul om het terug te nemen). Zijn jullie allebei tevreden, klik dan allebei op **Akkoord** en daarna allebei op **Bevestig**; pas dan ruilt de server alles in één keer. Verandert iemand iets, dan moeten jullie allebei opnieuw akkoord gaan. Stopt iemand, valt de verbinding weg of is er ondertussen spul verdwenen, dan wordt er niets geruild.

In de plek **Kleurvlak** (via de Plattegrond) speel je het minispel Kleurvlak. Zijn er twee of meer spelers, dan klikt iemand op **Start spel**. Iedereen komt in een team (twee tot vier, afhankelijk van hoeveel spelers er zijn) en na een korte aftelling heb je 90 seconden om zoveel mogelijk tegels in je teamkleur te kleuren: elke tegel waar je op stapt, wordt van jouw team, ook als een ander team hem al had. Het scorebord onderaan telt mee. Het team met de meeste tegels wint, en wie in dat team een account heeft, krijgt 15 Knopen. Wie tijdens een spel binnenkomt, kijkt mee en doet het volgende spel mee.

In **Buitenbad De Plons** (de mat op het Plein, of via de Plattegrond) trek je in een kleedhokje je zwemkleding aan; daarna kun je zwemmen. Met **In de rij** ga je in de rij voor de springplank. Sta je op de plank, dan kies je tot drie bewegingen (bommetje, salto, schroef, spreidsprong) en klik je **Spring!** (na 10 seconden spring je vanzelf een bommetje). Iedereen in het bad geeft je een cijfer van 1 tot 10; vanaf vier cijfers tellen het hoogste en het laagste niet mee. Het paneel toont de laatste en de beste sprong. Loop nog eens door het hokje en je bent weer aangekleed.

Met de knop **Mensen** (onder de Markt) zie je wie er in de plek is, en met **Fluister** fluister je tegen iemand. Gedraagt iemand zich niet, klik dan op **Meld** en kies waarom; de beheerders krijgen je melding met de laatste regels chat erbij. In je eigen plek kun je spelers ook **dempen** (vijf minuten niet praten), **wegsturen** (naar Het Plein) of **bannen** (ze komen er niet meer in, tot je onderaan de lijst op **Hef op** klikt). Ban vraagt eerst of je het zeker weet. Scheldwoorden worden in de chat en in privéberichten sterretjes, en een naam of plek met zo'n woord kan niet. De lijst staat in `assets/data/woordfilter.txt`; een eigen lijst kies je met `PIXELPLEIN_WOORDFILTER=/pad/naar/lijst.txt`. Wie hetzelfde bericht te vaak herhaalt, wordt even tegengehouden.

Een **beheerder** kan dat in elke plek, en heeft onder **Mensen** ook de knop **Overal**: die bant een account zeven dagen uit heel Pixelplein. Onder **Meldingen** leest een beheerder de open meldingen, met **Afgehandeld** en **Ban overal**. Een account maak je beheerder met `cargo run -p pixelplein-server -- beheerder NAAM` (met `weg` erachter is het weer een gewone speler; in Docker: `docker compose exec pixelplein /app/pixelplein-server beheerder NAAM`). De speler moet daarna opnieuw inloggen.

De server modereert ook zelf: wie drie keer een gefilterd woord gebruikt, blijft spammen of door drie spelers wordt gemeld, wordt automatisch gedempt (5 minuten, en langer als het die dag vaker gebeurt). De beheerders krijgen er een melding van, en alles komt in het moderatielogboek: `cargo run -p pixelplein-server -- logboek` toont de laatste 50 regels (of `logboek 200`).

Op Pixelplein speel je alleen met een account; gasten zijn er niet. Wie niet is ingelogd, ziet het inlogscherm: log in met je naam of e-mailadres en wachtwoord, of maak een nieuw account met een naam, e-mailadres en wachtwoord (en een vinkje dat je 16 jaar of ouder bent). Een account houdt je naam en je uiterlijk vast, ook als de server opnieuw start; de browser onthoudt dat je ingelogd bent (30 dagen). Onder **Account** rechtsboven wijzig je je e-mailadres of wachtwoord. Een account van voor de e-mailadressen krijgt na het inloggen de vraag er een in te vullen. Mail verstuurt Pixelplein (nog) niet. De server bewaart alles in `pixelplein.db` (een SQLite-bestand in de map waar hij draait; een ander bestand kies je met `PIXELPLEIN_DB=sqlite:///pad/naar/bestand.db`).

Met opties in het adres:

| Adres | Wat |
|---|---|
| `http://127.0.0.1:8080/?offline` | Zonder server, in een eigen proefplek |
| `http://127.0.0.1:8080/?server=ws://andere-host:8080/ws` | Met een andere server |

Valt de server weg, dan probeert de client het zelf opnieuw (na 1, 2, 4 … tot 10 seconden) en staat de status linksboven.

Tijdens het werken aan de client: laat de server draaien en start `trunk serve`. Die bouwt opnieuw bij elke wijziging en serveert op <http://127.0.0.1:8081>; het spelverkeer gaat door naar de server op poort 8080.

### Met Docker

```sh
docker compose up --build      # bouwt server en browserclient en start ze op http://localhost:8080
```

De eerste keer bouwen duurt een tijdje (de server en de wasm-client worden in de image gecompileerd). De database staat in het volume `pixelplein-data`, dus accounts, plekken en spul blijven bewaard als de container opnieuw start; `docker compose down -v` gooit ze weg. De container meldt zich gezond via `GET /health` (Docker toont `healthy`) en stopt netjes bij `docker compose stop`. Zonder compose kan het ook: `docker build -t pixelplein .` en `docker run -p 8080:8080 -v pixelplein-data:/data pixelplein`.

Instellen gaat met omgevingsvariabelen: `PIXELPLEIN_ADDR` (standaard `0.0.0.0:8080` in de container), `PIXELPLEIN_DB` (standaard `sqlite:///data/pixelplein.db`), `PIXELPLEIN_WOORDFILTER` (een eigen woordenlijst), `PIXELPLEIN_NIEUWE_ACCOUNTS` (hoeveel nieuwe accounts per tien minuten, standaard 20; hoger voor een loadtest), `PIXELPLEIN_VERBINDINGEN_PER_ADRES` (spelverbindingen per bezoeker, standaard 8; hoger voor een loadtest tegen de testserver) en `RUST_LOG` (standaard `info`). Zit je achter een proxy met een eigen certificaat, geef dat dan mee aan de build: `docker build --secret id=extra_ca,src=pad/naar/ca.crt .`

### Andere commando's

| Wat | Commando |
|---|---|
| Server op een ander adres | `PIXELPLEIN_ADDR=0.0.0.0:9000 cargo run -p pixelplein-server` |
| Account beheerder maken (of `… NAAM weg`) | `cargo run -p pixelplein-server -- beheerder NAAM` |
| Moderatielogboek lezen (laatste 50 regels) | `cargo run -p pixelplein-server -- logboek` |
| Browserclient uit een andere map | `PIXELPLEIN_WEB_DIR=pad/naar/dist cargo run -p pixelplein-server` |
| Client native (venster), online | `cargo run -p pixelplein-client` (optie `--server ws://…/ws`) |
| Client native, offline | `cargo run -p pixelplein-client -- --offline` |
| Loadtest tegen een draaiende server (50 bots, 60 s) | `cargo run --release -p pixelplein-bot -- --users 50 --seconds 60` (elke bot maakt een account: start de server met `PIXELPLEIN_NIEUWE_ACCOUNTS=1000`) |
| Alle tests | `cargo test --workspace` |
| Snelle controles tijdens het werk (fmt, clippy ook voor wasm, tests) | `scripts/check.sh --snel` |
| Alle controles, met de trunk-releasebuild (vlak voor het mergen) | `scripts/check.sh` |
| Browserclient comprimeren (.br en .gz naast de wasm, na `trunk build --release`) | `scripts/comprimeer.sh` |

De loadtest eindigt met `geen fouten` als alles goed ging. GitHub Actions draait niet automatisch; de workflow is met de hand te starten via het tabblad Actions.

## Opbouw

| Crate | Taak |
|---|---|
| `crates/world` | Pure spellogica: rooster, isometrie, routeplanning. Geen IO. |
| `crates/protocol` | Berichten tussen client en server. |
| `crates/server` | Gezaghebbende server (axum + tokio): `/ws` voor het spel, `/health` voor monitoring. |
| `crates/client` | Bevy-client, native en WebAssembly. |
| `crates/bot` | Headless testclient voor integratie- en loadtests. |

## Status

De MVP staat (M0 t/m M5): de server met het Plein, lopen en chat, en een browserclient waarin spelers elkaar zien lopen en praten. M6 (avatar aanpassen en gebaren), M7 (spul plaatsen), M8 (accounts en opslag), M9 (eigen plekken en de Plattegrond), M10 (Knopen, de Markt en de rugzak), M11 (vrienden en privéberichten, nu met bewaarde chats), M12 (ruilen), M13 (lamp, dobbelsteen, teleportplaat en deurmat), M14 (het minispel Kleurvlak), M15 (moderatie en veiligheid) en M16 (uitrol met Docker) staan ook. Daarmee zijn alle mijlpalen uit het ontwerpdocument gebouwd.

## Licentie

Naar keuze [MIT](LICENSE-MIT) of [Apache-2.0](LICENSE-APACHE).
