//! De kledingkast van een account (zie [`pixelplein_protocol::kleding`]):
//! kleding aantrekken ruilt het spul in voor een plek in de kast, en alleen
//! wat in de kast zit, mag je dragen.

use pixelplein_protocol::kleding::{Gedragen, Stuk, kleding};
use pixelplein_protocol::{RoomId, UserId};

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::knopen::item_db_id;

impl Db {
    /// Alles in de kledingkast van `user`, op nummer en kleur.
    pub async fn kledingkast(&self, user: UserId) -> Result<Vec<Stuk>, DbError> {
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT stuk, kleur FROM kledingkast WHERE user_id = ? ORDER BY stuk, kleur",
        )
        .bind(user_db_id(user))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(stuk, kleur)| {
                Some(Stuk {
                    id: u16::try_from(stuk).ok()?,
                    kleur: u8::try_from(kleur).ok()?,
                })
            })
            .collect())
    }

    /// `aan` met alleen de stukken die `user` in de kast heeft.
    pub async fn alleen_eigen_kleding(
        &self,
        user: UserId,
        aan: Gedragen,
    ) -> Result<Gedragen, DbError> {
        if aan.is_leeg() {
            return Ok(aan);
        }
        let kast = self.kledingkast(user).await?;
        Ok(aan.alleen(|stuk| kast.contains(&stuk)))
    }

    /// Trekt kledingstuk `item` van `user` aan: het spul is op en het stuk
    /// gaat in de kast. Het spul moet van `user` zijn en in de rugzak liggen
    /// (`room` is `None`) of in plek `room` staan. `None` als dat niet zo is
    /// of als het geen kleding is; er verandert dan niets.
    pub async fn trek_aan(
        &self,
        item: u64,
        user: UserId,
        room: Option<RoomId>,
    ) -> Result<Option<Stuk>, DbError> {
        let mut tx = self.write().await?;
        let owner = user_db_id(user);
        let row: Option<(String, Option<i64>)> =
            sqlx::query_as("SELECT def_key, room_id FROM items WHERE id = ? AND owner_id = ?")
                .bind(item_db_id(item))
                .bind(owner)
                .fetch_optional(&mut *tx)
                .await?;
        let room = room.map(|r| i64::try_from(r.0).unwrap_or(-1));
        let Some((def, _)) = row.filter(|(_, waar)| *waar == room) else {
            return Ok(None);
        };
        let Some((_, stuk)) = kleding().van_spul(&def) else {
            return Ok(None);
        };
        sqlx::query("DELETE FROM items WHERE id = ?")
            .bind(item_db_id(item))
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO kledingkast (user_id, stuk, kleur, since) VALUES (?, ?, ?, ?)",
        )
        .bind(owner)
        .bind(i64::from(stuk.id))
        .bind(i64::from(stuk.kleur))
        .bind(unix_now())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(stuk))
    }
}

#[cfg(test)]
mod tests {
    use pixelplein_protocol::kleding::Vak;

    use super::*;

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{name}@example.nl"), "geheimpje")
            .await
            .expect("account")
            .account
            .id
    }

    #[tokio::test]
    async fn aantrekken_ruilt_het_spul_in_voor_de_kast() {
        let db = Db::memory().await.expect("db");
        let mira = account(&db, "Mira").await;
        let noor = account(&db, "Noor").await;
        let bril = kleding()
            .iter()
            .find(|k| k.vak() == Vak::Extra)
            .expect("bril");
        let def = format!("{}#2", bril.def_key());
        let gekocht = db.buy(mira, &def, 5, 1).await.expect("gekocht").item;
        let stoel = db.buy(mira, "stoel", 5, 2).await.expect("gekocht").item;
        assert_eq!(
            db.trek_aan(gekocht.id.0, noor, None).await.expect("db"),
            None,
            "alleen wie het heeft"
        );
        assert_eq!(db.trek_aan(stoel.id.0, mira, None).await.expect("db"), None);
        assert_eq!(
            db.trek_aan(gekocht.id.0, mira, Some(RoomId(1)))
                .await
                .expect("db"),
            None,
            "het ligt in de rugzak, niet in een plek"
        );
        let stuk = Stuk {
            id: bril.id,
            kleur: 2,
        };
        assert_eq!(
            db.trek_aan(gekocht.id.0, mira, None).await.expect("db"),
            Some(stuk)
        );
        assert_eq!(db.kledingkast(mira).await.expect("kast"), [stuk]);
        assert_eq!(
            db.trek_aan(gekocht.id.0, mira, None).await.expect("db"),
            None,
            "op is op"
        );
        let rugzak = db.rugzak(mira).await.expect("rugzak");
        assert_eq!(rugzak.len(), 1, "alleen de stoel is er nog");
        assert!(db.kledingkast(noor).await.expect("kast").is_empty());

        let mut aan = Gedragen::default();
        aan.set(Vak::Extra, Some(stuk));
        assert_eq!(db.alleen_eigen_kleding(mira, aan).await.expect("db"), aan);
        assert!(
            db.alleen_eigen_kleding(noor, aan)
                .await
                .expect("db")
                .is_leeg()
        );
    }
}
