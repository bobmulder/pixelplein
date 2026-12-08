//! Ruilen (milestone M12): the ruilen underway and the requests to ruil,
//! in [`Ruilen`], and the swap itself in the database, which moves every
//! item or none.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pixelplein_protocol::markt::MAX_RUGZAK;
use pixelplein_protocol::{ItemId, RugzakItem, RuilView, UserId};
use tokio::sync::{Mutex, MutexGuard};

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::knopen::{item_db_id, item_id};

/// One ruil between two players.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ruil {
    pub users: [UserId; 2],
    pub names: [String; 2],
    pub offers: [Vec<RugzakItem>; 2],
    pub agree: [bool; 2],
    pub confirm: [bool; 2],
}

impl Ruil {
    pub fn new(a: (UserId, String), b: (UserId, String)) -> Self {
        Self {
            users: [a.0, b.0],
            names: [a.1, b.1],
            offers: [Vec::new(), Vec::new()],
            agree: [false; 2],
            confirm: [false; 2],
        }
    }

    /// Which side `user` is on: 0 or 1.
    pub fn side(&self, user: UserId) -> usize {
        usize::from(self.users[1] == user)
    }

    /// The ruil as side `side` sees it.
    pub fn view(&self, side: usize) -> RuilView {
        let other = 1 - side;
        RuilView {
            with: self.users[other],
            name: self.names[other].clone(),
            mine: self.offers[side].clone(),
            theirs: self.offers[other].clone(),
            i_agree: self.agree[side],
            they_agree: self.agree[other],
            i_confirm: self.confirm[side],
            they_confirm: self.confirm[other],
        }
    }

    /// Side `side` puts `items` on the table: both agreements go.
    pub fn offer(&mut self, side: usize, items: Vec<RugzakItem>) {
        self.offers[side] = items;
        self.agree = [false; 2];
        self.confirm = [false; 2];
    }

    /// Side `side` agrees, or confirms when both agreed already. `true`
    /// when both confirmed: time to swap.
    pub fn agree(&mut self, side: usize) -> bool {
        if self.agree == [true; 2] {
            self.confirm[side] = true;
        } else {
            self.agree[side] = true;
        }
        self.confirm == [true; 2]
    }
}

/// The ruilen underway and the open requests.
#[derive(Debug, Default)]
pub struct Book {
    /// (who asked, who was asked).
    asks: HashSet<(UserId, UserId)>,
    ruilen: HashMap<u64, Ruil>,
    of: HashMap<UserId, u64>,
    next: u64,
}

impl Book {
    pub fn ask(&mut self, from: UserId, to: UserId) {
        self.asks.insert((from, to));
    }

    /// Takes the request of `from` to `to`; `false` if there was none.
    pub fn take_ask(&mut self, from: UserId, to: UserId) -> bool {
        self.asks.remove(&(from, to))
    }

    pub fn busy(&self, user: UserId) -> bool {
        self.of.contains_key(&user)
    }

    pub fn open(&mut self, ruil: Ruil) {
        self.next += 1;
        let id = self.next;
        for user in ruil.users {
            self.of.insert(user, id);
        }
        self.ruilen.insert(id, ruil);
    }

    /// The ruil `user` is in.
    pub fn of(&mut self, user: UserId) -> Option<&mut Ruil> {
        let id = self.of.get(&user)?;
        self.ruilen.get_mut(id)
    }

    /// Ends the ruil `user` is in, and returns it.
    pub fn close(&mut self, user: UserId) -> Option<Ruil> {
        let id = self.of.remove(&user)?;
        let ruil = self.ruilen.remove(&id)?;
        for other in ruil.users {
            self.of.remove(&other);
        }
        Some(ruil)
    }

    /// `user` went away: their requests go, and their ruil if any.
    pub fn forget(&mut self, user: UserId) -> Option<Ruil> {
        self.asks.retain(|(a, b)| *a != user && *b != user);
        self.close(user)
    }
}

/// Shared by all sessions.
#[derive(Debug, Clone, Default)]
pub struct Ruilen {
    book: Arc<Mutex<Book>>,
}

impl Ruilen {
    pub async fn lock(&self) -> MutexGuard<'_, Book> {
        self.book.lock().await
    }
}

