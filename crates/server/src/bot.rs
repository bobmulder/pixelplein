//! De instellingen van bots in de database (tabel `bots`, bij de laadpaal).
//! Wat een bot in een plek doet, staat in `room/bot.rs`.

use pixelplein_protocol::BotInstellingen;

use crate::db::{Db, DbError};

impl Db {
    /// De instellingen van de bot bij laadpaal `item`, als de eigenaar ze
    /// ooit bewaarde.
    pub async fn bot_instellingen(&self, item: u64) -> Result<Option<BotInstellingen>, DbError> {
        let rij: Option<(String, String, bool, bool)> =
            sqlx::query_as("SELECT naam, zinnen, rondlopen, groeten FROM bots WHERE item_id = ?")
                .bind(item as i64)
                .fetch_optional(&self.pool)
                .await?;
        Ok(
            rij.map(|(naam, zinnen, rondlopen, groeten)| BotInstellingen {
                naam,
                zinnen: serde_json::from_str(&zinnen).unwrap_or_default(),
                rondlopen,
                groeten,
            }),
        )
    }

    /// Bewaart de instellingen van de bot bij laadpaal `item`.
    pub async fn bewaar_bot(&self, item: u64, inst: &BotInstellingen) -> Result<(), DbError> {
        let zinnen = serde_json::to_string(&inst.zinnen).unwrap_or_else(|_| "[]".to_owned());
        sqlx::query(
            "INSERT INTO bots (item_id, naam, zinnen, rondlopen, groeten) VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT(item_id) DO UPDATE SET naam = excluded.naam, zinnen = excluded.zinnen, \
             rondlopen = excluded.rondlopen, groeten = excluded.groeten",
        )
        .bind(item as i64)
        .bind(&inst.naam)
        .bind(zinnen)
        .bind(inst.rondlopen)
        .bind(inst.groeten)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
