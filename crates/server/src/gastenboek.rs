//! Het gastenboek in de database: per plek de boodschappen van bezoekers,
//! hoogstens [`MAX_GASTENBOEK_ENTRIES`], en per schrijver hoogstens
//! [`MAX_PER_DAY`] per dag in hetzelfde gastenboek.

use pixelplein_protocol::gastenboek::{MAX_GASTENBOEK_ENTRIES, MAX_PER_DAY};
use pixelplein_protocol::{GastenboekEntry, RoomId, UserId};

use crate::db::{Db, DbError, user_db_id, user_id};
use crate::store::room_db_id;

const DAY: i64 = 24 * 60 * 60;

/// Wat er van een nieuwe boodschap werd.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// Bewaard, met dit nummer.
    Done(u64),
    /// Deze speler schreef het afgelopen etmaal al [`MAX_PER_DAY`] keer in
    /// dit gastenboek.
    TooMany,
}

fn entry((id, user, name, text, at): (i64, i64, String, String, i64)) -> GastenboekEntry {
    GastenboekEntry {
        id: u64::try_from(id).unwrap_or(0),
        user: user_id(user),
        name,
        text,
        at,
    }
}

impl Db {
    /// Het gastenboek van `room`, nieuwste eerst, zoals `viewer` het ziet:
    /// zonder boodschappen van wie `viewer` of de eigenaar heeft
    /// geblokkeerd.
    pub async fn gastenboek(
        &self,
        room: RoomId,
        viewer: Option<UserId>,
    ) -> Result<Vec<GastenboekEntry>, DbError> {
        let rows: Vec<(i64, i64, String, String, i64)> = sqlx::query_as(
            "SELECT g.id, g.user_id, users.name, g.text, g.at \
             FROM gastenboek g JOIN users ON users.id = g.user_id \
             WHERE g.room_id = ?1 AND g.user_id NOT IN \
                 (SELECT blocked_id FROM blocks WHERE user_id = ?2 \
                     OR user_id = (SELECT owner_id FROM rooms WHERE id = ?1)) \
             ORDER BY g.id DESC LIMIT ?3",
        )
        .bind(room_db_id(room))
        .bind(viewer.map_or(-1, user_db_id))
        .bind(i64::try_from(MAX_GASTENBOEK_ENTRIES).unwrap_or(50))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(entry).collect())
    }

    /// Eén boodschap uit het gastenboek van `room`.
    pub async fn gastenboek_entry(
        &self,
        room: RoomId,
        id: u64,
    ) -> Result<Option<GastenboekEntry>, DbError> {
        let row: Option<(i64, i64, String, String, i64)> = sqlx::query_as(
            "SELECT g.id, g.user_id, users.name, g.text, g.at \
             FROM gastenboek g JOIN users ON users.id = g.user_id \
             WHERE g.room_id = ? AND g.id = ?",
        )
        .bind(room_db_id(room))
        .bind(i64::try_from(id).unwrap_or(-1))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(entry))
    }

    /// Schrijft `text` (al schoon en gefilterd) van `user` in het
    /// gastenboek van `room` op tijdstip `now`. De oudste boodschappen
    /// boven [`MAX_GASTENBOEK_ENTRIES`] gaan eruit.
    pub async fn write_gastenboek(
        &self,
        room: RoomId,
        user: UserId,
        text: &str,
        now: i64,
    ) -> Result<Written, DbError> {
        let mut tx = self.write().await?;
        let (room, user) = (room_db_id(room), user_db_id(user));
        let (today,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM gastenboek WHERE user_id = ? AND room_id = ? AND at > ?",
        )
        .bind(user)
        .bind(room)
        .bind(now - DAY)
        .fetch_one(&mut *tx)
        .await?;
        if usize::try_from(today).unwrap_or(usize::MAX) >= MAX_PER_DAY {
            return Ok(Written::TooMany);
        }
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO gastenboek (room_id, user_id, text, at) VALUES (?, ?, ?, ?) RETURNING id",
        )
        .bind(room)
        .bind(user)
        .bind(text)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM gastenboek WHERE room_id = ?1 AND id NOT IN \
                 (SELECT id FROM gastenboek WHERE room_id = ?1 ORDER BY id DESC LIMIT ?2)",
        )
        .bind(room)
        .bind(i64::try_from(MAX_GASTENBOEK_ENTRIES).unwrap_or(50))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Written::Done(u64::try_from(id).unwrap_or(0)))
    }

    /// Wist boodschap `id` uit het gastenboek van `room`; `false` als die
    /// er niet (meer) in stond.
    pub async fn wipe_gastenboek(&self, room: RoomId, id: u64) -> Result<bool, DbError> {
        let removed = sqlx::query("DELETE FROM gastenboek WHERE room_id = ? AND id = ?")
            .bind(room_db_id(room))
            .bind(i64::try_from(id).unwrap_or(-1))
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::gastenboek::MAX_GASTENBOEK_ENTRIES;

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{name}@example.nl"), "geheim-wachtwoord")
            .await
            .expect("account")
            .account
            .id
    }

    #[tokio::test]
    async fn schrijven_lezen_en_wissen() {
        let db = Db::memory().await.expect("database");
        let noor = account(&db, "Noor").await;
        let mira = account(&db, "Mira").await;
        let plek = db
            .create_room(noor, "Zolder", "kamertje", 10)
            .await
            .expect("plek")
            .id;

        let Written::Done(id) = db
            .write_gastenboek(plek, mira, "Leuke zolder!", 1_000)
            .await
            .expect("write")
        else {
            panic!("niet bewaard");
        };
        let boek = db.gastenboek(plek, Some(noor)).await.expect("read");
        assert_eq!(boek.len(), 1);
        assert_eq!(boek[0].name, "Mira");
        assert_eq!(boek[0].text, "Leuke zolder!");
        assert_eq!(
            db.gastenboek_entry(plek, id).await.expect("entry"),
            Some(boek[0].clone())
        );

        // Wie Mira blokkeert, ziet haar boodschap niet meer; blokkeert de
        // eigenaar haar, dan ziet niemand hem.
        let sem = account(&db, "Sem").await;
        db.block(sem, mira).await.expect("block");
        assert!(
            db.gastenboek(plek, Some(sem))
                .await
                .expect("read")
                .is_empty()
        );
        assert_eq!(db.gastenboek(plek, None).await.expect("read").len(), 1);
        db.block(noor, mira).await.expect("block");
        assert!(db.gastenboek(plek, None).await.expect("read").is_empty());
        db.unblock(noor, mira).await.expect("unblock");

        assert!(db.wipe_gastenboek(plek, id).await.expect("wipe"));
        assert!(!db.wipe_gastenboek(plek, id).await.expect("wipe"));
        assert!(db.gastenboek(plek, None).await.expect("read").is_empty());
    }

    #[tokio::test]
    async fn hoogstens_drie_per_dag_en_vijftig_per_plek() {
        let db = Db::memory().await.expect("database");
        let noor = account(&db, "Noor").await;
        let mira = account(&db, "Mira").await;
        let plek = db
            .create_room(noor, "Zolder", "kamertje", 10)
            .await
            .expect("plek")
            .id;

        for i in 0..MAX_PER_DAY {
            let at = 10_000 + i64::try_from(i).expect("klein");
            assert!(matches!(
                db.write_gastenboek(plek, mira, "hoi", at)
                    .await
                    .expect("write"),
                Written::Done(_)
            ));
        }
        assert_eq!(
            db.write_gastenboek(plek, mira, "hoi", 10_100)
                .await
                .expect("write"),
            Written::TooMany
        );
        // Een dag later mag het weer.
        assert!(matches!(
            db.write_gastenboek(plek, mira, "hoi", 10_000 + DAY + 1)
                .await
                .expect("write"),
            Written::Done(_)
        ));

        // Elke dag drie: na een tijd blijven de nieuwste vijftig over.
        for day in 2..30 {
            for i in 0..MAX_PER_DAY {
                let at = 10_000 + day * DAY + i64::try_from(i).expect("klein");
                db.write_gastenboek(plek, mira, &format!("dag {day}"), at)
                    .await
                    .expect("write");
            }
        }
        let boek = db.gastenboek(plek, None).await.expect("read");
        assert_eq!(boek.len(), MAX_GASTENBOEK_ENTRIES);
        assert_eq!(boek[0].text, "dag 29");
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM gastenboek")
            .fetch_one(&db.pool)
            .await
            .expect("count");
        assert_eq!(count, 50);
    }
}
