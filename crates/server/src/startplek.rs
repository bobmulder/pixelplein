//! De ingerichte eerste plek (FEATURES 3.8): een nieuw account krijgt meteen
//! een kleine eigen plek met wat basisspul erin, zodat een nieuwe speler
//! direct iets heeft om te laten zien en mee te schuiven. Het spul is van de
//! speler zelf: oppakken zet het in de rugzak, net als gekocht spul.

use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{TilePos, UserId};
use pixelplein_tekst::tekst;

use crate::db::{Db, DbError, unix_now, user_db_id};

/// De plattegrond van de eerste plek: het kamertje van zes bij zes.
pub const STARTPLEK_LAYOUT: &str = "kamertje";

/// Het spul in de eerste plek: sleutel uit de catalogus, tegel en draaiing.
/// Een bank tegen de achtermuur met een salontafel op het kleed ervoor, een
/// fauteuil ernaast, en een plant en een lamp in de hoeken. De deur (links,
/// op rij 3) en de weg erheen blijven vrij.
pub const STARTPLEK_SPUL: &[(&str, TilePos, u8)] = &[
    ("kleed", TilePos::new(3, 3), 0),
    ("bank", TilePos::new(3, 1), 4),
    ("salontafel", TilePos::new(3, 4), 0),
    ("fauteuil", TilePos::new(6, 4), 6),
    ("plant", TilePos::new(1, 1), 0),
    ("lamp", TilePos::new(6, 1), 0),
];

/// De naam van de eerste plek van `name`.
pub fn startplek_naam(name: &str) -> String {
    tekst!(PlekVanNaam, name)
}

impl Db {
    /// Geeft een nieuw account `user` (dat `name` heet) zijn eerste plek met
    /// [`STARTPLEK_SPUL`] erin, in één keer.
    pub(crate) async fn give_start_room(&self, user: UserId, name: &str) -> Result<(), DbError> {
        let owner = user_db_id(user);
        let mut tx = self.write().await?;
        let (room,): (i64,) = sqlx::query_as(
            "INSERT INTO rooms (owner_id, name, layout_key, max_users, created_at) \
             VALUES (?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(owner)
        .bind(startplek_naam(name))
        .bind(STARTPLEK_LAYOUT)
        .bind(i64::from(DEFAULT_ROOM_USERS))
        .bind(unix_now())
        .fetch_one(&mut *tx)
        .await?;
        for (def, pos, rot) in STARTPLEK_SPUL {
            sqlx::query(
                "INSERT INTO items (def_key, owner_id, room_id, x, y, z, rot) \
                 VALUES (?, ?, ?, ?, ?, 0, ?)",
            )
            .bind(def)
            .bind(owner)
            .bind(room)
            .bind(pos.x)
            .bind(pos.y)
            .bind(rot)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use pixelplein_protocol::Catalogue;
    use pixelplein_protocol::rooms::layout;
    use pixelplein_world::{Room, RoomLayout};

    use super::*;

    #[test]
    fn het_spul_past_in_de_plattegrond() {
        let def = layout(STARTPLEK_LAYOUT).expect("bestaande plattegrond");
        let layout = RoomLayout::parse(def.text).expect("geldige plattegrond");
        let catalogue = Catalogue::builtin();
        let mut room = Room::<u32>::new(layout);
        for (i, (key, pos, rot)) in STARTPLEK_SPUL.iter().enumerate() {
            let def = catalogue.get(key).expect("bekend spul");
            room.place_item(i as u64 + 1, def.shape(), *pos, *rot)
                .unwrap_or_else(|e| panic!("{key} op {pos:?}: {e}"));
        }
        // Wie binnenkomt, kan naar elke hoek van de plek lopen.
        room.add_avatar(1).expect("bij de deur");
        for target in [TilePos::new(6, 6), TilePos::new(2, 2), TilePos::new(5, 1)] {
            room.walk_to(1, target)
                .unwrap_or_else(|e| panic!("geen weg naar {target:?}: {e}"));
        }
    }

    #[test]
    fn de_naam_past_ook_bij_de_langste_spelersnaam() {
        let name = "a".repeat(pixelplein_protocol::auth::MAX_NAME_CHARS);
        assert!(pixelplein_protocol::rooms::valid_room_name(
            &startplek_naam(&name)
        ));
    }

    #[tokio::test]
    async fn een_nieuw_account_heeft_meteen_een_ingerichte_plek() {
        let db = Db::memory().await.expect("db");
        let account = db
            .register("Noor", "noor@example.com", "geheim123")
            .await
            .expect("account")
            .account;
        let rooms = db.rooms_of(account.id, 10).await.expect("plekken");
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0].name, "Plek van Noor");
        assert_eq!(rooms[0].layout, STARTPLEK_LAYOUT);
        let loaded = db
            .load_room(rooms[0].id)
            .await
            .expect("laden")
            .expect("bestaat");
        let mut defs: Vec<&str> = loaded.items.iter().map(|i| i.def.as_str()).collect();
        defs.sort_unstable();
        let mut expected: Vec<&str> = STARTPLEK_SPUL.iter().map(|(d, _, _)| *d).collect();
        expected.sort_unstable();
        assert_eq!(defs, expected);
    }
}