/// How a swap went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Swap {
    /// Everything moved: what each side got.
    Done {
        a_got: Vec<RugzakItem>,
        b_got: Vec<RugzakItem>,
    },
    /// An item was no longer in its rugzak; nothing moved.
    Vanished,
    /// A rugzak would get too full; nothing moved.
    Full,
}

impl Db {
    /// Moves `a_items` from the rugzak of `a` to that of `b` and `b_items`
    /// the other way, all in one transaction: every item or none.
    pub async fn ruil_swap(
        &self,
        a: UserId,
        a_items: &[ItemId],
        b: UserId,
        b_items: &[ItemId],
    ) -> Result<Swap, DbError> {
        let mut tx = self.write().await?;
        let (a_id, b_id) = (user_db_id(a), user_db_id(b));
        for (user, gets, gives) in [
            (a_id, b_items.len(), a_items.len()),
            (b_id, a_items.len(), b_items.len()),
        ] {
            let (count,): (i64,) =
                sqlx::query_as("SELECT COUNT(*) FROM items WHERE owner_id = ? AND room_id IS NULL")
                    .bind(user)
                    .fetch_one(&mut *tx)
                    .await?;
            let after = usize::try_from(count).unwrap_or(usize::MAX) + gets;
            if after.saturating_sub(gives) > MAX_RUGZAK {
                return Ok(Swap::Full);
            }
        }
        let mut got: [Vec<RugzakItem>; 2] = [Vec::new(), Vec::new()];
        for (from, to, items, side) in [(a_id, b_id, a_items, 1), (b_id, a_id, b_items, 0)] {
            for item in items {
                let moved: Option<(String,)> = sqlx::query_as(
                    "UPDATE items SET owner_id = ? \
                     WHERE id = ? AND owner_id = ? AND room_id IS NULL RETURNING def_key",
                )
                .bind(to)
                .bind(item_db_id(item.0))
                .bind(from)
                .fetch_optional(&mut *tx)
                .await?;
                let Some((def,)) = moved else {
                    return Ok(Swap::Vanished);
                };
                // A teleport plate's pair stays with its old owner: in the
                // new rugzak it waits for a plate of its own.
                sqlx::query("UPDATE items SET link_id = NULL WHERE id = ?1 OR link_id = ?1")
                    .bind(item_db_id(item.0))
                    .execute(&mut *tx)
                    .await?;
                got[side].push(RugzakItem {
                    id: item_id(item_db_id(item.0)),
                    def,
                });
            }
        }
        let (ruil,): (i64,) = sqlx::query_as(
            "INSERT INTO ruilen (a_id, b_id, created_at) VALUES (?, ?, ?) RETURNING id",
        )
        .bind(a_id)
        .bind(b_id)
        .bind(unix_now())
        .fetch_one(&mut *tx)
        .await?;
        for (from, to, items) in [(a_id, b_id, a_items), (b_id, a_id, b_items)] {
            for item in items {
                sqlx::query(
                    "INSERT INTO ruil_items (ruil_id, item_id, from_id, to_id) VALUES (?, ?, ?, ?)",
                )
                .bind(ruil)
                .bind(item_db_id(item.0))
                .bind(from)
                .bind(to)
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        let [a_got, b_got] = got;
        Ok(Swap::Done { a_got, b_got })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, def: &str) -> RugzakItem {
        RugzakItem {
            id: ItemId(id),
            def: def.to_owned(),
        }
    }

    #[test]
    fn every_change_takes_back_both_agreements() {
        let mut ruil = Ruil::new((UserId(1), "Mira".into()), (UserId(2), "Noor".into()));
        assert_eq!(ruil.side(UserId(2)), 1);
        ruil.offer(0, vec![item(10, "stoel")]);
        assert!(!ruil.agree(0));
        assert!(!ruil.agree(1));
        assert!(ruil.view(0).both_agree());
        // A change after agreeing, or even after confirming, starts over.
        assert!(!ruil.agree(0));
        assert!(ruil.view(1).they_confirm);
        ruil.offer(1, vec![item(20, "lamp")]);
        let view = ruil.view(0);
        assert!(!view.i_agree && !view.they_agree && !view.they_confirm);
        assert_eq!(view.theirs, vec![item(20, "lamp")]);
        for side in [0, 1, 0] {
            assert!(!ruil.agree(side));
        }
        assert!(ruil.agree(1), "both confirmed");
    }

    #[test]
    fn the_book_keeps_one_ruil_per_player() {
        let mut book = Book::default();
        let (a, b, c) = (UserId(1), UserId(2), UserId(3));
        book.ask(a, b);
        assert!(!book.take_ask(b, a));
        assert!(book.take_ask(a, b));
        assert!(!book.take_ask(a, b), "taken once");
        book.open(Ruil::new((a, "a".into()), (b, "b".into())));
        assert!(book.busy(a) && book.busy(b) && !book.busy(c));
        assert!(book.of(b).is_some());
        book.ask(c, a);
        assert!(book.forget(a).is_some());
        assert!(!book.busy(b));
        assert!(!book.take_ask(c, a), "requests to someone gone go too");
    }

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{}@example.nl", name), "geheimpje")
            .await
            .expect("register");
        db.user_by_name(name).await.expect("db").expect("user").0
    }

    #[tokio::test]
    async fn a_swap_moves_everything_or_nothing() {
        let db = Db::memory().await.expect("database");
        let mira = account(&db, "Mira").await;
        let noor = account(&db, "Noor").await;
        let stoel = db.buy(mira, "stoel", 10, 1).await.expect("buy").item;
        let lamp = db.buy(noor, "lamp", 12, 1).await.expect("buy").item;
        let plant = db.buy(noor, "plant", 8, 2).await.expect("buy").item;

        // An item that is not where it should be stops the whole swap.
        let swap = db
            .ruil_swap(mira, &[stoel.id], noor, &[lamp.id, ItemId(999)])
            .await
            .expect("db");
        assert_eq!(swap, Swap::Vanished);
        assert_eq!(db.rugzak(mira).await.expect("db"), vec![stoel.clone()]);

        let swap = db
            .ruil_swap(mira, &[stoel.id], noor, &[lamp.id, plant.id])
            .await
            .expect("db");
        assert_eq!(
            swap,
            Swap::Done {
                a_got: vec![lamp.clone(), plant.clone()],
                b_got: vec![stoel.clone()],
            }
        );
        assert_eq!(db.rugzak(mira).await.expect("db"), vec![lamp, plant]);
        assert_eq!(db.rugzak(noor).await.expect("db"), vec![stoel.clone()]);
        // The stoel is Noor's now: Mira cannot give it again.
        let swap = db
            .ruil_swap(mira, &[stoel.id], noor, &[])
            .await
            .expect("db");
        assert_eq!(swap, Swap::Vanished);
    }

    #[tokio::test]
    async fn a_ruiled_teleport_plate_loses_its_old_pair() {
        use pixelplein_protocol::TilePos;

        let db = Db::memory().await.expect("database");
        let mira = account(&db, "Mira").await;
        let noor = account(&db, "Noor").await;
        let kamer = db
            .create_room(mira, "Kamer", "kamertje", 25)
            .await
            .expect("room");
        let gang = db
            .create_room(noor, "Gang", "gang", 25)
            .await
            .expect("room");
        let plaat = |key| db.buy(mira, "teleportplaat", 30, key);
        let (blijft, weg) = (
            plaat(1).await.expect("buy").item,
            plaat(2).await.expect("buy").item,
        );
        for (item, x) in [(&blijft, 2), (&weg, 4)] {
            assert!(
                db.place_owned(item.id.0, mira, kamer.id, TilePos::new(x, 2), 0, 0)
                    .await
                    .expect("place")
            );
            db.pair_teleport(item.id.0, mira, "teleportplaat")
                .await
                .expect("pair");
        }
        assert_eq!(
            db.teleport_target(blijft.id.0).await.expect("target"),
            Some((kamer.id, weg.id.0))
        );
        // Mira picks one plate up and gives it to Noor.
        db.pick_up(weg.id.0).await.expect("pick up");
        let swap = db.ruil_swap(mira, &[weg.id], noor, &[]).await.expect("db");
        assert!(matches!(swap, Swap::Done { .. }));
        // In Noor's Plek it waits for a plate of Noor's, and Mira's plate
        // no longer leads to Noor.
        assert!(
            db.place_owned(weg.id.0, noor, gang.id, TilePos::new(2, 2), 0, 0)
                .await
                .expect("place")
        );
        db.pair_teleport(weg.id.0, noor, "teleportplaat")
            .await
            .expect("pair");
        assert_eq!(db.teleport_target(weg.id.0).await.expect("target"), None);
        assert_eq!(db.teleport_target(blijft.id.0).await.expect("target"), None);
    }
}
