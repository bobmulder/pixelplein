//! Back-ups van de SQLite-database: een kopie maken terwijl de server
//! draait, oude kopieën opruimen en een kopie controleren voordat hij wordt
//! teruggezet (`deploy/terugzetten.sh`).
//!
//! Een kopie komt van `VACUUM INTO`: SQLite schrijft dan in één leestransactie
//! een complete, samengeperste database weg, ook als de server er op dat
//! moment in schrijft. De kopie krijgt eerst een tijdelijke naam, wordt
//! gecontroleerd en heet pas daarna `SOORT-JJJJ-MM-DDTUUMMSSZ.db`. Een
//! half geschreven kopie telt dus nooit mee.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use crate::db::DbError;

/// Hoeveel kopieën van één soort er blijven staan als niemand iets zegt.
pub const DEFAULT_KEEP: usize = 7;

/// De soort voor de nachtelijke kopie.
pub const DEFAULT_KIND: &str = "nacht";

/// Wat een gelukte kopie oplevert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// Waar de nieuwe kopie staat.
    pub path: PathBuf,
    /// Grootte van de kopie in bytes.
    pub bytes: u64,
    /// De oude kopieën die zijn weggegooid.
    pub removed: Vec<PathBuf>,
}

/// Wat [`check`] over een kopie weet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checked {
    /// Aantal accounts in de kopie.
    pub users: i64,
    /// Aantal plekken in de kopie.
    pub rooms: i64,
}

/// Maakt een kopie van de database op `db_url` in `dir` en laat daarna van
/// de soort `kind` alleen de nieuwste `keep` staan. `now` geeft de tijd in
/// de bestandsnaam.
///
/// De database wordt niet gemigreerd: zo kan een nieuwe versie van de
/// server een kopie maken van de database van de oude, vlak voor de
/// uitrol, zonder er iets aan te veranderen.
pub async fn make(
    db_url: &str,
    dir: &Path,
    kind: &str,
    keep: usize,
    now: SystemTime,
) -> Result<Backup, DbError> {
    if !valid_kind(kind) {
        return Err(DbError::Internal(format!(
            "soort {kind:?}: alleen kleine letters, cijfers en '-'"
        )));
    }
    std::fs::create_dir_all(dir).map_err(io)?;
    let name = file_name(kind, now);
    let path = dir.join(&name);
    let busy = dir.join(format!(".{name}.bezig"));
    let _ = std::fs::remove_file(&busy);

    let result = copy_and_check(db_url, &busy).await;
    if let Err(err) = result {
        let _ = std::fs::remove_file(&busy);
        return Err(err);
    }
    std::fs::rename(&busy, &path).map_err(io)?;
    let bytes = std::fs::metadata(&path).map_err(io)?.len();
    let removed = prune(dir, kind, keep.max(1)).map_err(io)?;
    Ok(Backup {
        path,
        bytes,
        removed,
    })
}

fn io(err: std::io::Error) -> DbError {
    DbError::Internal(err.to_string())
}

async fn copy_and_check(db_url: &str, target: &Path) -> Result<(), DbError> {
    let options = SqliteConnectOptions::from_str(db_url)?.create_if_missing(false);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    let target_str = target
        .to_str()
        .ok_or_else(|| DbError::Internal("pad van de back-up is geen tekst".into()))?;
    let copied = sqlx::query("VACUUM INTO ?")
        .bind(target_str)
        .execute(&pool)
        .await;
    pool.close().await;
    copied?;

    // Eén los bestand, zonder -wal en -shm ernaast: makkelijk te bewaren,
    // te kopiëren en terug te zetten.
    let pool = open_file(target).await?;
    let journal = sqlx::query("PRAGMA journal_mode = DELETE")
        .execute(&pool)
        .await;
    let checked = integrity(&pool).await;
    pool.close().await;
    journal?;
    checked
}

/// Controleert een kopie: is het een SQLite-database die heel is, en staan
/// de tabellen van Pixelplein erin? Verandert niets aan de kopie.
pub async fn check(path: &Path) -> Result<Checked, DbError> {
    if !path.is_file() {
        return Err(DbError::Internal(format!(
            "{} is geen bestand",
            path.display()
        )));
    }
    let pool = open_file(path).await?;
    let result = async {
        integrity(&pool).await?;
        let users: i64 = sqlx::query("SELECT COUNT(*) FROM users")
            .fetch_one(&pool)
            .await?
            .get(0);
        let rooms: i64 = sqlx::query("SELECT COUNT(*) FROM rooms")
            .fetch_one(&pool)
            .await?
            .get(0);
        Ok(Checked { users, rooms })
    }
    .await;
    pool.close().await;
    result
}

