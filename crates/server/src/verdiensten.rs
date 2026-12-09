//! Wat je verdiende: het logboek van Knopen (`transactions`) opgeteld per
//! bron, voor het venster in de client. Welke reden bij welke bron hoort,
//! staat in [`Bron::van_reden`]; hier wordt alleen geteld.

use std::collections::HashMap;

use pixelplein_protocol::UserId;
use pixelplein_protocol::verdiensten::{Bron, Mutatie, RECENT, Verdienste};

use crate::db::{Db, DbError, user_db_id};

/// Seconden in een dag.
const DAG: i64 = 24 * 60 * 60;

/// Wat iemand verdiende: per bron, wat er in totaal uitging, en de laatste
/// regels van het logboek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overzicht {
    pub bronnen: Vec<Verdienste>,
    pub uitgegeven: u32,
    pub recent: Vec<Mutatie>,
}

fn knopen(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

impl Db {
    /// Wat `user` verdiende, met "vandaag" als dag `day` (dagen sinds
    /// 1970, UTC).
    pub async fn verdiensten(&self, user: UserId, day: i64) -> Result<Overzicht, DbError> {
        let id = user_db_id(user);
        // Per reden opgeteld: de database doet het tellen, de indeling in
        // bronnen gebeurt hier. Er zijn maar een handvol redenen.
        let rijen: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT reason, SUM(delta), \
                    SUM(CASE WHEN created_at >= ? AND created_at < ? THEN delta ELSE 0 END) \
             FROM transactions WHERE user_id = ? GROUP BY reason",
        )
        .bind(day * DAG)
        .bind((day + 1) * DAG)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let mut per_bron: HashMap<Bron, (i64, i64)> = HashMap::new();
        let mut uitgegeven = 0_i64;
        for (reden, totaal, vandaag) in rijen {
            match Bron::van_reden(&reden) {
                // Alleen wat erbij kwam telt als verdiend.
                Some(bron) if totaal > 0 => {
                    let som = per_bron.entry(bron).or_default();
                    som.0 += totaal;
                    som.1 += vandaag.max(0);
                }
                Some(_) => {}
                None => uitgegeven += -totaal,
            }
        }
        let bronnen = Bron::ALL
            .into_iter()
            .map(|bron| {
                let (totaal, vandaag) = per_bron.get(&bron).copied().unwrap_or_default();
                Verdienste {
                    bron,
                    vandaag: knopen(vandaag),
                    totaal: knopen(totaal),
                }
            })
            .collect();
        let recent: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT delta, reason, created_at FROM transactions \
             WHERE user_id = ? ORDER BY id DESC LIMIT ?",
        )
        .bind(id)
        .bind(i64::try_from(RECENT).unwrap_or(12))
        .fetch_all(&self.pool)
        .await?;
        Ok(Overzicht {
            bronnen,
            uitgegeven: knopen(uitgegeven),
            recent: recent
                .into_iter()
                .map(|(delta, reden, wanneer)| Mutatie {
                    delta: i32::try_from(delta).unwrap_or(0),
                    reden,
                    wanneer,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knopen::today;
    use pixelplein_protocol::markt::{DAY_BONUS, PAY, START_KNOPEN};

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{name}@example.nl"), "geheimpje")
            .await
            .expect("account")
            .account
            .id
    }

    fn van(o: &Overzicht, bron: Bron) -> Verdienste {
        *o.bronnen
            .iter()
            .find(|v| v.bron == bron)
            .expect("elke bron")
    }

    #[tokio::test]
    async fn telt_per_bron_vandaag_en_in_totaal() {
        let db = Db::memory().await.expect("db");
        let ada = account(&db, "Ada").await;
        let day = today();
        db.day_bonus(ada, day).await.expect("bonus");
        db.pay(ada, day).await.expect("loon");
        db.pay(ada, day).await.expect("loon");
        db.reward(ada, 15, "kleurvlak", day, 8).await.expect("spel");
        db.reward(ada, 10, "quiz", day, 8).await.expect("spel");
        db.reward(ada, 1, "pluim:gekregen", day, 99)
            .await
            .expect("pluim");
        db.buy(ada, "stoel", 30, 1).await.expect("koop");

        let o = db.verdiensten(ada, day).await.expect("overzicht");
        assert_eq!(o.bronnen.len(), Bron::ALL.len(), "elke bron, ook lege");
        assert_eq!(van(&o, Bron::Aanwezig).vandaag, 2 * PAY);
        assert_eq!(van(&o, Bron::Spellen).vandaag, 25);
        assert_eq!(van(&o, Bron::Pluimen).totaal, 1);
        assert_eq!(van(&o, Bron::Dagelijks).vandaag, DAY_BONUS);
        let overig = van(&o, Bron::Overig);
        assert_eq!(overig.totaal, START_KNOPEN, "het welkomstcadeau");
        assert_eq!(o.uitgegeven, 30);
        assert_eq!(o.recent[0].gekocht(), Some("stoel"), "nieuwste eerst");
        assert_eq!(o.recent[0].delta, -30);

        // Morgen staat vandaag weer op nul, het totaal blijft.
        let morgen = db.verdiensten(ada, day + 1).await.expect("overzicht");
        assert_eq!(van(&morgen, Bron::Aanwezig).vandaag, 0);
        assert_eq!(van(&morgen, Bron::Aanwezig).totaal, 2 * PAY);
    }

    #[tokio::test]
    async fn ziet_alleen_het_eigen_logboek() {
        let db = Db::memory().await.expect("db");
        let ada = account(&db, "Ada").await;
        let bob = account(&db, "Bob").await;
        let day = today();
        db.pay(bob, day).await.expect("loon");
        let o = db.verdiensten(ada, day).await.expect("overzicht");
        assert_eq!(van(&o, Bron::Aanwezig).totaal, 0);
        assert!(o.recent.iter().all(|m| m.reden == "welkom"));
    }

    #[tokio::test]
    async fn stuurt_hooguit_de_laatste_regels() {
        let db = Db::memory().await.expect("db");
        let ada = account(&db, "Ada").await;
        let day = today();
        for _ in 0..RECENT + 5 {
            db.reward(ada, 1, "beheer", day, 999).await.expect("knoop");
        }
        let o = db.verdiensten(ada, day).await.expect("overzicht");
        assert_eq!(o.recent.len(), RECENT);
    }
}
