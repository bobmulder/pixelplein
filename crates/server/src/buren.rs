//! Buren and private messages (milestone M11): who is Buren with whom and
//! the open requests and waiting messages in the database, and who is
//! online right now, and where, in [`Presence`].

use std::sync::Arc;

use dashmap::DashMap;
use pixelplein_protocol::buren::{MAX_BUREN, MAX_BUUR_REQUESTS, MAX_WAITING_PRIVATE};
use pixelplein_protocol::{Buur, BuurPlace, BuurRequest, PrivateMessage, ServerMsg, UserId};
use tokio::sync::mpsc;

use crate::db::{Db, DbError, unix_now, user_db_id, user_id};

/// Messages for one online player that come from other players' sessions:
/// their Buren coming and going, requests, private messages.
pub const DIRECT_CAPACITY: usize = 64;

/// What became of a request to be Buren.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// The request waits for an answer.
    Waiting,
    /// They had asked us already: we are Buren now.
    Buren,
    /// We were Buren already.
    AlreadyBuren,
    /// One of us has as many Buren, or they as many open requests, as
    /// allowed.
    TooMany,
}

impl Db {
    /// The Buren of `user`, by name, all offline; [`Presence::buur`] fills
    /// in who is online.
    pub async fn buren(&self, user: UserId) -> Result<Vec<(UserId, String)>, DbError> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT users.id, users.name FROM buren JOIN users ON users.id = buren.buur_id \
             WHERE buren.user_id = ? ORDER BY users.name COLLATE NOCASE",
        )
        .bind(user_db_id(user))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| (user_id(id), name))
            .collect())
    }

    /// The open requests to `user`, oldest first.
    pub async fn buur_requests(&self, user: UserId) -> Result<Vec<BuurRequest>, DbError> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT users.id, users.name FROM buur_requests \
             JOIN users ON users.id = buur_requests.from_id \
             WHERE buur_requests.to_id = ? ORDER BY buur_requests.created_at, users.id",
        )
        .bind(user_db_id(user))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| BuurRequest {
                user: user_id(id),
                name,
            })
            .collect())
    }

    /// The name of the account `user`.
    pub async fn name_of(&self, user: UserId) -> Result<Option<String>, DbError> {
        let row: Option<(String,)> = sqlx::query_as("SELECT name FROM users WHERE id = ?")
            .bind(user_db_id(user))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|(name,)| name))
    }

    /// Whether `a` and `b` are Buren.
    pub async fn are_buren(&self, a: UserId, b: UserId) -> Result<bool, DbError> {
        let row: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM buren WHERE user_id = ? AND buur_id = ?")
                .bind(user_db_id(a))
                .bind(user_db_id(b))
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.is_some())
    }

    /// `from` asks `to` to be Buren. Asking twice is the same as asking
    /// once; asking someone who asked you makes you Buren.
    pub async fn ask_buur(&self, from: UserId, to: UserId) -> Result<Asked, DbError> {
        let mut tx = self.write().await?;
        let (a, b) = (user_db_id(from), user_db_id(to));
        let buren: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM buren WHERE user_id = ? AND buur_id = ?")
                .bind(a)
                .bind(b)
                .fetch_optional(&mut *tx)
                .await?;
        if buren.is_some() {
            return Ok(Asked::AlreadyBuren);
        }
        let theirs = sqlx::query("DELETE FROM buur_requests WHERE from_id = ? AND to_id = ?")
            .bind(b)
            .bind(a)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
        if theirs {
            if count_buren(&mut tx, a).await? >= MAX_BUREN
                || count_buren(&mut tx, b).await? >= MAX_BUREN
            {
                return Ok(Asked::TooMany);
            }
            make_buren(&mut tx, a, b).await?;
            tx.commit().await?;
            return Ok(Asked::Buren);
        }
        let open: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM buur_requests WHERE from_id = ? AND to_id = ?")
                .bind(a)
                .bind(b)
                .fetch_optional(&mut *tx)
                .await?;
        if open.is_some() {
            return Ok(Asked::Waiting);
        }
        let (waiting,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM buur_requests WHERE to_id = ?")
                .bind(b)
                .fetch_one(&mut *tx)
                .await?;
        if usize::try_from(waiting).unwrap_or(usize::MAX) >= MAX_BUUR_REQUESTS
            || count_buren(&mut tx, a).await? >= MAX_BUREN
        {
            return Ok(Asked::TooMany);
        }
        sqlx::query("INSERT INTO buur_requests (from_id, to_id, created_at) VALUES (?, ?, ?)")
            .bind(a)
            .bind(b)
            .bind(unix_now())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Asked::Waiting)
    }

    /// `user` answers the request of `from`. `Ok(None)` when there was no
    /// such request; otherwise whether they are Buren now (`false` after
    /// saying no, or when one of them has too many Buren).
    pub async fn answer_buur(
        &self,
        user: UserId,
        from: UserId,
        accept: bool,
    ) -> Result<Option<bool>, DbError> {
        let mut tx = self.write().await?;
        let (me, them) = (user_db_id(user), user_db_id(from));
        let found = sqlx::query("DELETE FROM buur_requests WHERE from_id = ? AND to_id = ?")
            .bind(them)
            .bind(me)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
        if !found {
            return Ok(None);
        }
        let room = count_buren(&mut tx, me).await? < MAX_BUREN
            && count_buren(&mut tx, them).await? < MAX_BUREN;
        let buren = accept && room;
        if buren {
            make_buren(&mut tx, me, them).await?;
        }
        tx.commit().await?;
        Ok(Some(buren))
    }

    /// Ends being Buren; `false` if they were not.
    pub async fn remove_buur(&self, a: UserId, b: UserId) -> Result<bool, DbError> {
        let removed = sqlx::query(
            "DELETE FROM buren WHERE (user_id = ? AND buur_id = ?) OR (user_id = ? AND buur_id = ?)",
        )
        .bind(user_db_id(a))
        .bind(user_db_id(b))
        .bind(user_db_id(b))
        .bind(user_db_id(a))
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(removed > 0)
    }

    /// Keeps a private message. One that is not `delivered` waits for its
    /// receiver; `Ok(false)` when too many wait for them already.
    pub async fn store_private(
        &self,
        msg: &PrivateMessage,
        delivered: bool,
    ) -> Result<bool, DbError> {
        let mut tx = self.write().await?;
        if !delivered {
            let (waiting,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM private_messages WHERE to_id = ? AND delivered = 0",
            )
            .bind(user_db_id(msg.to))
            .fetch_one(&mut *tx)
            .await?;
            if usize::try_from(waiting).unwrap_or(usize::MAX) >= MAX_WAITING_PRIVATE {
                return Ok(false);
            }
        }
        sqlx::query(
            "INSERT INTO private_messages (from_id, to_id, text, sent_at, delivered) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(user_db_id(msg.from))
        .bind(user_db_id(msg.to))
        .bind(&msg.text)
        .bind(msg.sent_at)
        .bind(i64::from(delivered))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Takes the messages that waited for `user`, oldest first, and marks
    /// them delivered.
    pub async fn take_waiting(&self, user: UserId) -> Result<Vec<PrivateMessage>, DbError> {
        let mut tx = self.write().await?;
        let rows: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT from_id, text, sent_at FROM private_messages \
             WHERE to_id = ? AND delivered = 0 ORDER BY id",
        )
        .bind(user_db_id(user))
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("UPDATE private_messages SET delivered = 1 WHERE to_id = ? AND delivered = 0")
            .bind(user_db_id(user))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|(from, text, sent_at)| PrivateMessage {
                from: user_id(from),
                to: user,
                text,
                sent_at,
            })
            .collect())
    }
}

