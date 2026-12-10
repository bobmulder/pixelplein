//! De instellingen van bots in de database (tabel `bots`, bij de laadpaal).
//! Wat een bot in een plek doet, staat in `room/bot.rs`.

use pixelplein_protocol::BotInstellingen;

use pixelplein_protocol::{RoomId, UserId};

use crate::db::{Db, DbError, user_db_id, user_id};

impl Db {
    /// De instellingen van de bot bij laadpaal `item`, als de eigenaar ze
    /// ooit bewaarde.
    pub async fn bot_instellingen(&self, item: u64) -> Result<Option<BotInstellingen>, DbError> {
        type Rij = (String, String, bool, bool, String, bool, String, String);
        let rij: Option<Rij> = sqlx::query_as(
            "SELECT naam, zinnen, rondlopen, groeten, antwoorden, ober, vragen, regels FROM bots \
             WHERE item_id = ?",
        )
        .bind(item as i64)
        .fetch_optional(&self.pool)
        .await?;
        Ok(rij.map(
            |(naam, zinnen, rondlopen, groeten, antwoorden, ober, vragen, regels)| {
                BotInstellingen {
                    naam,
                    zinnen: serde_json::from_str(&zinnen).unwrap_or_default(),
                    rondlopen,
                    groeten,
                    antwoorden: serde_json::from_str(&antwoorden).unwrap_or_default(),
                    ober,
                    vragen: serde_json::from_str(&vragen).unwrap_or_default(),
                    regels: serde_json::from_str(&regels).unwrap_or_default(),
                }
            },
        ))
    }

    /// Bewaart de instellingen van de bot bij laadpaal `item`, met `door`
    /// als wie de naam en zinnen gaf.
    pub async fn bewaar_bot(
        &self,
        item: u64,
        inst: &BotInstellingen,
        door: UserId,
    ) -> Result<(), DbError> {
        let zinnen = serde_json::to_string(&inst.zinnen).unwrap_or_else(|_| "[]".to_owned());
        let antwoorden =
            serde_json::to_string(&inst.antwoorden).unwrap_or_else(|_| "[]".to_owned());
        sqlx::query(
            "INSERT INTO bots (item_id, naam, zinnen, rondlopen, groeten, gezet_door, antwoorden, ober, \
             vragen, regels) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(item_id) DO UPDATE SET naam = excluded.naam, zinnen = excluded.zinnen, \
             rondlopen = excluded.rondlopen, groeten = excluded.groeten, \
             gezet_door = excluded.gezet_door, antwoorden = excluded.antwoorden, \
             ober = excluded.ober, vragen = excluded.vragen, regels = excluded.regels",
        )
        .bind(item as i64)
        .bind(&inst.naam)
        .bind(zinnen)
        .bind(inst.rondlopen)
        .bind(inst.groeten)
        .bind(user_db_id(door))
        .bind(antwoorden)
        .bind(inst.ober)
        .bind(serde_json::to_string(&inst.vragen).unwrap_or_else(|_| "[]".to_owned()))
        .bind(serde_json::to_string(&inst.regels).unwrap_or_else(|_| "[]".to_owned()))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Wie verantwoordelijk is voor wat de bot bij laadpaal `item` zegt:
    /// wie de zinnen gaf, en anders de eigenaar van de laadpaal. `None`
    /// voor een laadpaal zonder eigenaar (een Pleinplek).
    pub async fn bot_gever(&self, item: u64) -> Result<Option<(UserId, String)>, DbError> {
        let rij: Option<(i64, String)> = sqlx::query_as(
            "SELECT users.id, users.name FROM items \
             LEFT JOIN bots ON bots.item_id = items.id \
             JOIN users ON users.id = COALESCE(bots.gezet_door, items.owner_id) \
             WHERE items.id = ?",
        )
        .bind(item as i64)
        .fetch_optional(&self.pool)
        .await?;
        Ok(rij.map(|(id, naam)| (user_id(id), naam)))
    }

    /// Wie er de laatste `dagen` dagen in plek `room` kwam: speler, naam en
    /// wanneer (seconden sinds 1970), de laatste eerst; hoogstens `max`.
    pub async fn bot_bezoek(
        &self,
        room: RoomId,
        sinds: i64,
        max: i64,
    ) -> Result<Vec<(UserId, String, i64)>, DbError> {
        let rijen: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT users.id, users.name, bot_bezoek.laatst FROM bot_bezoek \
             JOIN users ON users.id = bot_bezoek.user_id \
             WHERE bot_bezoek.room_id = ? AND bot_bezoek.laatst >= ? \
             ORDER BY bot_bezoek.laatst DESC LIMIT ?",
        )
        .bind(room.0 as i64)
        .bind(sinds)
        .bind(max)
        .fetch_all(&self.pool)
        .await?;
        Ok(rijen
            .into_iter()
            .map(|(id, naam, laatst)| (user_id(id), naam, laatst))
            .collect())
    }

    /// Onthoudt dat `user` nu (`laatst`) in plek `room` kwam.
    pub async fn bewaar_bot_bezoek(
        &self,
        room: RoomId,
        user: UserId,
        laatst: i64,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO bot_bezoek (room_id, user_id, laatst) VALUES (?, ?, ?) \
             ON CONFLICT(room_id, user_id) DO UPDATE SET laatst = excluded.laatst",
        )
        .bind(room.0 as i64)
        .bind(user_db_id(user))
        .bind(laatst)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
