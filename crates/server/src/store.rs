//! Players' own Plekken in the database (milestone M9): the Plekken
//! themselves, who may build in them, and the spul standing in them.

use std::collections::BTreeMap;

use pixelplein_protocol::{
    DoorMode, ItemId, RoomId, RoomOptions, RoomSettings, RoomSummary, RugzakItem, TilePos, UserId,
};
use sqlx::Row;

use crate::db::{Db, DbError, unix_now, user_db_id, user_id};

/// A Plek as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRoom {
    pub id: RoomId,
    pub owner: UserId,
    pub owner_name: String,
    pub name: String,
    pub description: String,
    /// The key of the floor plan it was made from.
    pub layout: String,
    /// The floor plan the owner drew, if they did.
    pub layout_text: Option<String>,
    pub door: DoorMode,
    pub password_hash: Option<String>,
    pub max_users: u16,
    pub wall: u8,
    pub floor: u8,
    /// Behang, vloerpatroon en uitzicht (zie `pixelplein_protocol::patroon`).
    pub wall_pattern: u8,
    pub floor_pattern: u8,
    pub view: u8,
    /// Sfeer en regels.
    pub options: RoomOptions,
}

impl StoredRoom {
    /// The line for the Plattegrond, with `users` visitors.
    pub fn summary(&self, users: u16) -> RoomSummary {
        RoomSummary {
            id: self.id,
            name: self.name.clone(),
            owner: Some(self.owner_name.clone()),
            users,
            max_users: self.max_users,
            door: self.door,
            favorite: false,
            buren: Vec::new(),
        }
    }
}

/// What came of putting a star on a Plek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddFavorite {
    /// The star is there.
    Added,
    /// No such Plek.
    NoRoom,
    /// The player has as many stars as allowed.
    Full,
}

/// Spul standing in a Plek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredItem {
    pub id: u64,
    pub def: String,
    pub pos: TilePos,
    pub z: i16,
    pub rot: u8,
    /// What it shows (design M13).
    pub state: u8,
    /// Where a deurmat sends you.
    pub target: Option<RoomId>,
}

/// Everything needed to start a stored Plek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedRoom {
    pub room: StoredRoom,
    /// Who may build, with their names.
    pub rights: BTreeMap<UserId, String>,
    /// Who may always come in, with their names.
    pub guests: BTreeMap<UserId, String>,
    /// Who the owner keeps out, with their names.
    pub bans: BTreeMap<UserId, String>,
    /// Lowest first, so stacked spul goes back on top of what it stood on.
    pub items: Vec<StoredItem>,
}

/// A query for whole Plekken, with `$rest` after the join.
macro_rules! select_rooms {
    ($rest:literal) => {
        concat!(
            "SELECT rooms.id, rooms.owner_id, users.name, rooms.name, rooms.description, \
             rooms.layout_key, rooms.door_mode, rooms.password_hash, rooms.max_users, \
             rooms.wall_color, rooms.floor_color, rooms.layout_text, rooms.options, \
             rooms.wall_pattern, rooms.floor_pattern, rooms.view \
             FROM rooms JOIN users ON users.id = rooms.owner_id ",
            $rest
        )
    };
}

fn room_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<StoredRoom, DbError> {
    let door: String = row.try_get(6)?;
    let max_users: i64 = row.try_get(8)?;
    let wall: i64 = row.try_get(9)?;
    let floor: i64 = row.try_get(10)?;
    Ok(StoredRoom {
        id: room_id(row.try_get(0)?),
        owner: user_id(row.try_get(1)?),
        owner_name: row.try_get(2)?,
        name: row.try_get(3)?,
        description: row.try_get(4)?,
        layout: row.try_get(5)?,
        door: DoorMode::from_key(&door).unwrap_or(DoorMode::Locked),
        password_hash: row.try_get(7)?,
        max_users: u16::try_from(max_users).unwrap_or(1),
        wall: u8::try_from(wall).unwrap_or(0),
        floor: u8::try_from(floor).unwrap_or(0),
        layout_text: row.try_get(11)?,
        options: options_from_json(&row.try_get::<String, _>(12)?),
        wall_pattern: small(row.try_get(13)?),
        floor_pattern: small(row.try_get(14)?),
        view: small(row.try_get(15)?),
    })
}

/// Een nummer uit de database dat in een `u8` hoort; vreemd wordt 0.
fn small(value: i64) -> u8 {
    u8::try_from(value).unwrap_or(0)
}

/// The options as stored; what cannot be read counts as the default.
fn options_from_json(json: &str) -> RoomOptions {
    serde_json::from_str(json).unwrap_or_default()
}

pub(crate) fn room_id(id: i64) -> RoomId {
    RoomId(u64::try_from(id).unwrap_or(0))
}

pub(crate) fn room_db_id(id: RoomId) -> i64 {
    i64::try_from(id.0).unwrap_or(-1)
}

