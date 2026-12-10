//! Opschriften op bekers in de database (tabel `bekers`, bij het item).
//! Wat er in een plek gebeurt, staat in `room/beker.rs`.

use pixelplein_protocol::{Opschrift, UserId};

use crate::db::{Db, DbError, unix_now, user_db_id};

impl Db {
    /// Wat er op beker `item` staat, als er iets op gegraveerd is.
    pub async fn opschrift(&self, item: u64) -> Result<Option<Opschrift>, DbError> {
        let rij: Option<(String, String, i64)> =
            sqlx::query_as("SELECT tekst, door, op FROM bekers WHERE item_id = ?")
                .bind(item as i64)
                .fetch_optional(&self.pool)
                .await?;
        Ok(rij.map(|(tekst, door, op)| Opschrift { tekst, door, op }))
    }

    /// Graveert `tekst` op beker `item`, door `door` met naam `naam`.
    /// Geeft het opschrift terug, of `None` als er al iets op stond: een
    /// opschrift verandert nooit meer.
    pub async fn graveer(
        &self,
        item: u64,
        tekst: &str,
        door: UserId,
        naam: &str,
    ) -> Result<Option<Opschrift>, DbError> {
        let op = unix_now();
        let gedaan = sqlx::query(
            "INSERT INTO bekers (item_id, tekst, door_id, door, op) VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT(item_id) DO NOTHING",
        )
        .bind(item as i64)
        .bind(tekst)
        .bind(user_db_id(door))
        .bind(naam)
        .bind(op)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok((gedaan == 1).then(|| Opschrift {
            tekst: tekst.to_owned(),
            door: naam.to_owned(),
            op,
        }))
    }
}
