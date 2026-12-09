# Pixelplein — ontwerp en architectuur

*Versie 1 · 7 december 2026*

Pixelplein is een origineel, isometrisch sociaal spel in de browser, gebouwd in Rust. Spelers lopen als eigen avatar door kamers, praten met elkaar in tekstballonnen, richten hun eigen kamer in met meubels en ontmoeten vrienden. Het spel hoort bij het genre van de isometrische "virtuele hotels" en chatwerelden uit de jaren 2000, maar het is **geen namaak van een bestaand spel**.

---

## 1. Onderzoek: het genre

Het bekendste voorbeeld van het genre is Habbo (sinds 2000, door Sulake uit Finland): een sociale wereld met isometrische pixelkunst waarin spelers kamers bezoeken, chatten en hun kamer inrichten. Uit openbare bronnen ([Wikipedia](https://en.wikipedia.org/wiki/Habbo), [Giant Bomb](https://www.giantbomb.com/games/3030-23072/), [Habbo Help Center](https://help.habbo.com/hc/en-us/articles/360011620599-What-can-I-buy-in-Habbo)) komen deze kernmechanieken van het genre naar voren:

| Mechaniek | Wat het is in het genre |
|---|---|
| Isometrische kamers | Een rooster van vloertegels met hoogteverschillen (trappen, verhogingen) en muren aan twee kanten. |
| Avatars | Een aanpasbaar poppetje dat op tegels staat, loopt (klik op een tegel, het zoekt zelf een route), zit, zwaait, danst. |
| Chat | Tekst verschijnt als ballon boven de avatar en schuift omhoog. Daarnaast fluisteren en roepen. |
| Meubels | Objecten met een voetafdruk op het rooster, draaibaar, stapelbaar, soms om op te zitten of mee te interacteren (lamp aan/uit, dobbelsteen). |
| Eigen kamers | Spelers maken kamers, kiezen een plattegrond, richten in, geven rechten aan anderen, zetten de deur open/op slot/met wachtwoord. |
| Kamerzoeker | Een lijst met openbare en populaire kamers, eigen kamers en zoekfunctie. |
| Catalogus en munteenheid | Meubels kopen met een virtuele munt; de munt verdien je (of koop je). |
| Vrienden | Vriendenlijst, verzoeken, zien wie online is, iemand volgen naar zijn kamer, privéberichten. |
| Ruilen | Twee spelers ruilen meubels in een ruilvenster dat beide partijen twee keer bevestigen. |
| Simpele spellen | Kleine spellen in kamers, zoals tegels kleuren in teams, of quizzen. |
| Moderatie | Woordfilter, kamereigenaar kan dempen/wegsturen, meldknop, beheerders. |

Pixelplein neemt **alleen deze genre-mechanieken** over.

### 1.1 Harde regels voor originaliteit

Elke bouwthread houdt zich hieraan. Een PR die dit breekt, wordt niet gemerged.

1. **Geen naam, merk of term van Habbo** in code, UI of assets: niet "Habbo", "Habbo Club", "furni", "credits", "duckets", "Bobba", "Hotel View", en geen namen van personages of kamers uit dat spel.
2. **Geen assets van Habbo of van fan-servers**: geen sprites, geluiden, lettertypes, kamerplattegronden, meubellijsten of catalogusteksten. Ook geen "Habbo-achtige" assetpakketten van internet.
3. **Geen nagemaakte UI**: geen kopie van hun werkbalk, venstervormen, kleuren of ballonstijl. Pixelplein heeft een eigen beeldtaal (zie 2.2).
4. **Geen protocolcompatibiliteit**: we implementeren geen bestaand serverprotocol (zoals dat van emulators). Het protocol van Pixelplein is eigen.
5. **Alle beelden zijn procedureel getekend of zelfgemaakt** en staan in deze repo.

---

## 2. Het spel: Pixelplein

### 2.1 Thema en namen

Pixelplein is een stadsplein met huizen eromheen: elke kamer is een "plek" aan het plein. Eigen woordenschat:

| Concept | Naam in Pixelplein |
|---|---|
| Wereld | het Plein |
| Kamer | Plek |
| Openbare kamer | Pleinplek |
| Kamerzoeker | Plattegrond |
| Meubel | Spul |
| Munteenheid | Knopen |
| Winkel/catalogus | Markt |
| Inventaris | Rugzak |
| Vriendenlijst | Buren |

De UI is Nederlands; teksten staan in één tabel zodat Engels later kan.

### 2.2 Beeldtaal

- **Projectie**: klassieke 2:1-isometrie (tegel 64×32 px). Dat is een genre-standaard, geen eigen ontwerp van een ander.
- **Stijl "Grote koppen"** (vastgesteld 8 december 2026, na drie stijlrondes): de combinatie van de varianten B5 "Grote koppen" en B6 "Veel detail". Het volledige design system staat op de pagina "Design system" van het design-artifact "Pixelplein · visuele stijl"; de scripts die alle plaatjes maken staan in `design/stijl/`.
- **Alles is een blok**: elk onderdeel van een figuur, meubel of voorwerp is een rechthoekig blok op het isometrische raster. Geen rondingen, geen schuine vlakken.
- **Drie egale tinten per blok**: bovenvlak licht (28% naar warm wit), linkervlak de basiskleur, rechtervlak schaduw (34% naar koel paars). Licht komt altijd van linksboven. Geen dithering, geen nerf- of stoftextuur en geen lichte randlijnen in een vlak.
- **Inktrand**: elk object en elke figuur krijgt een omlijning van 1 pixel in inkt `#2B2340`, alleen om het silhouet.
- **Detail als blokje**: laatjes, knoppen, kragen, dassen, zakjes, biezen en zolen zijn eigen blokjes van minstens 1 pixel diep, geen getekende lijnen.
- **Avatars**: hoofd 19 px, romp 12 px, benen 9 px; het hoofd is ongeveer even hoog als de rest. Gezicht op het voorvlak: ogen van 4×4 met een glimpixel, wenkbrauwen, een neus van 1×2, een mond en blosjes. Zes huidtinten, negen kapsels, zes hoofddeksels, acht outfits en zeven uitdrukkingen (gewoon, blij, verbaasd, knipoog, verdrietig, boos, slaperig). Vier kijkrichtingen, waarvan twee gespiegeld, en twee loopstanden.
- **Spul**: één meubeltaal voor alle objecten: hout of metaal als basis, fronten 1 tint donkerder, gouden beslag, kleine voorwerpen als losse laag. Objecten passen op hele tegels (1×1, 2×1, 2×2). De eerste catalogus telt 29 objecten.
- **Kamers**: rustige vloeren (tegels, planken of geblokt) en muren (effen, panelen of twee tinten met lijst), zodat figuren en spul opvallen. Muren blijven halfhoog (96 px).
- **Pixels zonder sprites**: de wereldcamera rendert naar een canvas van één pixel per logische schermpixel, zonder anti-aliasing, dat met harde randen in het venster komt. De client tekent de stijl "Zondagmiddag" (knikkerfiguren) nog; de overstap naar "Grote koppen" is de volgende bouwstap.
- **Tekstballonnen**: ronde wolkjes in de lichaamskleur van de spreker, die omhoog zweven en vervagen.
- **UI**: Bevy UI met een eigen kit (`crates/client/src/uikit.rs`, stijl "Speelblok", gekozen 8 december 2026 uit vijf opties op de pagina "UI-componenten" van de stijlgids). Een module zegt alleen wat een node is (`Look::Panel`, `Button`, `Primary`, `Danger`, `Tab`, `Tile`, `Field`, `Pill`, `Saldo`, `Badge`, `TitleBar(kleur)`) en in welke toestand (`On`, `Off`); de kit kiest kleuren, randen en schaduw. Elk blok heeft drie tinten zoals het spul (lichte bovenrand, basiskleur, schaduwrand onder) en een inktrand van 3 px; vensters zijn pastelgeel met een titelbalk in hun eigen kleur. Tekst in Nunito, koppen in Pixelify Sans (beide OFL, ingebakken in de client). Hoekig (optie B) is de standaard, ronde hoeken (optie E) is één schakelaar; spelers wisselen met de knop **Rond/Hoekig**. Alles wat je opent zit als icoonknop (`Look::Tool`) in de werkbalk linksonder; Geluid, hoeken en Account in een kleine rij rechtsboven. Een module zet zijn knop er met `spawn_tool` in, op een vaste plek (`slot`); de tekst van de knop wordt de tooltip. De statusbalk linksboven zegt alleen waar je bent en hoeveel er zijn (een klik op de plek opent de Plattegrond, op het aantal de lijst Mensen); wat er net gebeurde is een `Melding` (info, gelukt, let op, fout, actie met knop) bovenaan in het midden, met een gekleurd icoonblok per soort (`crates/client/src/melding.rs`); een vraag die bij één ding hoort (de springplank) staat bij dat ding en alleen als je dichtbij bent. Tooltips (`Tip`) staan boven een knop. Pixeliconen van 12×12 komen uit rasters in de code.
- **Geluid** (later, optioneel): zelfgemaakte korte synthgeluiden via `fundsp` of vooraf gegenereerde WAV's uit een script in de repo.

### 2.3 Kernlus

1. Speler opent de site, kiest een naam (gast) of logt in.
2. Komt op het Plein (een grote Pleinplek) en ziet andere spelers rondlopen.
3. Klikt op tegels om te lopen, typt om te praten.
4. Opent de Plattegrond, bezoekt plekken van anderen of maakt een eigen plek.
5. Verdient Knopen (dagbonus, spelletjes), koopt Spul op de Markt, richt zijn plek in.
6. Nodigt Buren uit, ruilt Spul, speelt een spelletje.

### 2.4 Eigen minispel: Kleurvlak

Een plek met een speelveld van tegels. Twee tot vier teams; elke tegel waarop je stapt kleurt naar jouw teamkleur. Na 90 seconden wint het team met de meeste tegels. Het spel gebruikt alleen bestaande mechanieken (lopen, tegels, tick-loop) en is dus goedkoop te bouwen.

---

## 3. Architectuur

### 3.1 Overzicht

```
 Browser (WASM)                       Server (native)
┌──────────────────────┐   WebSocket  ┌──────────────────────────────┐
│ pixelplein-client    │  JSON-frames │ pixelplein-server            │
│  Bevy + bevy_egui    │◄────────────►│  axum (HTTP + WS)            │
│  ewebsock            │              │  tokio: 1 task per plek      │
│  gebruikt: world,    │              │  sqlx + SQLite (later PG)    │
│  protocol            │              │  gebruikt: world, protocol   │
└──────────────────────┘              └──────────────────────────────┘
            ▲                                     ▲
            └──────── pixelplein-world ───────────┘
                     pure spellogica, geen IO
```

De server is **gezaghebbend**: de client vraagt ("ik wil naar tegel 5,7"), de server beslist (berekent de route, controleert rechten) en stuurt de uitkomst naar iedereen in de plek.

### 3.2 Cargo-workspace

```
pixelplein/
├─ Cargo.toml              # workspace
├─ crates/
│  ├─ world/               # pixelplein-world: rooster, hoogtekaart, isometrie, A*, meubelplaatsing
│  ├─ protocol/            # pixelplein-protocol: berichten client<->server (serde)
│  ├─ server/              # pixelplein-server: axum, plek-actors, database
│  ├─ client/              # pixelplein-client: Bevy, native + wasm32
│  └─ bot/                 # pixelplein-bot: headless testclient (tokio-tungstenite) voor tests en load
├─ assets/data/            # spul.ron, markt.ron, plattegronden.ron (eigen data)
├─ web/                    # index.html + build-script (trunk)
├─ docs/
└─ .github/workflows/ci.yml
```

### 3.3 Stack

| Laag | Keuze | Waarom |
|---|---|---|
| Taal | Rust stable (edition 2024) | Eén taal voor server, client en gedeelde logica. |
| Server-runtime | `tokio` | Standaard async-runtime. |
| HTTP/WebSocket | `axum` (met `ws`-feature) | Eenvoudig, goed onderhouden, serveert ook de WASM-bestanden. |
| Database | `sqlx` met SQLite, migraties in de repo | Geen aparte databaseserver nodig; later naar Postgres via dezelfde queries. |
| Wachtwoorden | `argon2` | Huidige aanbeveling voor wachtwoordhashing. |
| Serialisatie | `serde` + `serde_json` | Leesbaar tijdens ontwikkeling en testen. Een binaire codering (`postcard`) kan later achter dezelfde types. |
| Client-engine | `bevy` (laatste stabiele versie bij start M0, nu 0.17) | ECS houdt de client testbaar; draait native en in de browser (WebGL2/WebGPU). |
| Client-UI | `bevy_egui` | Snelle tekstinvoer, lijsten en vensters. |
| Client-netwerk | `ewebsock` | Eén WebSocket-API voor native en wasm. |
| WASM-build | `trunk` | Bouwt en serveert de client met één commando. |
| Testclient | `tokio-tungstenite` | Voor integratietests en loadtests van de server. |
| Logging | `tracing` | Server en client. |

Alternatief overwogen: `macroquad` in plaats van Bevy. Lichter en sneller te compileren, maar websockets in de browser vragen eigen JS-lijm en er is geen ECS of UI-bibliotheek van hetzelfde niveau. We kiezen Bevy; de spellogica zit in `world`, dus een wissel blijft mogelijk.

### 3.4 Spelwereld (`pixelplein-world`)

Pure Rust zonder IO of async, volledig met unit-tests te dekken. Bevat:

- **Coördinaten**: `TilePos { x: i16, y: i16 }`, hoogte `z` in halve stappen. Omrekening tegel ↔ scherm: `sx = (x - y) * 32`, `sy = (x + y) * 16 - z * 16`, en terug (klik naar tegel).
- **Plattegrond** (`RoomLayout`): ingelezen uit een tekstraster, bijvoorbeeld:
  ```
  xxxxxx
  x00000
  x00000
  x00111
  d00111
  ```
  `x` = geen tegel, `0`–`9` = hoogte, `d` = deur. Validatie: precies één deur, alles bereikbaar vanaf de deur.
- **Routeplanning**: A* over acht richtingen, geen hoeken afsnijden langs geblokkeerde tegels, maximaal één hoogtestap omhoog per stap (omlaag mag meer), avatars blokkeren elkaar niet tijdens het plannen maar wel bij het betreden (genre-gevoel: je loopt om iemand heen als die stilstaat).
- **Spul-plaatsing**: voetafdruk (b×l), rotatie (0/2/4/6), stapelhoogte, eigenschappen `zitbaar`, `beloopbaar`, `stapelbaar`. Functies `can_place(...)` en `tile_height_with_items(...)`.
- **Simulatiestap**: `Room::tick()` zet elke lopende avatar één tegel verder op zijn route; de server roept dit elke **500 ms** aan.

### 3.5 Protocol (`pixelplein-protocol`)

Twee enums met `#[serde(tag = "t")]`:

```rust
enum ClientMsg {
    Hello { version: u32, token: Option<String>, guest_name: Option<String> },
    JoinRoom { room_id: RoomId, password: Option<String> },
    LeaveRoom,
    WalkTo { pos: TilePos },
    Chat { text: String, mode: ChatMode },   // Say | Shout | Whisper(target)
    Gesture { kind: GestureKind },           // Wave | Dance | Sit
    // later: PlaceItem, MoveItem, PickupItem, UseItem, Buy, TradeX, FriendX ...
    Ping { nonce: u32 },
}

enum ServerMsg {
    Welcome { user: UserInfo, protocol: u32 },
    RoomSnapshot { room: RoomInfo, layout: String, avatars: Vec<AvatarState>, items: Vec<ItemState> },
    AvatarJoined { avatar: AvatarState },
    AvatarLeft { id: AvatarId },
    AvatarMoves { moves: Vec<AvatarStep> },  // één bericht per tick met alle stappen
    ChatMessage { from: AvatarId, text: String, mode: ChatMode },
    Error { code: ErrorCode, message: String },
    Pong { nonce: u32 },
}
```

Regels: één JSON-object per WebSocket-tekstframe; `PROTOCOL_VERSION` als constante, de server weigert een andere versie met een duidelijke fout; elk berichttype heeft een roundtrip-test.

### 3.6 Server (`pixelplein-server`)

- `axum`-router: `GET /` en `/pkg/*` serveren de WASM-client, `GET /ws` upgradet naar WebSocket, `GET /health` voor monitoring.
- **Sessietaak** per verbinding: leest `ClientMsg`, valideert, stuurt door naar de juiste plek.
- **Plek-actor** per actieve plek: een tokio-taak met een `mpsc`-inbox en een `tokio::time::interval` van 500 ms. De taak bezit de `world::Room` en de lijst verbonden spelers; niemand anders muteert die staat. Een lege plek stopt na 60 seconden en wordt bij een nieuwe bezoeker opnieuw geladen.
- **Register** (`RoomRegistry`): `DashMap<RoomId, RoomHandle>` om plekken te vinden of te starten.
- **Validatie en limieten**: chat max. 120 tekens, max. 5 chatberichten per 5 s, max. 10 `WalkTo` per seconde, naam 3–16 tekens `[A-Za-z0-9_-]`.
- **Configuratie** via omgevingsvariabelen (`PIXELPLEIN_ADDR`, `DATABASE_URL`).

### 3.7 Client (`pixelplein-client`)

Bevy-app met plugins die los te testen zijn:

| Plugin | Taak |
|---|---|
| `IsoRenderPlugin` | Tekent vloer, muren, spul en avatars als meshes; diepte-sortering op `x + y + z`. |
| `CameraPlugin` | Slepen om te pannen, scrollen om te zoomen. |
| `InputPlugin` | Klik → tegel (via `world`), hover-markering. |
| `NetPlugin` | `ewebsock`-verbinding, zet `ServerMsg` om in Bevy-events; stuurt `ClientMsg`. |
| `AvatarPlugin` | Avatars spawnen, vloeiend interpoleren tussen tegels (500 ms per stap), wiebelanimatie. |
| `ChatPlugin` | Invoerveld (egui), ballonnen die omhoog schuiven en na 10 s vervagen. |
| `UiPlugin` | Plattegrond, Markt, Rugzak, Buren (vanaf latere mijlpalen). |

Offline-modus (`--offline`): de client draait een lokale `world::Room` zonder server. Handig voor M4 en voor het testen van rendering.

### 3.8 Database (vanaf M8)

```
users(id, name UNIQUE, password_hash, created_at, knopen, appearance_json, role)
sessions(token PK, user_id, expires_at)
rooms(id, owner_id, name, description, layout_key, door_mode, password_hash, max_users, wall_color, floor_color)
room_rights(room_id, user_id)
item_defs  → uit assets/data/spul.ron (niet in DB)
items(id, def_key, owner_id, room_id NULL, x, y, z, rot, state)   -- room_id NULL = in rugzak
friendships(user_a, user_b, status, created_at)
messages(id, from_id, to_id, text, sent_at, read)
transactions(id, user_id, delta, reason, created_at)   -- audit van Knopen
bans(id, user_id, room_id NULL, until, reason)
```

Alle Knopen- en ruilmutaties gaan in één SQL-transactie.

### 3.9 Teststrategie

| Laag | Hoe |
|---|---|
| `world` | Unit-tests + property-tests (`proptest`) voor routeplanning en plaatsing. |
| `protocol` | Roundtrip-tests per bericht; snapshot van JSON-vorm (`insta`). |
| `server` | Integratietests die een echte server op een willekeurige poort starten en met `pixelplein-bot` verbinden: inloggen, plek in, lopen, chatten, broadcast controleren. |
| `client` | Logica in pure functies/systems met Bevy's `App::update()` in tests (headless, `MinimalPlugins`); de controles bouwen ook de `wasm32-unknown-unknown`-target. |
| End-to-end | `pixelplein-bot --users 50 --seconds 60` als loadtest; validatiethreads draaien dit. |

Controles (lokaal, via `scripts/check.sh`): `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace`, `cargo build -p pixelplein-client --target wasm32-unknown-unknown` en `trunk build --release`.

GitHub Actions draait **niet automatisch** (om Actions-minuten te sparen): de workflow `.github/workflows/ci.yml` start alleen handmatig (`workflow_dispatch`). Bouw- en validatiethreads draaien de controles zelf en zetten de uitkomst in de PR.

---

## 4. Mijlpalen

Elke mijlpaal is één PR naar `main`, bouwbaar en testbaar op zichzelf, met alle controles uit 3.9 lokaal groen. Afhankelijkheden staan erbij; mijlpalen zonder onderlinge afhankelijkheid kunnen tegelijk gebouwd worden.

### Fase A — MVP (lopen, samen zijn, praten)

**M0 · Skelet en CI** — *geen afhankelijkheden*
- Workspace met de vijf crates (lege maar compilerende stubs), `rust-toolchain.toml`, `.gitignore`, licentie (MIT OR Apache-2.0), controles zoals in 3.9 (`scripts/check.sh` en een handmatig te starten workflow), `web/index.html` + `Trunk.toml`.
- Klaar als: `scripts/check.sh` groen; `cargo run -p pixelplein-server` logt "luistert op …"; `trunk build` levert een leeg Bevy-venster in de browser.

**M1 · Wereldlogica** — *na M0*
- `world`: `TilePos`, isometrische omrekening (beide richtingen), `RoomLayout::parse` met validatie, A* met de regels uit 3.4, `Room` met avatars en `tick()`.
- Klaar als: unit-tests voor omrekening (rondreis klik→tegel→scherm), parse-fouten, routes om obstakels, geen hoek afsnijden, hoogteregels; proptest: elke gevonden route is aaneengesloten en geldig.

**M2 · Protocol** — *na M0, parallel met M1*
- `protocol`: berichten uit 3.5 (MVP-deel), `PROTOCOL_VERSION`, gedeelde id-types.
- Klaar als: roundtrip- en snapshottests voor elk bericht.

**M3 · Server: aanwezigheid, lopen, chat** — *na M1 en M2*
- axum-server met `/ws` en `/health`, gastlogin via `Hello`, één vaste Pleinplek, plek-actor met 500 ms-tick, `WalkTo` → route → `AvatarMoves`, `Chat` → `ChatMessage`, limieten uit 3.6, `pixelplein-bot` als bibliotheek + CLI.
- Klaar als: integratietest met 3 bots: alle drie zien elkaars binnenkomst, beweging en chat; ongeldige berichten geven `Error`; bot-loadtest met 50 gebruikers 60 s zonder fouten.

**M4 · Client: plek tekenen en lokaal lopen** — *na M1, parallel met M2/M3*
- Bevy-client (native + wasm) met `IsoRenderPlugin`, `CameraPlugin`, `InputPlugin`, procedurele vloer/muren en één procedurele avatar; offline-modus waarin klikken een route laat lopen.
- Klaar als: wasm-build slaagt; headless test dat een klik op schermcoördinaat de juiste tegel kiest; handmatige check met schermafbeelding in de PR.

**M5 · Client online: samen in een plek** — *na M3 en M4* → **MVP**
- `NetPlugin`, `AvatarPlugin` (interpolatie), `ChatPlugin` (invoer + ballonnen), naamlabels, verbindingsstatus en herverbinden.
- Klaar als: twee browsertabs zien elkaar lopen en praten via een lokale server; headless test dat een `AvatarMoves`-event tot de juiste interpolatie leidt; server serveert de wasm-build op `/`.

### Fase B — inrichten en plekken

**M6 · Avatar aanpassen** — *na M5*
- Procedurele avatar uit 2.2 met `Appearance`-struct (in protocol), editorvenster, server bewaart uiterlijk per sessie. Gebaren: zwaaien, dansen, zitten.
- Klaar als: wijziging is direct zichtbaar voor anderen; tests voor validatie van `Appearance`.

**M7 · Spul plaatsen** — *na M5*
- `assets/data/spul.ron` met ~12 eigen, procedureel getekende spullen (stoel, bank, tafel, plant, lamp, kast, kleed, kruk, bed, scheidingswand, tegelvloer, bord). `world`: plaatsing, rotatie, stapelen, zitten. Server: `PlaceItem/MoveItem/RotateItem/PickupItem` (voorlopig: iedereen in een testplek heeft rechten, spul uit een vaste testrugzak). Client: slepen, draaien, oppakken.
- Klaar als: unit-tests voor plaatsingsregels; integratietest dat plaatsing bij alle bots aankomt; avatar loopt om spul heen en zit op een stoel.

**M8 · Accounts en opslag** — *na M5 (kan parallel met M6/M7)*
- `sqlx` + SQLite + migraties, registreren/inloggen (argon2) via HTTP-endpoints, sessietoken in `Hello`, gebruikers en uiterlijk opgeslagen. Gasten blijven mogelijk.
- Klaar als: tests voor registreren, verkeerd wachtwoord, token verlopen; server herstart zonder verlies van accounts.

**M9 · Plekken en Plattegrond** — *na M7 en M8*
- Eigen plek maken (keuze uit 6 eigen plattegronden), instellingen (naam, omschrijving, deur open/slot/wachtwoord, max. bezoekers, kleuren), rechten geven, spul blijft bewaard in de plek. Plattegrond: Pleinplekken, populair (op aantal bezoekers), mijn plekken, zoeken.
- Klaar als: integratietests voor rechten (zonder rechten geen plaatsen), wachtwoorddeur, vol = weigeren; spul staat er na herstart nog.

### Fase C — economie en sociaal

**M10 · Knopen, Markt en Rugzak** — *na M9*
- `assets/data/markt.ron` met pagina's en prijzen, dagbonus, kopen in één transactie met auditregel, Rugzak-venster, spul vanuit Rugzak plaatsen.
- Klaar als: tests dat dubbel klikken niet dubbel afschrijft, saldo nooit negatief, gelijktijdige aankopen consistent.

**M11 · Buren en berichten** — *na M8*
- Burenverzoeken, lijst met online-status, volgen naar plek, privéberichten (ook offline afgeleverd).
- Klaar als: integratietests voor verzoek→accepteer→status→bericht.

**M12 · Ruilen** — *na M10 en M11*
- Ruilvenster: beide kanten leggen spul in, iedere wijziging reset bevestigingen, twee keer bevestigen, atomaire wissel.
- Klaar als: tests voor annuleren, wijzigen na bevestigen, verbinding verbroken midden in ruil, spul dat ondertussen verdwenen is.

### Fase D — leven in de plekken

**M13 · Interactief spul** — *na M7*
- Toestanden (lamp aan/uit), dobbelsteen (server-random), teleportpaar tussen plekken, deurmat die je naar een andere plek stuurt.
- Klaar als: toestand is gedeeld en blijft bewaard; tests voor teleport tussen twee plek-actors.

**M14 · Minispel Kleurvlak** — *na M13*
- Spel uit 2.4 als plek-modus met teams, timer en scorebord; Knopen als beloning (na M10).
- Klaar als: integratietest met 4 bots die een volledig spel spelen met deterministische uitslag.

**M15 · Moderatie en veiligheid** — *na M9*
- Woordfilter (configureerbare lijst), dempen/wegsturen/verbannen door eigenaar, meldknop met opslag, beheerdersrol met globale ban, verder aangescherpte limieten.
- Klaar als: tests per maatregel.

**M16 · Uitrol** — *na M5, bij te werken na elke fase*
- Dockerfile (multi-stage: server + wasm-build), `docker compose up` start alles, volume voor SQLite, healthcheck.
- Klaar als: `docker compose up` en de browser op `localhost:8080` toont de MVP.

### Afhankelijkheden in één oogopslag

```
M0 ─┬─ M1 ─┬─────────── M3 ─┐
    │      └─ M4 ──────────┐│
    └─ M2 ─────────── M3   ││
                           M5 (MVP) ─┬─ M6
                                     ├─ M7 ─┬─ M9 ─┬─ M10 ─┐
                                     │      │      └─ M15  ├─ M12
                                     ├─ M8 ─┤              │
                                     │      └─ M11 ────────┘
                                     ├─ M13 ─ M14
                                     └─ M16
```

Parallel te bouwen: M1+M2 (na M0), M4 naast M2/M3, en na de MVP M6, M7, M8, M13 en M16.

---

## 5. Werkafspraken voor bouw- en validatiethreads

- **Bouwthread**: één mijlpaal, één branch `mN-korte-naam`, één draft-PR. De PR noemt de mijlpaal, wat er gebouwd is en hoe het getest is. Geen werk buiten de scope van de mijlpaal; ontdekte extra's worden een notitie in de PR.
- **Validatiethread**: checkt de PR uit, draait `scripts/check.sh` lokaal, leest de "klaar als"-criteria na, draait waar relevant de bot-loadtest, controleert de originaliteitsregels (1.1), en geeft een oordeel met bevindingen. Gaat terug naar de bouwthread bij fouten.
- **Code**: Engels in identifiers, Nederlands in UI-teksten; `clippy -D warnings`; geen `unwrap()` in servercode buiten tests.
- **Ontwerpwijzigingen** gaan via een PR op dit document.
