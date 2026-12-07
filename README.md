# Pixelplein

Een origineel isometrisch sociaal spel in de browser, gebouwd in Rust: loop met je eigen avatar door plekken, praat in tekstballonnen, richt je eigen plek in en ontmoet je buren.

- Ontwerp, architectuur en mijlpalen: [docs/ONTWERP.md](docs/ONTWERP.md)
- Stack: Rust-server (tokio + axum, WebSockets, sqlx/SQLite) en Rust-client (Bevy + bevy_egui, gecompileerd naar WebAssembly).

Pixelplein is geen kopie van een bestaand spel. Alle beelden worden procedureel getekend of zijn zelfgemaakt; zie de originaliteitsregels in het ontwerp.

## Status

Ontwerpfase. De bouw volgt de mijlpalen M0 t/m M16 in het ontwerpdocument.
