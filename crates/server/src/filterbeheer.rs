//! Het woordfilter aanpassen vanuit het beheerpaneel: woorden erbij, regels
//! van de vaste lijst uit en voorstellen (van de AI-moderator). De
//! aanpassingen staan in de tabel `filterwoorden`; [`herlaad`] zet ze in
//! het [`WordFilter`] dat de server gebruikt.

use serde::Serialize;

use crate::db::{Db, DbError, unix_now};
use crate::filter::WordFilter;

/// Een aangepaste regel uit de tabel.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Filterwoord {
    pub regel: String,
    /// `erbij`, `uit` of `voorstel`.
    pub soort: String,
    pub reden: String,
    pub door: String,
    pub op: i64,
}

impl Db {
    /// Alle aangepaste regels, nieuwste eerst.
    pub async fn filterwoorden(&self) -> Result<Vec<Filterwoord>, DbError> {
        let rijen: Vec<(String, String, String, String, i64)> = sqlx::query_as(
            "SELECT regel, soort, reden, door, at FROM filterwoorden ORDER BY at DESC, regel",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rijen
            .into_iter()
            .map(|(regel, soort, reden, door, op)| Filterwoord {
                regel,
                soort,
                reden,
                door,
                op,
            })
            .collect())
    }

    /// Zet een regel op `erbij`, `uit` of `voorstel`; een bestaande regel
    /// krijgt de nieuwe soort.
    pub async fn zet_filterwoord(
        &self,
        regel: &str,
        soort: &str,
        reden: &str,
        door: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO filterwoorden (regel, soort, reden, door, at) VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (regel) DO UPDATE SET soort = excluded.soort, reden = excluded.reden, \
             door = excluded.door, at = excluded.at",
        )
        .bind(regel)
        .bind(soort)
        .bind(reden)
        .bind(door)
        .bind(unix_now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Haalt een regel van deze soort weg; `false` als die er niet was.
    pub async fn wis_filterwoord(&self, regel: &str, soort: &str) -> Result<bool, DbError> {
        let gedaan = sqlx::query("DELETE FROM filterwoorden WHERE regel = ? AND soort = ?")
            .bind(regel)
            .bind(soort)
            .execute(&self.pool)
            .await?;
        Ok(gedaan.rows_affected() > 0)
    }
}

/// Zet de aanpassingen uit de database in het filter.
pub async fn herlaad(db: &Db, filter: &WordFilter) -> Result<(), DbError> {
    let woorden = db.filterwoorden().await?;
    let van = |soort: &str| -> Vec<String> {
        woorden
            .iter()
            .filter(|w| w.soort == soort)
            .map(|w| w.regel.clone())
            .collect()
    };
    filter.pas_aan(&van("erbij"), &van("uit"));
    Ok(())
}
