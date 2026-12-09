//! Integratietests voor de back-ups: een kopie maken van een database in
//! gebruik, oude kopieën opruimen, en controleren voor het terugzetten.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pixelplein_server::Db;
use pixelplein_server::backup;

/// Een lege map per test, onder de doelmap van cargo.
fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("backup-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("map");
    dir
}

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn url(path: &Path) -> String {
    format!("sqlite://{}", path.display())
}

fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .expect("map lezen")
        .map(|e| e.expect("regel").file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

#[tokio::test]
async fn kopie_van_een_database_in_gebruik_is_compleet() {
    let dir = fresh_dir("in-gebruik");
    let db_path = dir.join("pixelplein.db");
    // De server houdt de database open terwijl de back-up loopt.
    let db = Db::open(&url(&db_path)).await.expect("database");
    db.register("Noor", "noor@example.org", "geheimpje")
        .await
        .expect("account");

    let copies = dir.join("backups");
    let made = backup::make(&url(&db_path), &copies, "nacht", 7, at(1_796_785_445))
        .await
        .expect("back-up");
    assert_eq!(
        made.path,
        copies.join("nacht-2026-12-09T030405Z.db"),
        "naam met de tijd"
    );
    assert!(made.bytes > 0);
    assert!(made.removed.is_empty());
    // Eén los bestand: geen -wal of -shm, en geen tijdelijk bestand.
    assert_eq!(names(&copies), vec!["nacht-2026-12-09T030405Z.db"]);

    let found = backup::check(&made.path).await.expect("controle");
    assert_eq!(found.users, 1);

    // Wat er na de back-up gebeurt, zit er niet in.
    db.register("Sam", "sam@example.org", "geheimpje")
        .await
        .expect("tweede account");
    assert_eq!(backup::check(&made.path).await.expect("controle").users, 1);

    // De kopie werkt als database van de server.
    db.close().await;
    let restored = Db::open(&url(&made.path)).await.expect("teruggezet");
    restored
        .login("Noor", "geheimpje")
        .await
        .expect("Noor kan inloggen op de kopie");
    restored.close().await;
}

#[tokio::test]
async fn alleen_de_nieuwste_kopieen_blijven_staan() {
    let dir = fresh_dir("opruimen");
    let db_path = dir.join("pixelplein.db");
    let db = Db::open(&url(&db_path)).await.expect("database");
    db.close().await;
    let copies = dir.join("backups");

    // Een kopie van een andere soort en een eigen bestand blijven staan.
    backup::make(&url(&db_path), &copies, "voor-uitrol", 3, at(10))
        .await
        .expect("voor de uitrol");
    std::fs::write(copies.join("nacht-mijn-eigen.db"), b"bewaren").expect("eigen bestand");

    for day in 0..9u64 {
        let made = backup::make(&url(&db_path), &copies, "nacht", 7, at(day * 86_400 + 3600))
            .await
            .expect("back-up");
        let expected = usize::try_from(day.saturating_sub(6)).map_or(0, |n| n.min(1));
        assert_eq!(made.removed.len(), expected, "dag {day}");
    }

    assert_eq!(
        names(&copies),
        vec![
            "nacht-1970-01-03T010000Z.db",
            "nacht-1970-01-04T010000Z.db",
            "nacht-1970-01-05T010000Z.db",
            "nacht-1970-01-06T010000Z.db",
            "nacht-1970-01-07T010000Z.db",
            "nacht-1970-01-08T010000Z.db",
            "nacht-1970-01-09T010000Z.db",
            "nacht-mijn-eigen.db",
            "voor-uitrol-1970-01-01T000010Z.db",
        ]
    );
}

#[tokio::test]
async fn een_kopie_maakt_geen_nieuwe_database() {
    let dir = fresh_dir("geen-database");
    let missing = dir.join("bestaat-niet.db");
    let result = backup::make(&url(&missing), &dir.join("backups"), "nacht", 7, at(0)).await;
    assert!(result.is_err());
    assert!(!missing.exists(), "geen lege database aangemaakt");
    assert!(names(&dir.join("backups")).is_empty(), "geen halve kopie");
}

#[tokio::test]
async fn een_kopie_migreert_de_database_niet() {
    let dir = fresh_dir("niet-migreren");
    let db_path = dir.join("oud.db");
    // Een database van een andere versie: hier één tabel zonder migraties.
    let pool = sqlx::SqlitePool::connect(&format!("{}?mode=rwc", url(&db_path)))
        .await
        .expect("database");
    sqlx::query("CREATE TABLE iets (x INTEGER)")
        .execute(&pool)
        .await
        .expect("tabel");
    pool.close().await;

    let made = backup::make(
        &url(&db_path),
        &dir.join("backups"),
        "voor-uitrol",
        3,
        at(0),
    )
    .await
    .expect("back-up");
    let pool = sqlx::SqlitePool::connect(&url(&db_path))
        .await
        .expect("database");
    let tables: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .fetch_all(&pool)
            .await
            .expect("tabellen");
    pool.close().await;
    assert_eq!(tables, vec!["iets"], "origineel onveranderd");
    // Geen tabellen van Pixelplein: controleren zegt dat dit niet klopt.
    assert!(backup::check(&made.path).await.is_err());
}

#[tokio::test]
async fn controle_weigert_kapotte_bestanden() {
    let dir = fresh_dir("kapot");
    let junk = dir.join("rommel.db");
    std::fs::write(
        &junk,
        b"dit is geen database, maar wel lang genoeg om te lijken",
    )
    .expect("rommel");
    assert!(backup::check(&junk).await.is_err());
    assert!(backup::check(&dir.join("weg.db")).await.is_err());
}
