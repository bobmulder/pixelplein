//! De migraties van de server: elk nummer één keer, zonder gat, en ze
//! lopen allemaal op een lege database. Twee PR's die elk migratie 0010
//! toevoegen zijn apart groen, maar samen start de server niet meer.

use std::collections::BTreeMap;

use pixelplein_server::Db;

#[test]
fn every_migration_has_its_own_number_without_gaps() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
    let mut by_number: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(dir).expect("migrations") {
        let name = entry
            .expect("entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        if !name.ends_with(".sql") {
            continue;
        }
        let number = name
            .split('_')
            .next()
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("{name}: begint niet met een nummer"));
        by_number.entry(number).or_default().push(name);
    }
    let twice: Vec<_> = by_number.values().filter(|names| names.len() > 1).collect();
    assert!(
        twice.is_empty(),
        "migratienummers die vaker voorkomen: {twice:?}; geef je eigen migratie het eerstvolgende vrije nummer"
    );
    let numbers: Vec<u32> = by_number.keys().copied().collect();
    let expected: Vec<u32> = (1..=u32::try_from(numbers.len()).expect("few")).collect();
    assert_eq!(
        numbers, expected,
        "de migratienummers lopen niet zonder gat door"
    );
}

#[tokio::test]
async fn all_migrations_run_on_an_empty_database() {
    Db::memory().await.expect("alle migraties lopen");
}