impl Db {
    /// Makes a new Plek for `owner`.
    pub async fn create_room(
        &self,
        owner: UserId,
        name: &str,
        layout: &str,
        max_users: u16,
    ) -> Result<StoredRoom, DbError> {
        let row = sqlx::query(
            "INSERT INTO rooms (owner_id, name, layout_key, max_users, created_at) \
             VALUES (?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(user_db_id(owner))
        .bind(name)
        .bind(layout)
        .bind(i64::from(max_users))
        .bind(unix_now())
        .fetch_one(&self.pool)
        .await?;
        let id = room_id(row.try_get(0)?);
        self.room(id)
            .await?
            .ok_or_else(|| DbError::Internal("nieuwe plek niet gevonden".to_owned()))
    }

    /// One stored Plek.
    pub async fn room(&self, id: RoomId) -> Result<Option<StoredRoom>, DbError> {
        let row = sqlx::query(select_rooms!("WHERE rooms.id = ?"))
            .bind(room_db_id(id))
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(room_from_row).transpose()
    }

    /// A stored Plek with its rights and spul, ready to start.
    pub async fn load_room(&self, id: RoomId) -> Result<Option<LoadedRoom>, DbError> {
        let Some(room) = self.room(id).await? else {
            return Ok(None);
        };
        let rights = sqlx::query(
            "SELECT users.id, users.name FROM room_rights \
             JOIN users ON users.id = room_rights.user_id WHERE room_rights.room_id = ?",
        )
        .bind(room_db_id(id))
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(|row| Ok((user_id(row.try_get(0)?), row.try_get(1)?)))
        .collect::<Result<_, DbError>>()?;
        let guests = self.room_guests(id).await?;
        let items = sqlx::query(
            "SELECT id, def_key, x, y, z, rot, state, target_room FROM items \
             WHERE room_id = ? ORDER BY z, id",
        )
        .bind(room_db_id(id))
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(|row| {
            let id: i64 = row.try_get(0)?;
            let x: i64 = row.try_get(2)?;
            let y: i64 = row.try_get(3)?;
            let z: i64 = row.try_get(4)?;
            let rot: i64 = row.try_get(5)?;
            let state: Option<String> = row.try_get(6)?;
            let target: Option<i64> = row.try_get(7)?;
            Ok(StoredItem {
                id: u64::try_from(id).unwrap_or(0),
                def: row.try_get(1)?,
                pos: TilePos::new(i16::try_from(x).unwrap_or(0), i16::try_from(y).unwrap_or(0)),
                z: i16::try_from(z).unwrap_or(0),
                rot: u8::try_from(rot).unwrap_or(0),
                state: state.and_then(|s| s.parse().ok()).unwrap_or(0),
                target: target.map(room_id),
            })
        })
        .collect::<Result<_, DbError>>()?;
        let bans = self.room_bans(id).await?;
        Ok(Some(LoadedRoom {
            room,
            rights,
            guests,
            bans,
            items,
        }))
    }

    /// How many Plekken `owner` has.
    pub async fn count_rooms(&self, owner: UserId) -> Result<usize, DbError> {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM rooms WHERE owner_id = ?")
            .bind(user_db_id(owner))
            .fetch_one(&self.pool)
            .await?;
        Ok(usize::try_from(count).unwrap_or(usize::MAX))
    }

    /// The Plekken of `owner`, newest first.
    pub async fn rooms_of(&self, owner: UserId, limit: usize) -> Result<Vec<StoredRoom>, DbError> {
        let rows = sqlx::query(select_rooms!(
            "WHERE rooms.owner_id = ? ORDER BY rooms.id DESC LIMIT ?"
        ))
        .bind(user_db_id(owner))
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(room_from_row).collect()
    }

    /// Plekken of others where `user` is a guest or may build, newest
    /// first.
    pub async fn rooms_welcome(
        &self,
        user: UserId,
        limit: usize,
    ) -> Result<Vec<StoredRoom>, DbError> {
        let rows = sqlx::query(select_rooms!(
            "WHERE rooms.owner_id != ?1 AND rooms.id IN ( \
             SELECT room_id FROM room_guests WHERE user_id = ?1 \
             UNION SELECT room_id FROM room_rights WHERE user_id = ?1) \
             ORDER BY rooms.id DESC LIMIT ?2"
        ))
        .bind(user_db_id(user))
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(room_from_row).collect()
    }

    /// Plekken whose name contains `query`, ignoring case.
    pub async fn search_rooms(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<StoredRoom>, DbError> {
        let escaped: String = query
            .chars()
            .flat_map(|c| match c {
                '%' | '_' | '\\' => vec!['\\', c],
                c => vec![c],
            })
            .collect();
        let rows = sqlx::query(select_rooms!(
            "WHERE rooms.name LIKE ? ESCAPE '\\' ORDER BY rooms.id DESC LIMIT ?"
        ))
        .bind(format!("%{escaped}%"))
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(room_from_row).collect()
    }

    /// The stored Plekken among `ids`, in any order.
    pub async fn rooms_by_ids(&self, ids: &[RoomId]) -> Result<Vec<StoredRoom>, DbError> {
        let mut rooms = Vec::with_capacity(ids.len());
        for &id in ids {
            if let Some(room) = self.room(id).await? {
                rooms.push(room);
            }
        }
        Ok(rooms)
    }

    /// Saves new settings. `password_hash` replaces the stored hash when
    /// given; the password in `settings` itself is ignored.
    pub async fn save_room_settings(
        &self,
        id: RoomId,
        settings: &RoomSettings,
        password_hash: Option<&str>,
    ) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE rooms SET name = ?, description = ?, door_mode = ?, max_users = ?, \
             wall_color = ?, floor_color = ?, password_hash = COALESCE(?, password_hash), \
             options = ?, wall_pattern = ?, floor_pattern = ?, view = ? \
             WHERE id = ?",
        )
        .bind(&settings.name)
        .bind(&settings.description)
        .bind(settings.door.key())
        .bind(i64::from(settings.max_users))
        .bind(i64::from(settings.wall))
        .bind(i64::from(settings.floor))
        .bind(password_hash)
        .bind(serde_json::to_string(&settings.options).unwrap_or_else(|_| "{}".to_owned()))
        .bind(i64::from(settings.wall_pattern))
        .bind(i64::from(settings.floor_pattern))
        .bind(i64::from(settings.view))
        .bind(room_db_id(id))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Gives Plek `id` the floor plan `text` the owner drew. In the same
    /// go, spul `removed` leaves the Plek (back into its owner's rugzak,
    /// or gone if it has no owner) and spul in `heights` gets its new
    /// height. Returns the spul that went back, by owner.
    pub async fn save_room_layout(
        &self,
        id: RoomId,
        text: &str,
        removed: &[u64],
        heights: &[(u64, i16)],
    ) -> Result<Vec<(UserId, RugzakItem)>, DbError> {
        let room = room_db_id(id);
        let mut tx = self.write().await?;
        sqlx::query("UPDATE rooms SET layout_text = ? WHERE id = ?")
            .bind(text)
            .bind(room)
            .execute(&mut *tx)
            .await?;
        let mut back = Vec::new();
        for &item in removed {
            let item_id = i64::try_from(item).unwrap_or(-1);
            let row: Option<(i64, String)> = sqlx::query_as(
                "UPDATE items SET room_id = NULL, state = NULL, target_room = NULL \
                 WHERE id = ? AND room_id = ? AND owner_id IS NOT NULL \
                 RETURNING owner_id, def_key",
            )
            .bind(item_id)
            .bind(room)
            .fetch_optional(&mut *tx)
            .await?;
            match row {
                Some((owner, def)) => back.push((
                    user_id(owner),
                    RugzakItem {
                        id: ItemId(item),
                        def,
                    },
                )),
                None => {
                    sqlx::query("DELETE FROM items WHERE id = ? AND room_id = ?")
                        .bind(item_id)
                        .bind(room)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        for &(item, z) in heights {
            sqlx::query("UPDATE items SET z = ? WHERE id = ? AND room_id = ?")
                .bind(i64::from(z))
                .bind(i64::try_from(item).unwrap_or(-1))
                .bind(room)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(back)
    }

    /// The account with this name (ignoring case), with its exact name.
    pub async fn user_by_name(&self, name: &str) -> Result<Option<(UserId, String)>, DbError> {
        let row: Option<(i64, String)> =
            sqlx::query_as("SELECT id, name FROM users WHERE name = ?")
                .bind(name)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|(id, name)| (user_id(id), name)))
    }

    /// Lets `user` build in a Plek.
    pub async fn give_rights(&self, room: RoomId, user: UserId) -> Result<(), DbError> {
        sqlx::query("INSERT OR IGNORE INTO room_rights (room_id, user_id) VALUES (?, ?)")
            .bind(room_db_id(room))
            .bind(user_db_id(user))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Takes building rights away.
    pub async fn take_rights(&self, room: RoomId, user: UserId) -> Result<(), DbError> {
        sqlx::query("DELETE FROM room_rights WHERE room_id = ? AND user_id = ?")
            .bind(room_db_id(room))
            .bind(user_db_id(user))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Who may always come in to a Plek, with their names.
    pub async fn room_guests(&self, room: RoomId) -> Result<BTreeMap<UserId, String>, DbError> {
        sqlx::query(
            "SELECT users.id, users.name FROM room_guests \
             JOIN users ON users.id = room_guests.user_id WHERE room_guests.room_id = ?",
        )
        .bind(room_db_id(room))
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(|row| Ok((user_id(row.try_get(0)?), row.try_get(1)?)))
        .collect()
    }

    /// Puts `user` on the guest list of a Plek.
    pub async fn add_guest(&self, room: RoomId, user: UserId) -> Result<(), DbError> {
        sqlx::query("INSERT OR IGNORE INTO room_guests (room_id, user_id) VALUES (?, ?)")
            .bind(room_db_id(room))
            .bind(user_db_id(user))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Takes `user` off the guest list.
    pub async fn remove_guest(&self, room: RoomId, user: UserId) -> Result<(), DbError> {
        sqlx::query("DELETE FROM room_guests WHERE room_id = ? AND user_id = ?")
            .bind(room_db_id(room))
            .bind(user_db_id(user))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The Plekken `user` has a star on, last starred first.
    pub async fn favorite_order(&self, user: UserId) -> Result<Vec<RoomId>, DbError> {
        let rows: Vec<i64> =
            sqlx::query_scalar("SELECT room_id FROM favorites WHERE user_id = ? ORDER BY nr DESC")
                .bind(user_db_id(user))
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(room_id).collect())
    }

    /// Puts a star of `user` on Plek `room`, if they have fewer than
    /// `max` and the Plek exists: `builtin` is one of Pixelplein's own,
    /// otherwise it must be in the database. A star that is already
    /// there stays.
    pub async fn add_favorite(
        &self,
        user: UserId,
        room: RoomId,
        builtin: bool,
        max: usize,
    ) -> Result<AddFavorite, DbError> {
        let inserted = sqlx::query(
            "INSERT OR IGNORE INTO favorites (user_id, room_id, nr) \
             SELECT ?1, ?2, (SELECT COALESCE(MAX(nr), 0) + 1 FROM favorites WHERE user_id = ?1) \
             WHERE (?4 OR EXISTS (SELECT 1 FROM rooms WHERE id = ?2)) \
             AND (SELECT COUNT(*) FROM favorites WHERE user_id = ?1) < ?3",
        )
        .bind(user_db_id(user))
        .bind(room_db_id(room))
        .bind(i64::try_from(max).unwrap_or(i64::MAX))
        .bind(builtin)
        .execute(&self.pool)
        .await?
        .rows_affected();
        if inserted > 0 {
            return Ok(AddFavorite::Added);
        }
        let (already, exists): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM favorites WHERE user_id = ?1 AND room_id = ?2), \
             ?3 OR EXISTS (SELECT 1 FROM rooms WHERE id = ?2)",
        )
        .bind(user_db_id(user))
        .bind(room_db_id(room))
        .bind(builtin)
        .fetch_one(&self.pool)
        .await?;
        Ok(if already {
            AddFavorite::Added
        } else if !exists {
            AddFavorite::NoRoom
        } else {
            AddFavorite::Full
        })
    }

    /// Takes the star of `user` off Plek `room`.
    pub async fn remove_favorite(&self, user: UserId, room: RoomId) -> Result<(), DbError> {
        sqlx::query("DELETE FROM favorites WHERE user_id = ? AND room_id = ?")
            .bind(user_db_id(user))
            .bind(room_db_id(room))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The players' Plekken `user` has a star on, last starred first. A
    /// private Plek is only there while `user` owns it, may build there
    /// or is a guest.
    pub async fn favorite_rooms(
        &self,
        user: UserId,
        limit: usize,
    ) -> Result<Vec<StoredRoom>, DbError> {
        let rows = sqlx::query(select_rooms!(
            "JOIN favorites ON favorites.room_id = rooms.id AND favorites.user_id = ?1 \
             WHERE rooms.door_mode != 'private' OR rooms.owner_id = ?1 OR rooms.id IN ( \
             SELECT room_id FROM room_guests WHERE user_id = ?1 \
             UNION SELECT room_id FROM room_rights WHERE user_id = ?1) \
             ORDER BY favorites.nr DESC LIMIT ?2"
        ))
        .bind(user_db_id(user))
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(room_from_row).collect()
    }

    /// `user` came into Plek `room`: it is their last visit now, and one
    /// more. Only the last `keep` Plekken are remembered.
    pub async fn record_visit(
        &self,
        user: UserId,
        room: RoomId,
        keep: usize,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO visits (user_id, room_id, nr, times) \
             VALUES (?1, ?2, (SELECT COALESCE(MAX(nr), 0) + 1 FROM visits WHERE user_id = ?1), 1) \
             ON CONFLICT (user_id, room_id) DO UPDATE SET \
             nr = (SELECT MAX(nr) + 1 FROM visits WHERE user_id = ?1), times = times + 1",
        )
        .bind(user_db_id(user))
        .bind(room_db_id(room))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM visits WHERE user_id = ?1 AND nr <= \
             (SELECT nr FROM visits WHERE user_id = ?1 ORDER BY nr DESC LIMIT 1 OFFSET ?2)",
        )
        .bind(user_db_id(user))
        .bind(i64::try_from(keep).unwrap_or(i64::MAX))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The Plekken `user` came into lately, last first, each with how
    /// often: at most `limit`, and with `min_times` visits or more. Sorted
    /// by visits instead when `by_times`.
    pub async fn visits(
        &self,
        user: UserId,
        min_times: u32,
        by_times: bool,
        limit: usize,
    ) -> Result<Vec<(RoomId, u32)>, DbError> {
        let query = if by_times {
            "SELECT room_id, times FROM visits WHERE user_id = ? AND times >= ? \
             ORDER BY times DESC, nr DESC LIMIT ?"
        } else {
            "SELECT room_id, times FROM visits WHERE user_id = ? AND times >= ? \
             ORDER BY nr DESC LIMIT ?"
        };
        let rows: Vec<(i64, i64)> = sqlx::query_as(query)
            .bind(user_db_id(user))
            .bind(i64::from(min_times))
            .bind(i64::try_from(limit).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|(room, times)| (room_id(room), u32::try_from(times).unwrap_or(u32::MAX)))
            .collect())
    }

    /// Of the stored Plekken among `ids`, those `user` may see in a list:
    /// a private Plek only while they own it, may build there or are a
    /// guest. In any order.
    pub async fn listed_rooms_for(
        &self,
        user: UserId,
        ids: &[RoomId],
    ) -> Result<Vec<StoredRoom>, DbError> {
        let mut rooms = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(room) = self.room(id).await? else {
                continue;
            };
            if room.door == DoorMode::Private && room.owner != user {
                let (welcome,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM room_guests WHERE room_id = ?1 AND user_id = ?2) \
                     OR EXISTS (SELECT 1 FROM room_rights WHERE room_id = ?1 AND user_id = ?2)",
                )
                .bind(room_db_id(id))
                .bind(user_db_id(user))
                .fetch_one(&self.pool)
                .await?;
                if !welcome {
                    continue;
                }
            }
            rooms.push(room);
        }
        Ok(rooms)
    }

    /// Stores new spul standing in a Plek; returns its id.
    pub async fn insert_item(
        &self,
        room: RoomId,
        owner: Option<UserId>,
        def: &str,
        pos: TilePos,
        z: i16,
        rot: u8,
    ) -> Result<u64, DbError> {
        let row = sqlx::query(
            "INSERT INTO items (def_key, owner_id, room_id, x, y, z, rot) \
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(def)
        .bind(owner.map(user_db_id))
        .bind(room_db_id(room))
        .bind(pos.x)
        .bind(pos.y)
        .bind(z)
        .bind(rot)
        .fetch_one(&self.pool)
        .await?;
        let id: i64 = row.try_get(0)?;
        Ok(u64::try_from(id).unwrap_or(0))
    }

    /// Stores where spul stands now.
    pub async fn move_item(&self, id: u64, pos: TilePos, z: i16, rot: u8) -> Result<(), DbError> {
        sqlx::query("UPDATE items SET x = ?, y = ?, z = ?, rot = ? WHERE id = ?")
            .bind(pos.x)
            .bind(pos.y)
            .bind(z)
            .bind(rot)
            .bind(i64::try_from(id).unwrap_or(-1))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Stores what an item shows.
    pub async fn set_item_state(&self, id: u64, state: u8) -> Result<(), DbError> {
        sqlx::query("UPDATE items SET state = ? WHERE id = ?")
            .bind(state.to_string())
            .bind(i64::try_from(id).unwrap_or(-1))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Stores where a deurmat sends you.
    pub async fn set_item_target(&self, id: u64, target: RoomId) -> Result<(), DbError> {
        sqlx::query("UPDATE items SET target_room = ? WHERE id = ?")
            .bind(room_db_id(target))
            .bind(i64::try_from(id).unwrap_or(-1))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Pairs a new teleport plate with the oldest plate of the same owner
    /// and kind that stands in a plek and has no pair yet. Returns the
    /// partner, if there was one.
    pub async fn pair_teleport(
        &self,
        id: u64,
        owner: UserId,
        def: &str,
    ) -> Result<Option<u64>, DbError> {
        let mut tx = self.pool.begin().await?;
        let id = i64::try_from(id).unwrap_or(-1);
        // A plate that was picked up and put down again keeps its pair.
        let own: Option<(Option<i64>,)> = sqlx::query_as("SELECT link_id FROM items WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        if matches!(own, Some((Some(_),))) {
            return Ok(None);
        }
        let partner: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM items WHERE owner_id = ? AND def_key = ? AND room_id IS NOT NULL \
             AND link_id IS NULL AND id != ? ORDER BY id LIMIT 1",
        )
        .bind(user_db_id(owner))
        .bind(def)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((partner,)) = partner else {
            return Ok(None);
        };
        for (a, b) in [(id, partner), (partner, id)] {
            sqlx::query("UPDATE items SET link_id = ? WHERE id = ?")
                .bind(b)
                .bind(a)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(u64::try_from(partner).ok())
    }

    /// The plek and id of a teleport plate's pair, if it has one that
    /// still stands in a plek.
    pub async fn teleport_target(&self, id: u64) -> Result<Option<(RoomId, u64)>, DbError> {
        let row: Option<(i64, i64)> = sqlx::query_as(
            "SELECT pair.room_id, pair.id FROM items JOIN items AS pair \
             ON pair.id = items.link_id WHERE items.id = ? AND pair.room_id IS NOT NULL",
        )
        .bind(i64::try_from(id).unwrap_or(-1))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(room, item)| (room_id(room), u64::try_from(item).unwrap_or(0))))
    }

    /// Throws a Plek away for good. Spul with an owner goes back into
    /// that owner's rugzak; the rest goes with the Plek, and so do its
    /// rights and bans. Returns the spul that went back, by owner.
    pub async fn delete_room(&self, id: RoomId) -> Result<Vec<(UserId, RugzakItem)>, DbError> {
        let mut tx = self.write().await?;
        let back: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT id, def_key, owner_id FROM items \
             WHERE room_id = ? AND owner_id IS NOT NULL ORDER BY id",
        )
        .bind(room_db_id(id))
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("UPDATE items SET room_id = NULL WHERE room_id = ? AND owner_id IS NOT NULL")
            .bind(room_db_id(id))
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM rooms WHERE id = ?")
            .bind(room_db_id(id))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(back
            .into_iter()
            .map(|(item, def, owner)| {
                (
                    user_id(owner),
                    RugzakItem {
                        id: ItemId(u64::try_from(item).unwrap_or(0)),
                        def,
                    },
                )
            })
            .collect())
    }

    /// Forgets spul that was picked up. (From M10 it goes to the rugzak.)
    pub async fn delete_item(&self, id: u64) -> Result<(), DbError> {
        sqlx::query("DELETE FROM items WHERE id = ?")
            .bind(i64::try_from(id).unwrap_or(-1))
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn db_with_owner() -> (Db, UserId) {
        let db = Db::memory().await.expect("database");
        let session = db
            .register("Eigenaar", "eigenaar@example.nl", "geheimpje")
            .await
            .expect("account");
        (db, session.account.id)
    }

    #[tokio::test]
    async fn favorites_keep_their_order_a_maximum_and_go_with_the_plek() {
        let (db, owner) = db_with_owner().await;
        let a = db
            .create_room(owner, "Kelder", "kamertje", 25)
            .await
            .expect("room");
        let b = db
            .create_room(owner, "Zolder", "zolder", 10)
            .await
            .expect("room");
        let plein = RoomId(1);
        let add = |room, builtin| db.add_favorite(owner, room, builtin, 3);
        assert_eq!(add(a.id, false).await.expect("a"), AddFavorite::Added);
        assert_eq!(add(plein, true).await.expect("plein"), AddFavorite::Added);
        assert_eq!(add(a.id, false).await.expect("again"), AddFavorite::Added);
        assert_eq!(
            add(RoomId(999), false).await.expect("none"),
            AddFavorite::NoRoom
        );
        assert_eq!(
            add(RoomId(5), false).await.expect("none"),
            AddFavorite::NoRoom
        );
        assert_eq!(add(b.id, false).await.expect("b"), AddFavorite::Added);
        assert_eq!(
            db.favorite_order(owner).await.expect("order"),
            [b.id, plein, a.id]
        );
        // Three is the maximum here; a star that is there stays.
        let c = db
            .create_room(owner, "Schuur", "kamertje", 10)
            .await
            .expect("room");
        assert_eq!(add(c.id, false).await.expect("c"), AddFavorite::Full);
        assert_eq!(add(b.id, false).await.expect("b"), AddFavorite::Added);
        // Taking one off makes room; it comes back on top.
        db.remove_favorite(owner, a.id).await.expect("off");
        assert_eq!(add(a.id, false).await.expect("a"), AddFavorite::Added);
        assert_eq!(
            db.favorite_order(owner).await.expect("order"),
            [a.id, b.id, plein]
        );
        let rooms = db.favorite_rooms(owner, 30).await.expect("rooms");
        assert_eq!(rooms.iter().map(|r| r.id).collect::<Vec<_>>(), [a.id, b.id]);
        // A Plek thrown away leaves the favorieten.
        db.delete_room(b.id).await.expect("delete");
        assert_eq!(
            db.favorite_order(owner).await.expect("order"),
            [a.id, plein]
        );
    }

    #[tokio::test]
    async fn visits_count_keep_the_last_and_go_with_the_plek() {
        let (db, owner) = db_with_owner().await;
        let a = db
            .create_room(owner, "Kelder", "kamertje", 25)
            .await
            .expect("room");
        let plein = RoomId(1);
        let b = RoomId(3);
        for room in [plein, a.id, plein, b, plein] {
            db.record_visit(owner, room, 3).await.expect("visit");
        }
        assert_eq!(
            db.visits(owner, 1, false, 10).await.expect("recent"),
            [(plein, 3), (b, 1), (a.id, 1)]
        );
        assert_eq!(
            db.visits(owner, 2, true, 10).await.expect("often"),
            [(plein, 3)]
        );
        // Only the last three are kept: a fourth Plek pushes the oldest out.
        db.record_visit(owner, RoomId(4), 3).await.expect("visit");
        assert_eq!(
            db.visits(owner, 1, false, 10).await.expect("recent"),
            [(RoomId(4), 1), (plein, 3), (b, 1)]
        );
        db.record_visit(owner, a.id, 3).await.expect("visit");
        db.delete_room(a.id).await.expect("delete");
        assert_eq!(
            db.visits(owner, 1, false, 10).await.expect("recent"),
            [(RoomId(4), 1), (plein, 3)]
        );
    }

    #[tokio::test]
    async fn private_plekken_are_only_listed_for_who_is_welcome() {
        let (db, owner) = db_with_owner().await;
        let other = db
            .register("Ander", "ander@example.nl", "geheimpje")
            .await
            .expect("account")
            .account
            .id;
        let open = db
            .create_room(owner, "Open hok", "kamertje", 25)
            .await
            .expect("room");
        let private = db
            .create_room(owner, "Geheim hok", "kamertje", 25)
            .await
            .expect("room");
        let settings = RoomSettings {
            name: "Geheim hok".into(),
            description: String::new(),
            door: DoorMode::Private,
            password: None,
            max_users: 25,
            wall: 0,
            floor: 0,
            ..RoomSettings::default()
        };
        db.save_room_settings(private.id, &settings, None)
            .await
            .expect("save");
        let ids = [open.id, private.id, RoomId(999)];
        let ids_of = |rooms: Vec<StoredRoom>| rooms.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(
            ids_of(db.listed_rooms_for(owner, &ids).await.expect("owner")),
            [open.id, private.id]
        );
        assert_eq!(
            ids_of(db.listed_rooms_for(other, &ids).await.expect("other")),
            [open.id]
        );
        db.add_guest(private.id, other).await.expect("guest");
        assert_eq!(
            ids_of(db.listed_rooms_for(other, &ids).await.expect("guest")),
            [open.id, private.id]
        );
    }

    #[tokio::test]
    async fn new_rooms_get_ids_from_100_and_are_listed() {
        let (db, owner) = db_with_owner().await;
        let a = db
            .create_room(owner, "Kelder", "kamertje", 25)
            .await
            .expect("room");
        let b = db
            .create_room(owner, "Zolder", "zolder", 10)
            .await
            .expect("room");
        // De eigenaar kreeg bij zijn account al plek 100.
        let start = db
            .rooms_of(owner, 10)
            .await
            .expect("mine")
            .last()
            .expect("start")
            .id;
        assert_eq!(start, RoomId(100));
        assert_eq!(a.id, RoomId(101));
        assert_eq!(b.id, RoomId(102));
        assert_eq!(a.owner_name, "Eigenaar");
        assert_eq!(a.door, DoorMode::Open);
        assert_eq!(db.count_rooms(owner).await.expect("count"), 3);
        let mine = db.rooms_of(owner, 10).await.expect("mine");
        assert_eq!(
            mine.iter().map(|r| r.id).collect::<Vec<_>>(),
            [b.id, a.id, start]
        );
        let found = db.search_rooms("ELD", 10).await.expect("search");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Kelder");
        assert!(db.search_rooms("%", 10).await.expect("search").is_empty());
    }

    #[tokio::test]
    async fn settings_rights_and_items_are_kept() {
        let (db, owner) = db_with_owner().await;
        let friend = db
            .register("Vriendje", "vriendje@example.nl", "geheimpje")
            .await
            .expect("account");
        let room = db
            .create_room(owner, "Kelder", "kamertje", 25)
            .await
            .expect("room");
        let settings = RoomSettings {
            name: "Kelderbar".into(),
            description: "Open tot laat".into(),
            door: DoorMode::Password,
            password: None,
            max_users: 8,
            wall: 2,
            floor: 5,
            wall_pattern: 3,
            floor_pattern: 4,
            view: 5,
            options: RoomOptions {
                light: 3,
                filter_words: vec!["taart".into()],
                no_trade: true,
                ..RoomOptions::default()
            },
        };
        db.save_room_settings(room.id, &settings, Some("hash"))
            .await
            .expect("save");
        db.give_rights(room.id, friend.account.id)
            .await
            .expect("rights");
        let low = db
            .insert_item(room.id, Some(owner), "tafel", TilePos::new(2, 2), 0, 0)
            .await
            .expect("item");
        let high = db
            .insert_item(room.id, Some(owner), "plant", TilePos::new(2, 2), 2, 0)
            .await
            .expect("item");
        let gone = db
            .insert_item(room.id, None, "kruk", TilePos::new(1, 1), 0, 0)
            .await
            .expect("item");
        db.move_item(low, TilePos::new(3, 2), 0, 2)
            .await
            .expect("move");
        db.delete_item(gone).await.expect("delete");

        let loaded = db.load_room(room.id).await.expect("load").expect("exists");
        assert_eq!(loaded.room.name, "Kelderbar");
        assert_eq!(loaded.room.door, DoorMode::Password);
        assert_eq!(loaded.room.password_hash.as_deref(), Some("hash"));
        assert_eq!(
            (loaded.room.max_users, loaded.room.wall, loaded.room.floor),
            (8, 2, 5)
        );
        assert_eq!(loaded.room.options, settings.options);
        assert_eq!(
            (
                loaded.room.wall_pattern,
                loaded.room.floor_pattern,
                loaded.room.view
            ),
            (3, 4, 5)
        );
        assert_eq!(
            loaded.rights.get(&friend.account.id).map(String::as_str),
            Some("Vriendje")
        );
        let ids: Vec<u64> = loaded.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [low, high]);
        assert_eq!(loaded.items[0].pos, TilePos::new(3, 2));
        assert_eq!(loaded.items[0].rot, 2);

        // Saving without a new password keeps the old one.
        db.save_room_settings(room.id, &settings, None)
            .await
            .expect("save");
        let again = db.room(room.id).await.expect("room").expect("exists");
        assert_eq!(again.password_hash.as_deref(), Some("hash"));

        db.take_rights(room.id, friend.account.id)
            .await
            .expect("rights");
        let loaded = db.load_room(room.id).await.expect("load").expect("exists");
        assert!(loaded.rights.is_empty());
        assert!(db.load_room(RoomId(5000)).await.expect("load").is_none());
    }

    #[tokio::test]
    async fn teleport_plates_pair_up_and_states_are_kept() {
        let (db, owner) = db_with_owner().await;
        let a = db
            .create_room(owner, "Kamer A", "kamertje", 25)
            .await
            .expect("room");
        let b = db
            .create_room(owner, "Kamer B", "gang", 25)
            .await
            .expect("room");
        let place = |room: RoomId, x: i16| {
            let db = db.clone();
            async move {
                db.insert_item(room, Some(owner), "teleportplaat", TilePos::new(x, 2), 0, 0)
                    .await
                    .expect("item")
            }
        };
        let first = place(a.id, 2).await;
        assert_eq!(
            db.pair_teleport(first, owner, "teleportplaat")
                .await
                .expect("pair"),
            None
        );
        assert_eq!(db.teleport_target(first).await.expect("target"), None);
        let second = place(b.id, 3).await;
        assert_eq!(
            db.pair_teleport(second, owner, "teleportplaat")
                .await
                .expect("pair"),
            Some(first)
        );
        assert_eq!(
            db.teleport_target(first).await.expect("target"),
            Some((b.id, second))
        );
        assert_eq!(
            db.teleport_target(second).await.expect("target"),
            Some((a.id, first))
        );
        // A third waits for a partner of its own.
        let third = place(b.id, 5).await;
        assert_eq!(
            db.pair_teleport(third, owner, "teleportplaat")
                .await
                .expect("pair"),
            None
        );
        // Picking one up leaves the other without a pair.
        db.delete_item(second).await.expect("delete");
        assert_eq!(db.teleport_target(first).await.expect("target"), None);

        db.set_item_state(first, 1).await.expect("state");
        db.set_item_target(third, RoomId(2)).await.expect("target");
        let loaded = db.load_room(a.id).await.expect("load").expect("room");
        assert_eq!(loaded.items[0].state, 1);
        let loaded = db.load_room(b.id).await.expect("load").expect("room");
        assert_eq!(loaded.items[0].target, Some(RoomId(2)));
    }

    #[tokio::test]
    async fn a_deleted_room_gives_its_spul_back() {
        let (db, owner) = db_with_owner().await;
        let friend = db
            .register("Vriendje", "vriendje@example.nl", "geheimpje")
            .await
            .expect("account");
        let friend = friend.account.id;
        let room = db
            .create_room(owner, "Kelder", "kamertje", 25)
            .await
            .expect("room");
        let other = db
            .create_room(owner, "Zolder", "zolder", 25)
            .await
            .expect("room");
        db.give_rights(room.id, friend).await.expect("rights");
        db.ban_from_room(room.id, friend).await.expect("ban");
        let mine = db
            .insert_item(room.id, Some(owner), "tafel", TilePos::new(2, 2), 0, 0)
            .await
            .expect("item");
        let theirs = db
            .insert_item(room.id, Some(friend), "plant", TilePos::new(3, 2), 0, 0)
            .await
            .expect("item");
        db.insert_item(room.id, None, "kruk", TilePos::new(1, 1), 0, 0)
            .await
            .expect("item");
        let elsewhere = db
            .insert_item(other.id, Some(owner), "lamp", TilePos::new(1, 1), 0, 0)
            .await
            .expect("item");

        let back = db.delete_room(room.id).await.expect("delete");
        let back: Vec<(UserId, u64)> = back.iter().map(|(u, i)| (*u, i.id.0)).collect();
        assert_eq!(back, [(owner, mine), (friend, theirs)]);
        assert!(db.room(room.id).await.expect("room").is_none());
        // Over: de andere plek en de ingerichte eerste plek.
        assert_eq!(db.count_rooms(owner).await.expect("count"), 2);
        let rugzak: Vec<u64> = db
            .rugzak(owner)
            .await
            .expect("rugzak")
            .iter()
            .map(|i| i.id.0)
            .collect();
        assert_eq!(rugzak, [mine]);
        let rugzak: Vec<u64> = db
            .rugzak(friend)
            .await
            .expect("rugzak")
            .iter()
            .map(|i| i.id.0)
            .collect();
        assert_eq!(rugzak, [theirs]);
        let left = db.load_room(other.id).await.expect("load").expect("room");
        assert_eq!(
            left.items.iter().map(|i| i.id).collect::<Vec<_>>(),
            [elsewhere]
        );
        // Throwing away what is gone already changes nothing.
        assert!(db.delete_room(room.id).await.expect("delete").is_empty());
    }

    #[tokio::test]
    async fn names_are_found_without_regard_to_case() {
        let (db, owner) = db_with_owner().await;
        assert_eq!(
            db.user_by_name("eigenaar").await.expect("lookup"),
            Some((owner, "Eigenaar".to_owned()))
        );
        assert_eq!(db.user_by_name("Niemand").await.expect("lookup"), None);
    }
}