async fn open_file(path: &Path) -> Result<sqlx::SqlitePool, DbError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false);
    Ok(SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?)
}

async fn integrity(pool: &sqlx::SqlitePool) -> Result<(), DbError> {
    let rows = sqlx::query("PRAGMA integrity_check")
        .fetch_all(pool)
        .await?;
    let lines: Vec<String> = rows.iter().map(|r| r.get::<String, _>(0)).collect();
    if lines.len() == 1 && lines[0] == "ok" {
        Ok(())
    } else {
        Err(DbError::Internal(format!(
            "database is beschadigd: {}",
            lines.join("; ")
        )))
    }
}

/// Gooit van de soort `kind` alle kopieën weg behalve de nieuwste `keep`.
/// Andere bestanden in `dir` blijven staan.
pub fn prune(dir: &Path, kind: &str, keep: usize) -> std::io::Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| is_backup_of(n, kind))
        })
        .collect();
    // De tijd staat zo in de naam dat de volgorde van de namen die van de
    // tijd is.
    found.sort();
    let old = found.len().saturating_sub(keep);
    let removed: Vec<PathBuf> = found.into_iter().take(old).collect();
    for path in &removed {
        std::fs::remove_file(path)?;
    }
    Ok(removed)
}

/// `nacht-2026-12-09T030000Z.db` voor de soort `nacht`.
pub fn file_name(kind: &str, now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, m, d) = civil_from_days(secs / 86_400);
    let rest = secs % 86_400;
    format!(
        "{kind}-{y:04}-{m:02}-{d:02}T{:02}{:02}{:02}Z.db",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn is_backup_of(name: &str, kind: &str) -> bool {
    let Some(rest) = name.strip_prefix(kind).and_then(|r| r.strip_prefix('-')) else {
        return false;
    };
    let Some(stamp) = rest.strip_suffix(".db") else {
        return false;
    };
    // JJJJ-MM-DDTUUMMSSZ, zodat `nacht` niet ook `nacht-extra-…` opruimt.
    stamp.len() == 18
        && stamp.chars().enumerate().all(|(i, c)| match i {
            4 | 7 => c == '-',
            10 => c == 'T',
            17 => c == 'Z',
            _ => c.is_ascii_digit(),
        })
}

fn valid_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= 32
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Dag `days` na 1 januari 1970 als (jaar, maand, dag), volgens de
/// gregoriaanse kalender (het algoritme van Howard Hinnant).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn naam_bevat_de_tijd_in_utc() {
        assert_eq!(file_name("nacht", at(0)), "nacht-1970-01-01T000000Z.db");
        // 9 december 2026, 03:04:05 UTC.
        assert_eq!(
            file_name("nacht", at(1_796_785_445)),
            "nacht-2026-12-09T030405Z.db"
        );
        // Schrikkeldag.
        assert_eq!(
            file_name("voor-uitrol", at(1_709_164_800)),
            "voor-uitrol-2024-02-29T000000Z.db"
        );
    }

    #[test]
    fn herkent_alleen_de_eigen_soort() {
        assert!(is_backup_of("nacht-2026-12-09T030405Z.db", "nacht"));
        assert!(!is_backup_of("nacht-2026-12-09T030405Z.db", "voor-uitrol"));
        assert!(!is_backup_of("nacht-extra-2026-12-09T030405Z.db", "nacht"));
        assert!(!is_backup_of(".nacht-2026-12-09T030405Z.db.bezig", "nacht"));
        assert!(!is_backup_of("nacht-2026-12-09T030405Z.db-wal", "nacht"));
        assert!(!is_backup_of("nacht-mijn-eigen.db", "nacht"));
    }

    #[test]
    fn soort_is_een_veilige_naam() {
        assert!(valid_kind("nacht"));
        assert!(valid_kind("voor-uitrol"));
        assert!(!valid_kind(""));
        assert!(!valid_kind("../weg"));
        assert!(!valid_kind("Nacht"));
    }
}
