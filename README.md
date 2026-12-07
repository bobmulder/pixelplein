# Pixelplein

Een origineel isometrisch sociaal spel in de browser, gebouwd in Rust: loop met je eigen avatar door plekken, praat in tekstballonnen, richt je eigen plek in en ontmoet je buren.

- Ontwerp, architectuur en mijlpalen: [docs/ONTWERP.md](docs/ONTWERP.md)
- Stack: Rust-server (tokio + axum, WebSockets, sqlx/SQLite) en Rust-client (Bevy + bevy_egui, gecompileerd naar WebAssembly).

Pixelplein is geen kopie van een bestaand spel. Alle beelden worden procedureel getekend of zijn zelfgemaakt; zie de originaliteitsregels in het ontwerp.

## Aan de slag

Benodigd: [rustup](https://rustup.rs) (de juiste toolchain en de wasm-target komen uit `rust-toolchain.toml`) en voor de browserclient [trunk](https://trunkrs.dev). Op Linux heeft Bevy een paar systeembibliotheken nodig:

```sh
sudo apt-get install pkg-config libudev-dev libasound2-dev libwayland-dev libxkbcommon-dev
```

| Wat | Commando |
|---|---|
| Server starten (standaard op `127.0.0.1:8080`, aan te passen met `PIXELPLEIN_ADDR`) | `cargo run -p pixelplein-server` |
| Loadtest tegen een draaiende server (50 bots, 60 s) | `cargo run --release -p pixelplein-bot -- --users 50 --seconds 60` |
| Client native starten | `cargo run -p pixelplein-client` |
| Client in de browser (bouwt naar `dist/`) | `trunk build --release` (met wasm-opt) of `trunk serve` (op `http://127.0.0.1:8081`) |
| Alles testen | `cargo test --workspace` |
| Alle controles (fmt, clippy, tests, wasm, trunk) | `scripts/check.sh` |

De client draait voorlopig offline met een eigen proefplek: klik op een tegel om erheen te lopen, sleep om te schuiven en scroll om te zoomen.

GitHub Actions draait niet automatisch; de workflow is met de hand te starten via het tabblad Actions.

## Opbouw

| Crate | Taak |
|---|---|
| `crates/world` | Pure spellogica: rooster, isometrie, routeplanning. Geen IO. |
| `crates/protocol` | Berichten tussen client en server. |
| `crates/server` | Gezaghebbende server (axum + tokio): `/ws` voor het spel, `/health` voor monitoring. |
| `crates/client` | Bevy-client, native en WebAssembly. |
| `crates/bot` | Headless testclient voor integratie- en loadtests. |

## Status

M0 (skelet en CI) staat. M3 (server: gasten, het Plein, lopen en chat, plus de testbot) wacht op M1 en M2. De bouw volgt de mijlpalen M0 t/m M16 in het ontwerpdocument.

## Licentie

Naar keuze [MIT](LICENSE-MIT) of [Apache-2.0](LICENSE-APACHE).
