//! Blokkeren in de database: wie wie heeft geblokkeerd. Blokkeren maakt
//! ook een eind aan Buren zijn en aan open vriendverzoeken tussen de twee.

use pixelplein_protocol::blokkeren::MAX_BLOCKED;
use pixelplein_protocol::{BlockedPlayer, UserId};

use crate::db::{Db, DbError, unix_now, user_db_id, user_id};

/// Wat er van een blokkade werd.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocking {
    /// Geblokkeerd; `were_buren` zegt of ze Buren waren (nu niet meer).
    Done { were_buren: bool },
    /// Er zijn al [`MAX_BLOCKED`] spelers geblokkeerd.
    TooMany,
}

impl Db {
    /// Wie `user` heeft geblokkeerd, op naam.
    pub async fn blocked(&self, user: UserId) -> Result<Vec<BlockedPlayer>, DbError> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT users.id, users.name FROM blocks JOIN users ON users.id = blocks.blocked_id \
             WHERE blocks.user_id = ? ORDER BY users.name COLLATE NOCASE",
        )
        .bind(user_db_id(user))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| BlockedPlayer {
                user: user_id(id),
                name,
            })
            .collect())
    }

    /// Of `user` speler `other` heeft geblokkeerd.
    pub async fn has_blocked(&self, user: UserId, other: UserId) -> Result<bool, DbError> {
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM blocks WHERE user_id = ? AND blocked_id = ?")
                .bind(user_db_id(user))
                .bind(user_db_id(other))
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.is_some())
    }

    /// `user` blokkeert `other`: Buren zijn ze niet meer, en open
    /// vriendverzoeken tussen hen vervallen. Twee keer blokkeren is één keer.
    pub async fn block(&self, user: UserId, other: UserId) -> Result<Blocking, DbError> {
        let mut tx = self.write().await?;
        let (me, them) = (user_db_id(user), user_db_id(other));
        let known: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM blocks WHERE user_id = ? AND blocked_id = ?")
                .bind(me)
                .bind(them)
                .fetch_optional(&mut *tx)
                .await?;
        if known.is_none() {
            let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM blocks WHERE user_id = ?")
                .bind(me)
                .fetch_one(&mut *tx)
                .await?;
            if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_BLOCKED {
                return Ok(Blocking::TooMany);
            }
            sqlx::query("INSERT INTO blocks (user_id, blocked_id, since) VALUES (?, ?, ?)")
                .bind(me)
                .bind(them)
                .bind(unix_now())
                .execute(&mut *tx)
                .await?;
        }
        let were_buren = sqlx::query(
            "DELETE FROM buren WHERE (user_id = ? AND buur_id = ?) OR (user_id = ? AND buur_id = ?)",
        )
        .bind(me)
        .bind(them)
        .bind(them)
        .bind(me)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        sqlx::query(
            "DELETE FROM buur_requests \
             WHERE (from_id = ? AND to_id = ?) OR (from_id = ? AND to_id = ?)",
        )
        .bind(me)
        .bind(them)
        .bind(them)
        .bind(me)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Blocking::Done { were_buren })
    }

    /// `user` deblokkeert `other`; `false` als die niet geblokkeerd was.
    pub async fn unblock(&self, user: UserId, other: UserId) -> Result<bool, DbError> {
        let removed = sqlx::query("DELETE FROM blocks WHERE user_id = ? AND blocked_id = ?")
            .bind(user_db_id(user))
            .bind(user_db_id(other))
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(removed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buren::Asked;

    async fn two() -> (Db, UserId, UserId) {
        let db = Db::memory().await.expect("database");
        let mira = db
            .register("Mira", "mira@example.nl", "geheim-wachtwoord")
            .await
            .expect("account")
            .account
            .id;
        let noor = db
            .register("Noor", "noor@example.nl", "geheim-wachtwoord")
            .await
            .expect("account")
            .account
            .id;
        (db, mira, noor)
    }

    #[tokio::test]
    async fn blokkeren_maakt_een_eind_aan_buren_en_verzoeken() {
        let (db, mira, noor) = two().await;
        assert_eq!(db.ask_buur(mira, noor).await.expect("ask"), Asked::Waiting);
        assert_eq!(db.ask_buur(noor, mira).await.expect("ask"), Asked::Buren);
        assert!(db.are_buren(mira, noor).await.expect("query"));

        assert_eq!(
            db.block(mira, noor).await.expect("block"),
            Blocking::Done { were_buren: true }
        );
        assert!(!db.are_buren(mira, noor).await.expect("query"));
        assert!(!db.are_buren(noor, mira).await.expect("query"));
        assert!(db.has_blocked(mira, noor).await.expect("query"));
        assert!(!db.has_blocked(noor, mira).await.expect("query"));
        let list = db.blocked(mira).await.expect("list");
        assert_eq!(
            list,
            vec![BlockedPlayer {
                user: noor,
                name: "Noor".to_owned()
            }]
        );

        // Nog een keer blokkeren verandert niets.
        assert_eq!(
            db.block(mira, noor).await.expect("block"),
            Blocking::Done { were_buren: false }
        );
        assert_eq!(db.blocked(mira).await.expect("list").len(), 1);

        // Een open verzoek vervalt ook.
        assert!(db.unblock(mira, noor).await.expect("unblock"));
        assert!(!db.unblock(mira, noor).await.expect("unblock"));
        assert_eq!(db.ask_buur(noor, mira).await.expect("ask"), Asked::Waiting);
        db.block(mira, noor).await.expect("block");
        assert!(db.buur_requests(mira).await.expect("requests").is_empty());
    }
}
