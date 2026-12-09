//! Knopen, the Markt and the rugzak in the database (milestone M10).
//!
//! Every change of a balance happens in one SQL transaction together with
//! its line in `transactions`, the audit. A balance cannot go below zero:
//! the update only takes Knopen that are there, and the table refuses a
//! negative balance as well.

use pixelplein_protocol::markt::{
    DAY_BONUS, MAX_KNOPEN, MAX_RUGZAK, PAY, PAYS_PER_DAY, START_KNOPEN,
};
use pixelplein_protocol::{ItemId, RoomId, RugzakItem, TilePos, UserId};
use sqlx::{Sqlite, Transaction};

use crate::db::{Db, DbError, unix_now, user_db_id};

/// Seconds in a day.
const DAY: i64 = 24 * 60 * 60;

/// Today, in days since 1970-01-01 (UTC).
pub fn today() -> i64 {
    unix_now() / DAY
}

/// A purchase that went through, or had gone through already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purchase {
    pub item: RugzakItem,
    /// The other half of a set of two (a teleporter), already paired.
    pub pair: Option<RugzakItem>,
    /// The balance afterwards.
    pub knopen: u32,
}

/// Why a purchase did not go through.
#[derive(Debug)]
pub enum BuyError {
    NotEnoughKnopen,
    RugzakFull,
    Db(DbError),
}

impl From<sqlx::Error> for BuyError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err.into())
    }
}

