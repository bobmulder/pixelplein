//! Pluimen in de database: een speler geeft een ander een pluim, en de
//! ontvanger krijgt er een Knoop voor.
//!
//! Alles van één pluim gebeurt in één SQL-transactie: tellen hoeveel de
//! gever vandaag al gaf, de pluim bewaren en de Knoop met zijn regel in
//! `transactions`. Twee pluimen tegelijk kunnen zo nooit allebei de laatste
//! van de dag zijn.

use pixelplein_protocol::UserId;
use pixelplein_protocol::kaartje::{
    PLUIM_KNOPEN, PLUIM_KNOPEN_PER_DAG, PLUIM_REDEN, PLUIMEN_PER_DAG,
};
use pixelplein_protocol::markt::MAX_KNOPEN;

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::knopen::audit;

/// Seconden in een dag.
const DAG: i64 = 24 * 60 * 60;

/// Hoe het geven van een pluim afliep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gegeven {
    /// De pluim is gegeven. `knopen` is het nieuwe saldo van de ontvanger
    /// als die er een Knoop bij kreeg, of `None` als de pluim-Knopen van
    /// vandaag op waren.
    Ja { knopen: Option<u32> },
    /// Deze gever gaf deze ontvanger vandaag al een pluim.
    AlGegeven,
    /// De gever heeft vandaag geen pluimen meer.
    OpVoorVandaag,
}

/// Wat een speler over pluimen weet van een ander.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PluimStand {
    /// Hoeveel pluimen de ander in totaal kreeg.
    pub totaal: u32,
    /// Of de kijker de ander vandaag al een pluim gaf.
    pub gegeven: bool,
    /// Hoeveel pluimen de kijker vandaag nog mag geven.
    pub over: u32,
}