async fn count_buren(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    user: i64,
) -> Result<usize, sqlx::Error> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM buren WHERE user_id = ?")
        .bind(user)
        .fetch_one(&mut **tx)
        .await?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

async fn make_buren(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    a: i64,
    b: i64,
) -> Result<(), sqlx::Error> {
    let now = unix_now();
    sqlx::query(
        "INSERT OR IGNORE INTO buren (user_id, buur_id, since) VALUES (?, ?, ?), (?, ?, ?)",
    )
    .bind(a)
    .bind(b)
    .bind(now)
    .bind(b)
    .bind(a)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    // A request the other way is answered by this as well.
    sqlx::query(
        "DELETE FROM buur_requests WHERE (from_id = ? AND to_id = ?) OR (from_id = ? AND to_id = ?)",
    )
    .bind(a)
    .bind(b)
    .bind(b)
    .bind(a)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// One player with an account who is online.
#[derive(Debug)]
struct Online {
    name: String,
    tx: mpsc::Sender<ServerMsg>,
    place: Option<BuurPlace>,
}

/// Who of the players with an account is online, where they are, and how
/// to reach their session.
#[derive(Debug, Clone, Default)]
pub struct Presence {
    online: Arc<DashMap<UserId, Online>>,
}

impl Presence {
    /// `user` came online; messages for them go to `tx`.
    pub fn arrive(&self, user: UserId, name: &str, tx: mpsc::Sender<ServerMsg>) {
        self.online.insert(
            user,
            Online {
                name: name.to_owned(),
                tx,
                place: None,
            },
        );
    }

    /// `user` went offline.
    pub fn leave(&self, user: UserId) {
        self.online.remove(&user);
    }

    /// `user` is in another Plek now, or in none. `false` if nothing
    /// changed.
    pub fn set_place(&self, user: UserId, place: Option<BuurPlace>) -> bool {
        match self.online.get_mut(&user) {
            Some(mut online) if online.place != place => {
                online.place = place;
                true
            }
            _ => false,
        }
    }

    /// The Plek `user` is in, if they are online and in one.
    pub fn place(&self, user: UserId) -> Option<BuurPlace> {
        self.online.get(&user).and_then(|o| o.place.clone())
    }

    pub fn is_online(&self, user: UserId) -> bool {
        self.online.contains_key(&user)
    }

    /// `user` named `name` as a Buur: online or not, and where.
    pub fn buur(&self, user: UserId, name: String) -> Buur {
        match self.online.get(&user) {
            Some(online) => Buur {
                user,
                name: online.name.clone(),
                online: true,
                place: online.place.clone(),
            },
            None => Buur {
                user,
                name,
                online: false,
                place: None,
            },
        }
    }

    /// Passes `msg` to the session of `user`. `false` if they are offline
    /// or their session cannot keep up.
    pub fn send(&self, user: UserId, msg: ServerMsg) -> bool {
        let Some(tx) = self.online.get(&user).map(|o| o.tx.clone()) else {
            return false;
        };
        tx.try_send(msg).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn two() -> (Db, UserId, UserId, UserId) {
        let db = Db::memory().await.expect("database");
        let mut ids = Vec::new();
        for name in ["Mira", "Noor", "Sem"] {
            db.register(name, &format!("{}@example.nl", name), "geheimpje")
                .await
                .expect("register");
            let (id, _) = db.user_by_name(name).await.expect("db").expect("user");
            ids.push(id);
        }
        (db, ids[0], ids[1], ids[2])
    }

    #[tokio::test]
    async fn asking_answering_and_removing() {
        let (db, mira, noor, sem) = two().await;
        assert_eq!(db.ask_buur(mira, noor).await.expect("db"), Asked::Waiting);
        assert_eq!(db.ask_buur(mira, noor).await.expect("db"), Asked::Waiting);
        let requests = db.buur_requests(noor).await.expect("db");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].name, "Mira");
        assert_eq!(
            db.answer_buur(noor, mira, true).await.expect("db"),
            Some(true)
        );
        assert!(db.buur_requests(noor).await.expect("db").is_empty());
        assert!(db.are_buren(mira, noor).await.expect("db"));
        assert!(db.are_buren(noor, mira).await.expect("db"));
        assert_eq!(
            db.ask_buur(noor, mira).await.expect("db"),
            Asked::AlreadyBuren
        );
        assert_eq!(db.answer_buur(noor, mira, true).await.expect("db"), None);

        // Asking someone who asked you makes you Buren.
        assert_eq!(db.ask_buur(sem, mira).await.expect("db"), Asked::Waiting);
        assert_eq!(db.ask_buur(mira, sem).await.expect("db"), Asked::Buren);
        let names: Vec<String> = db
            .buren(mira)
            .await
            .expect("db")
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        assert_eq!(names, ["Noor", "Sem"]);

        // Saying no leaves no trace; removing works from either side.
        assert_eq!(db.ask_buur(sem, noor).await.expect("db"), Asked::Waiting);
        assert_eq!(
            db.answer_buur(noor, sem, false).await.expect("db"),
            Some(false)
        );
        assert!(!db.are_buren(sem, noor).await.expect("db"));
        assert!(db.remove_buur(noor, mira).await.expect("db"));
        assert!(!db.are_buren(mira, noor).await.expect("db"));
        assert!(!db.remove_buur(noor, mira).await.expect("db"));
    }

    #[tokio::test]
    async fn messages_wait_until_taken() {
        let (db, mira, noor, _) = two().await;
        for (i, delivered) in [(1, true), (2, false), (3, false)] {
            let msg = PrivateMessage {
                from: mira,
                to: noor,
                text: format!("bericht {i}"),
                sent_at: i,
            };
            assert!(db.store_private(&msg, delivered).await.expect("db"));
        }
        let waiting = db.take_waiting(noor).await.expect("db");
        let texts: Vec<&str> = waiting.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["bericht 2", "bericht 3"]);
        assert!(db.take_waiting(noor).await.expect("db").is_empty());

        // Not more than MAX_WAITING_PRIVATE wait for one player.
        let msg = PrivateMessage {
            from: mira,
            to: noor,
            text: "hoi".into(),
            sent_at: 9,
        };
        for _ in 0..MAX_WAITING_PRIVATE {
            assert!(db.store_private(&msg, false).await.expect("db"));
        }
        assert!(!db.store_private(&msg, false).await.expect("db"));
        assert!(db.store_private(&msg, true).await.expect("db"));
    }

    #[test]
    fn presence_knows_who_is_where() {
        let presence = Presence::default();
        let (tx, mut rx) = mpsc::channel(4);
        let mira = UserId(1);
        assert!(!presence.buur(mira, "Mira".into()).online);
        presence.arrive(mira, "Mira", tx);
        let plein = BuurPlace {
            id: pixelplein_protocol::PLEIN_ID,
            name: "Het Plein".into(),
        };
        assert!(presence.set_place(mira, Some(plein.clone())));
        assert!(!presence.set_place(mira, Some(plein.clone())));
        assert_eq!(presence.buur(mira, "x".into()).place, Some(plein));
        assert!(presence.send(mira, ServerMsg::Pong { nonce: 1 }));
        assert_eq!(rx.try_recv().ok(), Some(ServerMsg::Pong { nonce: 1 }));
        presence.leave(mira);
        assert!(!presence.is_online(mira));
        assert!(!presence.send(mira, ServerMsg::Pong { nonce: 2 }));
    }
}
