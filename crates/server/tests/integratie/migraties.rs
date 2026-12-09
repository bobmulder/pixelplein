//! De migraties van de server: de oude reeks 0001 t/m 0029 zonder gat,
//! elke nieuwe migratie genoemd naar zijn tijdstip (JJJJMMDDUUMMSS, zie
//! scripts/nieuwe-migratie.sh), elk nummer één keer, en ze lopen allemaal
//! op een lege database. Met doorlopende nummers voegden twee PR's steeds
//! allebei 0028 toe; apart groen, samen startte de server niet meer.

use std::collections::BTreeMap;

use pixelplein_server::Db;

/// Het laatste nummer van de oude, doorlopende reeks.
const LAATSTE_OUDE: u64 = 29;

#[test]
fn every_migration_has_its_own_number() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
    let mut by_number: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(dir).expect("migrations") {
        let name = entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        if !name.ends_with(".sql") {
            continue;
        }
        let prefix = name.split('_').next().unwrap_or_default();
        let number = prefix
            .parse::<u64>()
            .unwrap_or_else(|_| panic!("{name}: begint niet met een nummer"));
        match prefix.len() {
            4 => assert!(
                number <= LAATSTE_OUDE,
                "{name}: maak een nieuwe migratie met scripts/nieuwe-migratie.sh"
            ),
            14 => assert!(
                prefix.starts_with("20"),
                "{name}: het nummer is het tijdstip in UTC, JJJJMMDDUUMMSS"
            ),
            _ => panic!("{name}: maak een nieuwe migratie met scripts/nieuwe-migratie.sh"),
        }
        by_number.entry(number).or_default().push(name);
    }
    let twice: Vec<_> = by_number.values().filter(|names| names.len() > 1).collect();
    assert!(
        twice.is_empty(),
        "migratienummers die vaker voorkomen: {twice:?}; maak je migratie opnieuw met scripts/nieuwe-migratie.sh"
    );
    let old: Vec<u64> = by_number
        .keys()
        .copied()
        .filter(|n| *n <= LAATSTE_OUDE)
        .collect();
    let expected: Vec<u64> = (1..=LAATSTE_OUDE).collect();
    assert_eq!(
        old, expected,
        "de oude reeks 0001 t/m 0029 loopt niet zonder gat door"
    );
}

#[tokio::test]
async fn all_migrations_run_on_an_empty_database() {
    Db::memory().await.expect("alle migraties lopen");
}