fn knopen(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

pub(crate) fn item_db_id(id: u64) -> i64 {
    i64::try_from(id).unwrap_or(-1)
}

pub(crate) fn item_id(id: i64) -> ItemId {
    ItemId(u64::try_from(id).unwrap_or(0))
}

/// Writes one line of the audit.
pub(crate) async fn audit(
    tx: &mut Transaction<'static, Sqlite>,
    user: i64,
    delta: i64,
    reason: &str,
    key: Option<u32>,
    item: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO transactions (user_id, delta, reason, purchase_key, item_id, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(user)
    .bind(delta)
    .bind(reason)
    .bind(key.map(i64::from))
    .bind(item)
    .bind(unix_now())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Db {
    /// A write transaction that takes the lock at once, so two of them
    /// never both read a balance and then both change it.
    pub(crate) async fn write(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        self.pool.begin_with("BEGIN IMMEDIATE").await
    }

    /// Gives a new account its first Knopen.
    pub(crate) async fn give_start(&self, user: UserId) -> Result<(), DbError> {
        let mut tx = self.write().await?;
        let id = user_db_id(user);
        sqlx::query("UPDATE users SET knopen = knopen + ? WHERE id = ?")
            .bind(i64::from(START_KNOPEN))
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(&mut tx, id, i64::from(START_KNOPEN), "welkom", None, None).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Gives `amount` Knopen to the account called `name` (beheer, from
    /// the command line), with a line in the audit. Stays under
    /// [`MAX_KNOPEN`]. Returns the new balance, or `None` if there is no
    /// such account.
    pub async fn grant_knopen(&self, name: &str, amount: u32) -> Result<Option<u32>, DbError> {
        let mut tx = self.write().await?;
        let row: Option<(i64, i64)> = sqlx::query_as("SELECT id, knopen FROM users WHERE name = ?")
            .bind(name)
            .fetch_optional(&mut *tx)
            .await?;
        let Some((id, before)) = row else {
            return Ok(None);
        };
        let after = (before + i64::from(amount)).min(i64::from(MAX_KNOPEN));
        sqlx::query("UPDATE users SET knopen = ? WHERE id = ?")
            .bind(after)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(&mut tx, id, after - before, "beheer", None, None).await?;
        tx.commit().await?;
        Ok(Some(knopen(after)))
    }

    /// How many Knopen `user` has.
    pub async fn knopen(&self, user: UserId) -> Result<u32, DbError> {
        let row: Option<(i64,)> = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(user_db_id(user))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map_or(0, |(k,)| knopen(k)))
    }

    /// Gives today's bonus if `user` did not have it yet on `day`. Returns
    /// the balance and the bonus given (0 if it was given already).
    pub async fn day_bonus(&self, user: UserId, day: i64) -> Result<(u32, u32), DbError> {
        let mut tx = self.write().await?;
        let id = user_db_id(user);
        let given = sqlx::query(
            "UPDATE users SET knopen = MIN(knopen + ?, ?), bonus_day = ? \
             WHERE id = ? AND (bonus_day IS NULL OR bonus_day < ?)",
        )
        .bind(i64::from(DAY_BONUS))
        .bind(i64::from(MAX_KNOPEN))
        .bind(day)
        .bind(id)
        .bind(day)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if given {
            audit(&mut tx, id, i64::from(DAY_BONUS), "dagbonus", None, None).await?;
        }
        let (balance,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok((knopen(balance), if given { DAY_BONUS } else { 0 }))
    }

    /// Pays `user` [`PAY`] Knopen for time spent in a plek, unless they had
    /// [`PAYS_PER_DAY`] of those on `day` already. Returns the balance, or
    /// `None` when today's pay is used up.
    pub async fn pay(&self, user: UserId, day: i64) -> Result<Option<u32>, DbError> {
        self.reward(user, PAY, "aanwezig", day, PAYS_PER_DAY).await
    }

    /// Gives `user` `amount` Knopen for `reason`, up to the most one
    /// account can hold, unless they had `per_day` of those on `day`
    /// already. Returns the balance, or `None` when today's are used up.
    /// Without a cap a reward can be farmed: two accounts standing still
    /// in Kleurvlak draw every game and both win.
    pub async fn reward(
        &self,
        user: UserId,
        amount: u32,
        reason: &str,
        day: i64,
        per_day: u32,
    ) -> Result<Option<u32>, DbError> {
        let mut tx = self.write().await?;
        let id = user_db_id(user);
        let (given,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM transactions \
             WHERE user_id = ? AND reason = ? AND created_at >= ? AND created_at < ?",
        )
        .bind(id)
        .bind(reason)
        .bind(day * DAY)
        .bind((day + 1) * DAY)
        .fetch_one(&mut *tx)
        .await?;
        if given >= i64::from(per_day) {
            return Ok(None);
        }
        sqlx::query("UPDATE users SET knopen = MIN(knopen + ?, ?) WHERE id = ?")
            .bind(i64::from(amount))
            .bind(i64::from(MAX_KNOPEN))
            .bind(id)
            .execute(&mut *tx)
            .await?;
        audit(&mut tx, id, i64::from(amount), reason, None, None).await?;
        let (balance,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(knopen(balance)))
    }

    /// Buys one `def` for `price` Knopen into the rugzak of `user`, in one
    /// transaction. A purchase whose `key` went through before is not
    /// charged again: its item comes back as it was bought.
    pub async fn buy(
        &self,
        user: UserId,
        def: &str,
        price: u32,
        key: u32,
    ) -> Result<Purchase, BuyError> {
        // A teleporter comes as a set of two, paired from the start.
        let pair = crate::room::catalogue().get(def).is_some_and(|d| d.pair);
        let mut tx = self.write().await?;
        let id = user_db_id(user);
        let before: Option<(Option<i64>,)> = sqlx::query_as(
            "SELECT item_id FROM transactions WHERE user_id = ? AND purchase_key = ?",
        )
        .bind(id)
        .bind(i64::from(key))
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((item,)) = before {
            let item = item.unwrap_or(-1);
            let def: Option<(String,)> = sqlx::query_as("SELECT def_key FROM items WHERE id = ?")
                .bind(item)
                .fetch_optional(&mut *tx)
                .await?;
            let (balance,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(Purchase {
                item: RugzakItem {
                    id: item_id(item),
                    def: def.map_or_else(String::new, |(d,)| d),
                },
                pair: None,
                knopen: knopen(balance),
            });
        }
        let (count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM items WHERE owner_id = ? AND room_id IS NULL")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        let room = usize::try_from(count)
            .unwrap_or(usize::MAX)
            .saturating_add(usize::from(pair));
        if room >= MAX_RUGZAK {
            return Err(BuyError::RugzakFull);
        }
        let paid = sqlx::query("UPDATE users SET knopen = knopen - ? WHERE id = ? AND knopen >= ?")
            .bind(i64::from(price))
            .bind(id)
            .bind(i64::from(price))
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
        if !paid {
            return Err(BuyError::NotEnoughKnopen);
        }
        let (item,): (i64,) = sqlx::query_as(
            "INSERT INTO items (def_key, owner_id, room_id) VALUES (?, ?, NULL) RETURNING id",
        )
        .bind(def)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let mut other = None;
        if pair {
            let (second,): (i64,) = sqlx::query_as(
                "INSERT INTO items (def_key, owner_id, room_id, link_id) VALUES (?, ?, NULL, ?) \
                 RETURNING id",
            )
            .bind(def)
            .bind(id)
            .bind(item)
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query("UPDATE items SET link_id = ? WHERE id = ?")
                .bind(second)
                .bind(item)
                .execute(&mut *tx)
                .await?;
            other = Some(RugzakItem {
                id: item_id(second),
                def: def.to_owned(),
            });
        }
        audit(
            &mut tx,
            id,
            -i64::from(price),
            &format!("markt:{def}"),
            Some(key),
            Some(item),
        )
        .await?;
        let (balance,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Purchase {
            item: RugzakItem {
                id: item_id(item),
                def: def.to_owned(),
            },
            pair: other,
            knopen: knopen(balance),
        })
    }

    /// Everything in the rugzak of `user`, oldest first.
    pub async fn rugzak(&self, user: UserId) -> Result<Vec<RugzakItem>, DbError> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, def_key FROM items WHERE owner_id = ? AND room_id IS NULL ORDER BY id",
        )
        .bind(user_db_id(user))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, def)| RugzakItem {
                id: item_id(id),
                def,
            })
            .collect())
    }

    /// The kind of item `id`, if it is in the rugzak of `user`.
    pub async fn rugzak_item(&self, id: u64, user: UserId) -> Result<Option<String>, DbError> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT def_key FROM items WHERE id = ? AND owner_id = ? AND room_id IS NULL",
        )
        .bind(item_db_id(id))
        .bind(user_db_id(user))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(def,)| def))
    }

    /// Takes item `id` out of the rugzak of `user` and puts it in `room`.
    /// False if it was not (or no longer) in that rugzak.
    pub async fn place_owned(
        &self,
        id: u64,
        user: UserId,
        room: RoomId,
        pos: TilePos,
        z: i16,
        rot: u8,
    ) -> Result<bool, DbError> {
        let moved = sqlx::query(
            "UPDATE items SET room_id = ?, x = ?, y = ?, z = ?, rot = ? \
             WHERE id = ? AND owner_id = ? AND room_id IS NULL",
        )
        .bind(i64::try_from(room.0).unwrap_or(-1))
        .bind(i64::from(pos.x))
        .bind(i64::from(pos.y))
        .bind(i64::from(z))
        .bind(i64::from(rot))
        .bind(item_db_id(id))
        .bind(user_db_id(user))
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(moved == 1)
    }

    /// Picks item `id` up: back into its owner's rugzak, or gone if it has
    /// no owner. Returns the owner and the kind of item.
    pub async fn pick_up(&self, id: u64) -> Result<Option<(UserId, String)>, DbError> {
        let row: Option<(Option<i64>, String)> = sqlx::query_as(
            "UPDATE items SET room_id = NULL, state = NULL, target_room = NULL \
             WHERE id = ? AND owner_id IS NOT NULL RETURNING owner_id, def_key",
        )
        .bind(item_db_id(id))
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some((Some(owner), def)) => Ok(Some((crate::db::user_id(owner), def))),
            _ => {
                self.delete_item(id).await?;
                Ok(None)
            }
        }
    }

    /// The audit of `user`: change and reason, oldest first. For tests.
    pub async fn transactions(&self, user: UserId) -> Result<Vec<(i64, String)>, DbError> {
        let rows: Vec<(i64, String)> =
            sqlx::query_as("SELECT delta, reason FROM transactions WHERE user_id = ? ORDER BY id")
                .bind(user_db_id(user))
                .fetch_all(&self.pool)
                .await?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{}@example.nl", name), "geheimpje")
            .await
            .expect("account")
            .account
            .id
    }

    #[tokio::test]
    async fn beheer_grants_knopen_with_an_audit_line() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Rijkaard").await;
        assert_eq!(
            db.grant_knopen("rijkaard", 10_000).await.expect("grant"),
            Some(START_KNOPEN + 10_000),
            "names without regard to case"
        );
        assert_eq!(
            db.knopen(user).await.expect("knopen"),
            START_KNOPEN + 10_000
        );
        let (delta, reason): (i64, String) = sqlx::query_as(
            "SELECT delta, reason FROM transactions WHERE user_id = ? ORDER BY id DESC LIMIT 1",
        )
        .bind(user_db_id(user))
        .fetch_one(&db.pool)
        .await
        .expect("audit");
        assert_eq!((delta, reason.as_str()), (10_000, "beheer"));
        assert_eq!(
            db.grant_knopen("Rijkaard", MAX_KNOPEN)
                .await
                .expect("grant"),
            Some(MAX_KNOPEN),
            "never above the maximum"
        );
        assert_eq!(db.grant_knopen("Niemand", 5).await.expect("grant"), None);
    }

    #[tokio::test]
    async fn time_in_a_plek_pays_a_few_times_a_day() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Blijver").await;
        let day = today();
        for n in 1..=PAYS_PER_DAY {
            assert_eq!(
                db.pay(user, day).await.expect("pay"),
                Some(START_KNOPEN + PAY * n)
            );
        }
        assert_eq!(
            db.pay(user, day).await.expect("pay"),
            None,
            "enough for today"
        );
        assert_eq!(
            db.knopen(user).await.expect("knopen"),
            START_KNOPEN + PAY * PAYS_PER_DAY
        );
        assert!(
            db.pay(user, day + 1).await.expect("pay").is_some(),
            "tomorrow again"
        );
    }

    #[tokio::test]
    async fn kleurvlak_wins_pay_a_few_times_a_day() {
        use pixelplein_protocol::kleurvlak::{REWARD, REWARDS_PER_DAY};
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Winnaar").await;
        let day = today();
        let mut paid = 0;
        for _ in 0..REWARDS_PER_DAY + 5 {
            let reward = db.reward(user, REWARD, "kleurvlak", day, REWARDS_PER_DAY);
            if reward.await.expect("reward").is_some() {
                paid += 1;
            }
        }
        assert_eq!(paid, REWARDS_PER_DAY, "endless wins were endless Knopen");
        assert_eq!(
            db.knopen(user).await.expect("knopen"),
            START_KNOPEN + REWARD * REWARDS_PER_DAY
        );
        // Pay for being there is counted apart.
        assert!(db.pay(user, day).await.expect("pay").is_some());
        let tomorrow = db.reward(user, REWARD, "kleurvlak", day + 1, REWARDS_PER_DAY);
        assert!(tomorrow.await.expect("reward").is_some(), "tomorrow again");
    }

    #[tokio::test]
    async fn a_new_account_starts_with_knopen_and_gets_a_bonus_once_a_day() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Spaarder").await;
        assert_eq!(db.knopen(user).await.expect("knopen"), START_KNOPEN);
        let day = today();
        assert_eq!(
            db.day_bonus(user, day).await.expect("bonus"),
            (START_KNOPEN + DAY_BONUS, DAY_BONUS)
        );
        assert_eq!(
            db.day_bonus(user, day).await.expect("bonus"),
            (START_KNOPEN + DAY_BONUS, 0),
            "once a day"
        );
        assert_eq!(
            db.day_bonus(user, day + 1).await.expect("bonus").1,
            DAY_BONUS,
            "and again tomorrow"
        );
        let audit = db.transactions(user).await.expect("audit");
        assert_eq!(
            audit,
            vec![
                (200, "welkom".to_owned()),
                (25, "dagbonus".to_owned()),
                (25, "dagbonus".to_owned())
            ]
        );
    }

    #[tokio::test]
    async fn a_purchase_with_the_same_key_is_charged_once() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Koper").await;
        let first = db.buy(user, "stoel", 10, 1).await.expect("bought");
        let again = db.buy(user, "stoel", 10, 1).await.expect("same purchase");
        assert_eq!(first, again);
        assert_eq!(first.knopen, START_KNOPEN - 10);
        assert_eq!(
            db.rugzak(user).await.expect("rugzak"),
            vec![first.item.clone()]
        );
        let other = db.buy(user, "stoel", 10, 2).await.expect("a second chair");
        assert_eq!(other.knopen, START_KNOPEN - 20);
        assert_eq!(db.rugzak(user).await.expect("rugzak").len(), 2);
    }

    #[tokio::test]
    async fn a_teleporter_comes_as_a_pair() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Reiziger").await;
        let bought = db.buy(user, "teleportcabine", 60, 1).await.expect("bought");
        let pair = bought.pair.clone().expect("a second one");
        assert_ne!(pair.id, bought.item.id);
        assert_eq!(pair.def, "teleportcabine");
        assert_eq!(bought.knopen, START_KNOPEN - 60, "one price for both");
        assert_eq!(db.rugzak(user).await.expect("rugzak").len(), 2);
        // They are paired already: putting one down pairs it with nothing
        // else.
        assert_eq!(
            db.pair_teleport(bought.item.id.0, user, "teleportcabine")
                .await
                .expect("pair"),
            None
        );
        let links: Vec<(i64, Option<i64>)> = sqlx::query_as(
            "SELECT id, link_id FROM items WHERE def_key = 'teleportcabine' ORDER BY id",
        )
        .fetch_all(&db.pool)
        .await
        .expect("links");
        assert_eq!(links[0].1, Some(links[1].0));
        assert_eq!(links[1].1, Some(links[0].0));
    }

    #[tokio::test]
    async fn the_balance_never_goes_below_zero() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Krap").await;
        let mut bought = 0;
        for key in 0..30 {
            match db.buy(user, "teleportplaat", 30, key).await {
                Ok(p) => {
                    bought += 1;
                    assert_eq!(p.knopen, START_KNOPEN - 30 * bought);
                }
                Err(BuyError::NotEnoughKnopen) => {}
                Err(err) => panic!("{err:?}"),
            }
        }
        assert_eq!(bought, START_KNOPEN / 30);
        assert_eq!(db.knopen(user).await.expect("knopen"), START_KNOPEN % 30);
        assert_eq!(
            db.rugzak(user).await.expect("rugzak").len(),
            usize::try_from(bought).expect("small")
        );
        // The table itself refuses a negative balance too.
        let forced = sqlx::query("UPDATE users SET knopen = -1 WHERE id = ?")
            .bind(user_db_id(user))
            .execute(&db.pool)
            .await;
        assert!(forced.is_err());
    }

    #[tokio::test]
    async fn concurrent_purchases_stay_consistent() {
        let path =
            std::env::temp_dir().join(format!("pixelplein-knopen-{}.db", std::process::id()));
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let db = Db::open(&format!("sqlite://{}", path.display()))
            .await
            .expect("db");
        let user = account(&db, "Haastig").await;
        // 40 purchases of 7 Knopen at once: 28 fit in 200.
        let tasks: Vec<_> = (0..40)
            .map(|key| {
                let db = db.clone();
                tokio::spawn(async move { db.buy(user, "dobbelsteen", 7, key).await })
            })
            .collect();
        let mut ok = 0u32;
        for task in tasks {
            match task.await.expect("task") {
                Ok(_) => ok += 1,
                Err(BuyError::NotEnoughKnopen) => {}
                Err(err) => panic!("{err:?}"),
            }
        }
        assert_eq!(ok, START_KNOPEN / 7);
        let left = db.knopen(user).await.expect("knopen");
        assert_eq!(left, START_KNOPEN - 7 * ok);
        let rugzak = db.rugzak(user).await.expect("rugzak");
        assert_eq!(rugzak.len(), usize::try_from(ok).expect("small"));
        let audit = db.transactions(user).await.expect("audit");
        let sum: i64 = audit.iter().map(|(d, _)| d).sum();
        assert_eq!(sum, i64::from(left), "the audit adds up to the balance");
        db.close().await;
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[tokio::test]
    async fn placed_spul_leaves_the_rugzak_and_comes_back_when_picked_up() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Inrichter").await;
        let other = account(&db, "Ander").await;
        let room = db
            .create_room(user, "Kamer", "kamertje", 25)
            .await
            .expect("room");
        let lamp = db.buy(user, "lamp", 12, 1).await.expect("bought").item;
        assert_eq!(
            db.rugzak_item(lamp.id.0, other).await.expect("item"),
            None,
            "not someone else's"
        );
        assert!(
            !db.place_owned(lamp.id.0, other, room.id, TilePos::new(2, 2), 0, 0)
                .await
                .expect("place")
        );
        assert_eq!(
            db.rugzak_item(lamp.id.0, user)
                .await
                .expect("item")
                .as_deref(),
            Some("lamp")
        );
        assert!(
            db.place_owned(lamp.id.0, user, room.id, TilePos::new(2, 2), 0, 0)
                .await
                .expect("place")
        );
        assert!(db.rugzak(user).await.expect("rugzak").is_empty());
        assert!(
            !db.place_owned(lamp.id.0, user, room.id, TilePos::new(3, 3), 0, 0)
                .await
                .expect("place"),
            "it is placed already"
        );
        assert_eq!(
            db.pick_up(lamp.id.0).await.expect("pick up"),
            Some((user, "lamp".to_owned()))
        );
        assert_eq!(db.rugzak(user).await.expect("rugzak"), vec![lamp]);
        // Spul without an owner just goes.
        let loose = db
            .insert_item(room.id, None, "plant", TilePos::new(4, 4), 0, 0)
            .await
            .expect("item");
        assert_eq!(db.pick_up(loose).await.expect("pick up"), None);
    }
}
