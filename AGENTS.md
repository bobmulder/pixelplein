# Werken aan Pixelplein (voor Claude en andere agents)

Schrijf in het Nederlands: code-commentaar, commits, PR's en teksten in het spel.

## Machine klaarzetten

`bash scripts/cloud-setup.sh` installeert alles wat nodig is (Bevy-systeembibliotheken, Rust met het wasm32-doel, trunk, wasm-bindgen, wasm-opt) en haalt de crates op met `cargo fetch`. Het script mag vaker draaien; wat er al is, slaat het over. In de Claude Code-cloudomgeving van dit project staat het als setupscript, dus daar is alles er al bij de start.

## Controleren

- Tijdens het werk: `scripts/check.sh --snel` (fmt, clippy, clippy voor wasm32 en de tests).
- Vlak voor het mergen: `scripts/check.sh` (alles, met de trunk-releasebuild die ook de uitrol doet). Een PR gaat pas naar main als deze groen is.
- Eén crate of één test: `cargo test -p pixelplein-server ruil` is veel sneller dan de hele workspace.

De integratietests staan per crate in één testbinary (`crates/*/tests/integratie/`). Zet een nieuw testbestand daar neer en voeg het toe aan `main.rs`; een los bestand in `tests/` wordt een eigen binary die opnieuw heel Bevy of de server linkt.

## Schijfruimte

Een sessie heeft een vaste hoeveelheid schijf, en `target/` groeit snel (de wasm-releasebuild staat apart in `target/wasm32-unknown-unknown`). `scripts/check.sh` ruimt `target/` vanzelf op als er minder dan 4 GB vrij is (`PIXELPLEIN_MIN_VRIJ_GB` verandert die grens). Zelf opruimen: `cargo clean`, of alleen de wasm-builds met `rm -rf target/wasm32-unknown-unknown dist`.