fn aantal(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

impl Db {
    /// Hoe het met pluimen staat tussen kijker `viewer` en `user` op `day`.
    pub async fn pluim_stand(
        &self,
        user: UserId,
        viewer: Option<UserId>,
        day: i64,
    ) -> Result<PluimStand, DbError> {
        let (totaal,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM pluimen WHERE receiver_id = ?")
                .bind(user_db_id(user))
                .fetch_one(&self.pool)
                .await?;
        let mut stand = PluimStand {
            totaal: aantal(totaal),
            ..PluimStand::default()
        };
        if let Some(viewer) = viewer {
            let (vandaag, aan_hen): (i64, i64) = sqlx::query_as(
                "SELECT COUNT(*), COALESCE(SUM(receiver_id = ?), 0) FROM pluimen \
                 WHERE giver_id = ? AND day = ?",
            )
            .bind(user_db_id(user))
            .bind(user_db_id(viewer))
            .bind(day)
            .fetch_one(&self.pool)
            .await?;
            stand.gegeven = aan_hen > 0;
            stand.over = PLUIMEN_PER_DAG.saturating_sub(aantal(vandaag));
        }
        Ok(stand)
    }

    /// `giver` geeft `receiver` een pluim op `day`. De ontvanger krijgt
    /// [`PLUIM_KNOPEN`] Knopen, tot [`PLUIM_KNOPEN_PER_DAG`] pluimen per
    /// dag, met een regel [`PLUIM_REDEN`] in `transactions`. Dat het niet
    /// dezelfde speler is en dat de ontvanger bestaat, controleert de
    /// sessie.
    pub async fn geef_pluim(
        &self,
        giver: UserId,
        receiver: UserId,
        day: i64,
    ) -> Result<Gegeven, DbError> {
        let mut tx = self.write().await?;
        let gever = user_db_id(giver);
        let ontvanger = user_db_id(receiver);
        let (vandaag, aan_hen): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*), COALESCE(SUM(receiver_id = ?), 0) FROM pluimen \
             WHERE giver_id = ? AND day = ?",
        )
        .bind(ontvanger)
        .bind(gever)
        .bind(day)
        .fetch_one(&mut *tx)
        .await?;
        if aan_hen > 0 {
            return Ok(Gegeven::AlGegeven);
        }
        if vandaag >= i64::from(PLUIMEN_PER_DAG) {
            return Ok(Gegeven::OpVoorVandaag);
        }
        let now = unix_now();
        sqlx::query(
            "INSERT INTO pluimen (giver_id, receiver_id, day, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(gever)
        .bind(ontvanger)
        .bind(day)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        // Knopen tellen per UTC-dag, net als de andere beloningen.
        let (betaald,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM transactions \
             WHERE user_id = ? AND reason = ? AND created_at >= ? AND created_at < ?",
        )
        .bind(ontvanger)
        .bind(PLUIM_REDEN)
        .bind(day * DAG)
        .bind((day + 1) * DAG)
        .fetch_one(&mut *tx)
        .await?;
        let knopen = if betaald < i64::from(PLUIM_KNOPEN_PER_DAG) {
            let (voor,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
                .bind(ontvanger)
                .fetch_one(&mut *tx)
                .await?;
            let na = (voor + i64::from(PLUIM_KNOPEN)).min(i64::from(MAX_KNOPEN));
            sqlx::query("UPDATE users SET knopen = ? WHERE id = ?")
                .bind(na)
                .bind(ontvanger)
                .execute(&mut *tx)
                .await?;
            audit(&mut tx, ontvanger, na - voor, PLUIM_REDEN, None, None).await?;
            Some(aantal(na))
        } else {
            None
        };
        tx.commit().await?;
        Ok(Gegeven::Ja { knopen })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(
            name,
            &format!("{}@example.nl", name.to_lowercase()),
            "geheim-wachtwoord",
        )
        .await
        .expect("account")
        .account
        .id
    }

    #[tokio::test]
    async fn drie_pluimen_per_dag_en_een_per_speler() {
        let db = Db::memory().await.expect("database");
        let mira = account(&db, "Mira").await;
        let noor = account(&db, "Noor").await;
        let others = [
            account(&db, "Pim").await,
            account(&db, "Sem").await,
            account(&db, "Lot").await,
        ];
        let start = db.knopen(noor).await.expect("saldo");

        let gegeven = db.geef_pluim(mira, noor, 10).await.expect("pluim");
        assert_eq!(
            gegeven,
            Gegeven::Ja {
                knopen: Some(start + 1)
            }
        );
        assert_eq!(
            db.geef_pluim(mira, noor, 10).await.expect("pluim"),
            Gegeven::AlGegeven
        );
        let stand = db.pluim_stand(noor, Some(mira), 10).await.expect("stand");
        assert_eq!(
            stand,
            PluimStand {
                totaal: 1,
                gegeven: true,
                over: 2
            }
        );

        assert!(matches!(
            db.geef_pluim(mira, others[0], 10).await.expect("pluim"),
            Gegeven::Ja { .. }
        ));
        assert!(matches!(
            db.geef_pluim(mira, others[1], 10).await.expect("pluim"),
            Gegeven::Ja { .. }
        ));
        assert_eq!(
            db.geef_pluim(mira, others[2], 10).await.expect("pluim"),
            Gegeven::OpVoorVandaag
        );
        // De volgende dag mag het weer, ook aan Noor.
        assert!(matches!(
            db.geef_pluim(mira, noor, 11).await.expect("pluim"),
            Gegeven::Ja { .. }
        ));
        let stand = db.pluim_stand(noor, None, 11).await.expect("stand");
        assert_eq!(stand.totaal, 2);
        assert_eq!(stand.over, 0);
    }

    #[tokio::test]
    async fn knopen_voor_pluimen_hebben_een_daglimiet_en_een_auditregel() {
        let db = Db::memory().await.expect("database");
        let noor = account(&db, "Noor").await;
        let start = db.knopen(noor).await.expect("saldo");
        let day = crate::knopen::today();
        let extra = PLUIM_KNOPEN_PER_DAG + 2;
        for i in 0..extra {
            let gever = account(&db, &format!("Gever{i}")).await;
            db.geef_pluim(gever, noor, day).await.expect("pluim");
        }
        let stand = db.pluim_stand(noor, None, day).await.expect("stand");
        assert_eq!(stand.totaal, extra);
        assert_eq!(
            db.knopen(noor).await.expect("saldo"),
            start + PLUIM_KNOPEN_PER_DAG * PLUIM_KNOPEN
        );
        let (regels,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM transactions WHERE user_id = ? AND reason = 'pluim:gekregen'",
        )
        .bind(user_db_id(noor))
        .fetch_one(&db.pool)
        .await
        .expect("tellen");
        assert_eq!(regels, i64::from(PLUIM_KNOPEN_PER_DAG));
    }
}
