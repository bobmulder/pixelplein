//! The visitekaartje: what the server tells about a player with an
//! account when someone clicks their avatar, and the short line (zin)
//! players write on their own.

use pixelplein_protocol::{Kaartje, UserId};

use crate::db::{Db, DbError, user_db_id};

impl Db {
    /// The visitekaartje of `user`, or `None` when there is no such
    /// account.
    pub async fn kaartje(&self, user: UserId) -> Result<Option<Kaartje>, DbError> {
        let row: Option<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT name, zin, created_at, \
                    (SELECT COUNT(*) FROM rooms WHERE owner_id = users.id) \
             FROM users WHERE id = ?",
        )
        .bind(user_db_id(user))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(name, zin, since, plekken)| Kaartje {
            user,
            name,
            zin,
            since,
            plekken: u32::try_from(plekken).unwrap_or(0),
            ..Kaartje::default()
        }))
    }

    /// Writes the zin of `user`; it should be cleaned and filtered first.
    pub async fn set_zin(&self, user: UserId, zin: &str) -> Result<(), DbError> {
        sqlx::query("UPDATE users SET zin = ? WHERE id = ?")
            .bind(zin)
            .bind(user_db_id(user))
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_new_account_has_an_empty_kaartje_until_it_writes_a_zin() {
        let db = Db::memory().await.expect("database");
        let session = db
            .register("Mira", "mira@example.nl", "geheim-wachtwoord")
            .await
            .expect("account");
        let mira = session.account.id;
        let kaartje = db.kaartje(mira).await.expect("query").expect("found");
        assert_eq!(kaartje.name, "Mira");
        assert_eq!(kaartje.zin, "");
        // De ingerichte eerste plek telt mee.
        assert_eq!(kaartje.plekken, 1);
        assert!(kaartje.since > 0);

        db.set_zin(mira, "Altijd in voor Kleurvlak")
            .await
            .expect("saved");
        let kaartje = db.kaartje(mira).await.expect("query").expect("found");
        assert_eq!(kaartje.zin, "Altijd in voor Kleurvlak");

        assert_eq!(db.kaartje(UserId(999)).await.expect("query"), None);
    }
}
