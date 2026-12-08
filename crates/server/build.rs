//! Bouwt de server opnieuw als er een migratie bijkomt of verandert:
//! `sqlx::migrate!` leest de map tijdens het compileren, en zonder deze
//! regel ziet cargo een nieuw bestand daar niet.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
