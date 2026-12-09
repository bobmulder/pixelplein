# Werken aan Pixelplein (voor Claude en andere agents)

Schrijf in het Nederlands: code-commentaar, commits, PR's en teksten in het spel.

## Machine klaarzetten

`bash scripts/cloud-setup.sh` installeert alles wat nodig is (Bevy-systeembibliotheken, Rust met het wasm32-doel, trunk, wasm-bindgen, wasm-opt) en haalt de crates op met `cargo fetch`. Het script mag vaker draaien; wat er al is, slaat het over. In de Claude Code-cloudomgeving van dit project staat het als setupscript, dus daar is alles er al bij de start.

## Nieuwe functies achter een feature flag

Elke nieuwe functie die spelers merken, komt achter een eigen flag, zodat een beheerder hem zonder uitrol aan en uit kan zetten:

1. Voeg een `Flag` toe in `crates/protocol/src/flags.rs` (achteraan in `Flag::ALLE`, met een vaste sleutel in `snake_case`, een naam in `crates/tekst` en een omschrijving), met de goede `standaard()`. Een functie die nog niet af is, krijgt standaard `FlagStand::Beheerders`: dan proberen beheerders hem op de testserver en zet Bob hem aan met `/flag sleutel aan`.
2. Laat de server weigeren wat uit staat: een `ClientMsg` in `flag_voor` (`crates/server/src/session/flags.rs`), en wat de hele plek raakt met `flags.voor_iedereen(..)` in de plek. Opruimen, wissen en melden blijven altijd kunnen.
3. Laat de client de knop verbergen: `FlagKnop(Flag::..)` op de knop, of `ServerFlags` lezen (`crates/client/src/net.rs`).
4. Een integratietest die de functie met de flag uit weigert.

## Meubelcatalogus

Alle spul, kleding en huisdieren staan met hun echte plaatjes (elke kleur, draairichting en stand), prijs en interactie in de [Pixelplein-catalogus](https://claude.ai/artifact/MRkzg6DUbBFQ6PJgaxiceV). Daar staat ook het bord *Ideeën en ontwerpen*, waar Bob nieuwe voorstellen ziet en erop reageert.

- Voeg je spul, kleding of een dier toe, of verander je hoe iets eruitziet: werk de catalogus bij nadat je PR gemerged is. `python3 scripts/catalogus.py` tekent alles opnieuw met de code van het spel (`crates/client/examples/catalogus.rs`) en zet de pagina in `target/catalogus/`. Publiceer die map daarna als nieuwe versie van het artifact (slug `a56bbc76-39a5-464b-a69e-656981c5e722`, met `publish_files`: `index.html`, `data.json` en alle `vel-*.png`; haal vellen die er niet meer zijn weg met `remove`).
- Bouw je iets dat op het bord stond, zet de status daar op *gebouwd*.
- De pagina zelf staat in `scripts/catalogus/index.html`.

## Controleren

- Tijdens het werk: `scripts/check.sh --snel` (fmt, clippy, clippy voor wasm32 en de tests).
- Vlak voor het mergen: `scripts/check.sh` (alles, met `cargo audit` en de trunk-releasebuild die ook de uitrol doet). Een PR gaat pas naar main als deze groen is.
- Eén crate of één test: `cargo test -p pixelplein-server ruil` is veel sneller dan de hele workspace.

De integratietests staan per crate in één testbinary (`crates/*/tests/integratie/`). Zet een nieuw testbestand daar neer en voeg het toe aan `main.rs`; een los bestand in `tests/` wordt een eigen binary die opnieuw heel Bevy of de server linkt.

## Migraties

Een nieuwe migratie van de server maak je met `scripts/nieuwe-migratie.sh <naam>`: het nummer is het tijdstip in UTC (`20261209193000_naam.sql`), zodat parallelle PR's niet meer allebei hetzelfde volgnummer pakken. De oude reeks 0001 t/m 0029 blijft zoals hij is; `scripts/migraties.sh` (in `check.sh` en bij de uitrol) weigert een nieuw kort nummer of een dubbel nummer.

## Schijfruimte

Een sessie heeft een vaste hoeveelheid schijf, en `target/` groeit snel (de wasm-releasebuild staat apart in `target/wasm32-unknown-unknown`). `scripts/check.sh` ruimt `target/` vanzelf op als er minder dan 4 GB vrij is (`PIXELPLEIN_MIN_VRIJ_GB` verandert die grens). Zelf opruimen: `cargo clean`, of alleen de wasm-builds met `rm -rf target/wasm32-unknown-unknown dist`.

## Changelog ("Wat is nieuw")

Bob leest in `docs/CHANGELOG.md` (en in het spel onder **Wat is nieuw**) wat er wanneer is uitgebracht. Die lijst vult zichzelf: bij elke uitrol zet `scripts/changelog.py` de gemergde PR's die er nog niet in staan erbij, per dag.

- Zet in elke PR-beschrijving één regel `Wat is nieuw: <één zin in gewone taal>`. Schrijf voor Bob en voor spelers, zonder techniek: wat kun je nu, wat is er anders, wat is opgelost. Zonder die regel wordt het de PR-titel.
- Verandert er niets in het spel (tests, uitrol, beveiliging, documentatie), begin de zin dan met `Achter de schermen:`. Die regels staan wel in de changelog, niet in het venster in het spel.
- `Wat is nieuw: -` laat een PR helemaal weg (bijvoorbeeld een PR die alleen een andere PR repareert).
- Bewerk `docs/CHANGELOG.md` niet zelf in je PR: dan botsen de parallelle PR's. Een regel achteraf verbeteren mag wel, in een eigen kleine PR.
