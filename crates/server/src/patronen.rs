//! Behang, vloerpatronen en uitzichten in de database (FEATURES 3.8):
//! welke patronen een speler kocht. Kopen gaat zoals spul op de Markt: in
//! één transactie met de regel in `transactions`, en een aankoop met een
//! sleutel die al eens lukte, kost niets nog eens.

use pixelplein_protocol::UserId;
use pixelplein_protocol::patroon::Patroon;

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::knopen::audit;

/// Waarom een patroon niet gekocht werd.
#[derive(Debug)]
pub enum KoopFout {
    NietGenoegKnopen,
    /// De speler heeft het al.
    HebJeAl,
    Db(DbError),
}

impl From<sqlx::Error> for KoopFout {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err.into())
    }
}

impl From<DbError> for KoopFout {
    fn from(err: DbError) -> Self {
        Self::Db(err)
    }
}

/// Het saldo van speler `id`, in een lopende transactie.
async fn saldo(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    id: i64,
) -> Result<u32, sqlx::Error> {
    let (knopen,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;
    Ok(u32::try_from(knopen).unwrap_or(0))
}

impl Db {
    /// De sleutels van alle patronen die `user` kocht, op volgorde van naam.
    pub async fn patronen(&self, user: UserId) -> Result<Vec<String>, DbError> {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT patroon FROM patronen WHERE user_id = ? ORDER BY patroon")
                .bind(user_db_id(user))
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|(p,)| p).collect())
    }

    /// Koopt `patroon` voor `user`. Geeft het saldo erna. Lukte de aankoop
    /// met deze `key` al eerder, dan gaat er niets nog eens af.
    pub async fn koop_patroon(
        &self,
        user: UserId,
        patroon: &Patroon,
        key: u32,
    ) -> Result<u32, KoopFout> {
        let mut tx = self.write().await?;
        let id = user_db_id(user);
        let eerder: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM transactions WHERE user_id = ? AND purchase_key = ?")
                .bind(id)
                .bind(i64::from(key))
                .fetch_optional(&mut *tx)
                .await?;
        if eerder.is_some() {
            let knopen = saldo(&mut tx, id).await?;
            tx.commit().await?;
            return Ok(knopen);
        }
        let sleutel = patroon.key();
        let al: Option<(i64,)> =
            sqlx::query_as("SELECT 1 FROM patronen WHERE user_id = ? AND patroon = ?")
                .bind(id)
                .bind(&sleutel)
                .fetch_optional(&mut *tx)
                .await?;
        if al.is_some() {
            return Err(KoopFout::HebJeAl);
        }
        let prijs = i64::from(patroon.prijs);
        let betaald =
            sqlx::query("UPDATE users SET knopen = knopen - ? WHERE id = ? AND knopen >= ?")
                .bind(prijs)
                .bind(id)
                .bind(prijs)
                .execute(&mut *tx)
                .await?
                .rows_affected()
                == 1;
        if !betaald {
            return Err(KoopFout::NietGenoegKnopen);
        }
        sqlx::query("INSERT INTO patronen (user_id, patroon, created_at) VALUES (?, ?, ?)")
            .bind(id)
            .bind(&sleutel)
            .bind(unix_now())
            .execute(&mut *tx)
            .await?;
        audit(
            &mut tx,
            id,
            -prijs,
            &format!("markt:{sleutel}"),
            Some(key),
            None,
        )
        .await?;
        let knopen = saldo(&mut tx, id).await?;
        tx.commit().await?;
        Ok(knopen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::markt::START_KNOPEN;
    use pixelplein_protocol::patroon::{PRIJS_BEHANG, Soort, patroon};

    #[tokio::test]
    async fn kopen_kost_een_keer_en_blijft() {
        let db = Db::memory().await.expect("db");
        let user = db
            .register("Noor", "noor@example.nl", "geheimpje")
            .await
            .expect("account")
            .account
            .id;
        assert!(db.patronen(user).await.expect("lijst").is_empty());
        let strepen = patroon(Soort::Behang, 1).expect("strepen");
        let na = db.koop_patroon(user, strepen, 1).await.expect("gekocht");
        assert_eq!(na, START_KNOPEN - PRIJS_BEHANG);
        // Dezelfde sleutel nog eens: niets erbij, niets eraf.
        let nog = db.koop_patroon(user, strepen, 1).await.expect("zelfde");
        assert_eq!(nog, na);
        // Een nieuwe sleutel: dat heb je al.
        assert!(matches!(
            db.koop_patroon(user, strepen, 2).await,
            Err(KoopFout::HebJeAl)
        ));
        assert_eq!(
            db.patronen(user).await.expect("lijst"),
            vec!["behang:strepen".to_owned()]
        );
        // Te duur: alles op tot er niet genoeg meer is.
        let mut key = 10;
        let mut laatste = Ok(0);
        for soort in Soort::ALL {
            for nr in 1..soort.aantal() {
                if soort == Soort::Behang && nr == 1 {
                    continue;
                }
                key += 1;
                laatste = db
                    .koop_patroon(user, patroon(soort, nr).expect("patroon"), key)
                    .await;
                if laatste.is_err() {
                    break;
                }
            }
            if laatste.is_err() {
                break;
            }
        }
        assert!(matches!(laatste, Err(KoopFout::NietGenoegKnopen)));
        let reasons = db.transactions(user).await.expect("audit");
        assert!(
            reasons
                .iter()
                .any(|(d, r)| { *d == -i64::from(PRIJS_BEHANG) && r == "markt:behang:strepen" })
        );
    }
}
