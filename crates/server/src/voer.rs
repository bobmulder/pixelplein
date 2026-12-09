//! De voerbak: dierenvoer kopen met Knopen en een portie eruit halen als
//! je een dier voert. Elk nieuw dier komt met een paar porties brokjes.

use pixelplein_protocol::UserId;
use pixelplein_protocol::dier::{MAX_VOER, VOER_PER_KEER, Voer, Voerbak};
use sqlx::{Sqlite, Transaction};

use crate::db::{Db, DbError, user_db_id};
use crate::knopen::audit;

/// De naam van `voer` in de database.
fn voer_naam(voer: Voer) -> &'static str {
    match voer {
        Voer::Brokjes => "brokjes",
        Voer::Lekkernij => "lekkernij",
    }
}

/// Waarom voer kopen niet lukte.
#[derive(Debug)]
pub enum KoopVoerFout {
    NietGenoegKnopen,
    /// Er past niet meer in de voerbak.
    Vol,
    /// De aankoopsleutel was al voor iets anders dan voer gebruikt.
    SleutelGebruikt,
    Db(DbError),
}

impl From<sqlx::Error> for KoopVoerFout {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err.into())
    }
}

/// Wat er in de voerbak van `id` (een database-id) zit.
async fn lees(tx: &mut Transaction<'static, Sqlite>, id: i64) -> Result<Voerbak, sqlx::Error> {
    let rijen: Vec<(String, i64)> =
        sqlx::query_as("SELECT voer, aantal FROM dierenvoer WHERE owner_id = ?")
            .bind(id)
            .fetch_all(&mut **tx)
            .await?;
    let mut bak = Voerbak::default();
    for (naam, aantal) in rijen {
        if let Some(voer) = Voer::ALL.into_iter().find(|&v| voer_naam(v) == naam) {
            bak.zet(voer, u16::try_from(aantal).unwrap_or(0));
        }
    }
    Ok(bak)
}

/// Doet `n` porties `voer` in de voerbak van `id`, tot [`MAX_VOER`].
pub(crate) async fn geef_voer(
    tx: &mut Transaction<'static, Sqlite>,
    id: i64,
    voer: Voer,
    n: u16,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO dierenvoer (owner_id, voer, aantal) VALUES (?, ?, MIN(?, ?)) \
         ON CONFLICT (owner_id, voer) DO UPDATE SET aantal = MIN(aantal + excluded.aantal, ?)",
    )
    .bind(id)
    .bind(voer_naam(voer))
    .bind(i64::from(n))
    .bind(i64::from(MAX_VOER))
    .bind(i64::from(MAX_VOER))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl Db {
    /// Wat er in de voerbak van `baas` zit.
    pub async fn voerbak(&self, baas: UserId) -> Result<Voerbak, DbError> {
        let mut tx = self.pool.begin().await?;
        let bak = lees(&mut tx, user_db_id(baas)).await?;
        tx.commit().await?;
        Ok(bak)
    }

    /// Koopt [`VOER_PER_KEER`] porties `voer` voor `baas`, als `key` nog
    /// niet gebruikt is; met dezelfde `key` gebeurt er niets meer. Geeft de
    /// voerbak en het saldo daarna.
    pub async fn buy_voer(
        &self,
        baas: UserId,
        voer: Voer,
        key: u32,
    ) -> Result<(Voerbak, u32), KoopVoerFout> {
        let mut tx = self.write().await?;
        let id = user_db_id(baas);
        let before: Option<(String,)> = sqlx::query_as(
            "SELECT reason FROM transactions WHERE user_id = ? AND purchase_key = ?",
        )
        .bind(id)
        .bind(i64::from(key))
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((reason,)) = before {
            if !reason.starts_with("dierenvoer:") {
                return Err(KoopVoerFout::SleutelGebruikt);
            }
        } else {
            let bak = lees(&mut tx, id).await?;
            if bak.van(voer) + VOER_PER_KEER > MAX_VOER {
                return Err(KoopVoerFout::Vol);
            }
            let prijs = i64::from(voer.prijs());
            let paid =
                sqlx::query("UPDATE users SET knopen = knopen - ? WHERE id = ? AND knopen >= ?")
                    .bind(prijs)
                    .bind(id)
                    .bind(prijs)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected()
                    == 1;
            if !paid {
                return Err(KoopVoerFout::NietGenoegKnopen);
            }
            geef_voer(&mut tx, id, voer, VOER_PER_KEER).await?;
            audit(
                &mut tx,
                id,
                -prijs,
                &format!("dierenvoer:{}", voer_naam(voer)),
                Some(key),
                None,
            )
            .await?;
        }
        let bak = lees(&mut tx, id).await?;
        let (knopen,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok((bak, u32::try_from(knopen).unwrap_or(0)))
    }

    /// Haalt een portie `voer` uit de voerbak van `baas`. `None` als die
    /// op is, anders de voerbak daarna.
    pub async fn eet_voer(&self, baas: UserId, voer: Voer) -> Result<Option<Voerbak>, DbError> {
        let mut tx = self.write().await?;
        let id = user_db_id(baas);
        let op = sqlx::query(
            "UPDATE dierenvoer SET aantal = aantal - 1 \
             WHERE owner_id = ? AND voer = ? AND aantal > 0",
        )
        .bind(id)
        .bind(voer_naam(voer))
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 0;
        if op {
            return Ok(None);
        }
        let bak = lees(&mut tx, id).await?;
        tx.commit().await?;
        Ok(Some(bak))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::markt::START_KNOPEN;

    async fn speler(db: &Db) -> UserId {
        db.register("Noor", "noor@example.nl", "geheim-wachtwoord")
            .await
            .expect("account")
            .account
            .id
    }

    #[tokio::test]
    async fn kopen_en_eten() {
        let db = Db::memory().await.expect("db");
        let noor = speler(&db).await;
        assert_eq!(db.voerbak(noor).await.expect("bak"), Voerbak::default());
        assert_eq!(db.eet_voer(noor, Voer::Brokjes).await.expect("eet"), None);
        let (bak, knopen) = db.buy_voer(noor, Voer::Brokjes, 1).await.expect("koop");
        assert_eq!(bak.brokjes, VOER_PER_KEER);
        assert_eq!(knopen, START_KNOPEN - Voer::Brokjes.prijs());
        // Dezelfde sleutel koopt niet nog eens.
        let (bak, knopen2) = db.buy_voer(noor, Voer::Brokjes, 1).await.expect("koop");
        assert_eq!((bak.brokjes, knopen2), (VOER_PER_KEER, knopen));
        let bak = db
            .eet_voer(noor, Voer::Brokjes)
            .await
            .expect("eet")
            .expect("er was voer");
        assert_eq!(bak.brokjes, VOER_PER_KEER - 1);
        assert_eq!(bak.lekkernij, 0);
    }

    #[tokio::test]
    async fn de_voerbak_raakt_vol() {
        let db = Db::memory().await.expect("db");
        let noor = speler(&db).await;
        let mut tx = db.write().await.expect("tx");
        geef_voer(&mut tx, user_db_id(noor), Voer::Lekkernij, 500)
            .await
            .expect("geef");
        tx.commit().await.expect("commit");
        assert_eq!(db.voerbak(noor).await.expect("bak").lekkernij, MAX_VOER);
        assert!(matches!(
            db.buy_voer(noor, Voer::Lekkernij, 2).await,
            Err(KoopVoerFout::Vol)
        ));
    }
}
