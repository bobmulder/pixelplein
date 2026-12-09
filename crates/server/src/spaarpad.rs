//! Spaarpaden in de database: de tellers per pad, en de beloningen die al
//! gegeven zijn.
//!
//! Een stap zetten is één SQL-transactie: de teller gaat één omhoog (tot
//! het laatste niveau van zijn opdracht, verder telt niet), en elke
//! beloning waarvoor er nu genoeg punten zijn, komt erbij. De sleutel van
//! `spaarpad_beloningen` zorgt dat een beloning maar één keer komt, ook als
//! twee berichten tegelijk binnenkomen of hetzelfde account twee keer
//! ingelogd is.

use pixelplein_protocol::markt::MAX_KNOPEN;
use pixelplein_protocol::spaarpad::{Pad, PadBeloning, Prijs, Teller, TellerStand};
use pixelplein_protocol::{RugzakItem, UserId};

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::knopen::{audit, item_id};

/// Wat één stap op een pad opleverde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stap {
    /// De tellers van het pad daarna.
    pub tellers: Vec<TellerStand>,
    /// Het niveau (1 tot en met 3) dat deze stap haalde, als dat zo is.
    pub niveau: Option<usize>,
    /// De beloningen die nu kwamen, met het spul dat in de rugzak kwam.
    pub beloningen: Vec<(PadBeloning, Option<RugzakItem>)>,
    /// Het saldo, als er Knopen bij kwamen.
    pub knopen: Option<u32>,
}

impl Db {
    /// De tellers van `user` op `pad`.
    pub async fn spaarpad(&self, user: UserId, pad: Pad) -> Result<Vec<TellerStand>, DbError> {
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT teller, aantal FROM spaarpad WHERE user_id = ? AND pad = ?")
                .bind(user_db_id(user))
                .bind(pad.key())
                .fetch_all(&self.pool)
                .await?;
        Ok(standen(&rows))
    }

    /// `user` deed iets dat `teller` telt. Staat die op `pad` en was het
    /// laatste niveau nog niet gehaald, dan gaat hij één omhoog en komen
    /// de beloningen waar nu genoeg punten voor zijn. `None` als er niets
    /// veranderde.
    pub async fn pad_stap(
        &self,
        user: UserId,
        pad: Pad,
        teller: Teller,
    ) -> Result<Option<Stap>, DbError> {
        let Some(opdracht) = pad.opdracht(teller) else {
            return Ok(None);
        };
        let id = user_db_id(user);
        let key = pad.key();
        let mut tx = self.write().await?;
        let veranderd = sqlx::query(
            "INSERT INTO spaarpad (user_id, pad, teller, aantal) VALUES (?, ?, ?, 1) \
             ON CONFLICT (user_id, pad, teller) DO UPDATE SET aantal = aantal + 1 \
             WHERE aantal < ?",
        )
        .bind(id)
        .bind(&key)
        .bind(teller.key())
        .bind(i64::from(opdracht.max()))
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if !veranderd {
            return Ok(None);
        }
        let rows: Vec<(String, i64)> =
            sqlx::query_as("SELECT teller, aantal FROM spaarpad WHERE user_id = ? AND pad = ?")
                .bind(id)
                .bind(&key)
                .fetch_all(&mut *tx)
                .await?;
        let tellers = standen(&rows);
        let aantal = pixelplein_protocol::spaarpad::aantal(&tellers, teller);
        let niveau = opdracht
            .niveaus
            .iter()
            .position(|&n| n == aantal)
            .map(|i| i + 1);
        let punten = pad.punten(&tellers);
        let mut beloningen = Vec::new();
        let mut knopen_erbij = false;
        for beloning in pad.beloningen().iter().filter(|b| b.punten <= punten) {
            let nieuw = sqlx::query(
                "INSERT OR IGNORE INTO spaarpad_beloningen (user_id, pad, punten, done_at) \
                 VALUES (?, ?, ?, ?)",
            )
            .bind(id)
            .bind(&key)
            .bind(i64::from(beloning.punten))
            .bind(unix_now())
            .execute(&mut *tx)
            .await?
            .rows_affected()
                == 1;
            if !nieuw {
                continue;
            }
            let reden = format!("spaarpad:{key}:{}", beloning.punten);
            let item = match beloning.prijs {
                Prijs::Knopen(n) => {
                    sqlx::query("UPDATE users SET knopen = MIN(knopen + ?, ?) WHERE id = ?")
                        .bind(i64::from(n))
                        .bind(i64::from(MAX_KNOPEN))
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                    audit(&mut tx, id, i64::from(n), &reden, None, None).await?;
                    knopen_erbij = true;
                    None
                }
                // Een beloning komt ook in een volle rugzak: hij is
                // verdiend, en weg kan hij niet.
                Prijs::Spul(def) => {
                    let (item,): (i64,) = sqlx::query_as(
                        "INSERT INTO items (def_key, owner_id, room_id) VALUES (?, ?, NULL) \
                         RETURNING id",
                    )
                    .bind(def)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                    audit(&mut tx, id, 0, &reden, None, Some(item)).await?;
                    Some(RugzakItem {
                        id: item_id(item),
                        def: def.to_owned(),
                    })
                }
            };
            beloningen.push((*beloning, item));
        }
        let knopen = if knopen_erbij {
            let (saldo,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            Some(u32::try_from(saldo).unwrap_or(0))
        } else {
            None
        };
        tx.commit().await?;
        Ok(Some(Stap {
            tellers,
            niveau,
            beloningen,
            knopen,
        }))
    }
}

/// Tellerstanden uit rijen van de database, in de vaste volgorde van
/// [`Teller::ALL`]; onbekende tellers vallen weg.
fn standen(rows: &[(String, i64)]) -> Vec<TellerStand> {
    let mut out: Vec<TellerStand> = rows
        .iter()
        .filter_map(|(k, n)| {
            Some(TellerStand {
                teller: Teller::from_key(k)?,
                aantal: u32::try_from(*n).unwrap_or(0),
            })
        })
        .collect();
    out.sort_by_key(|t| t.teller);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::markt::START_KNOPEN;

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{name}@example.nl"), "geheimpje")
            .await
            .expect("account")
            .account
            .id
    }

    /// `n` stappen met `teller`; de laatste die iets opleverde.
    async fn stappen(db: &Db, user: UserId, pad: Pad, teller: Teller, n: u32) -> Option<Stap> {
        let mut laatste = None;
        for _ in 0..n {
            if let Some(stap) = db.pad_stap(user, pad, teller).await.expect("stap") {
                laatste = Some(stap);
            }
        }
        laatste
    }

    #[tokio::test]
    async fn niveaus_punten_en_beloningen() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Spaarder").await;
        let pad = Pad::Start;
        assert!(db.spaarpad(user, pad).await.expect("pad").is_empty());

        // Eén keer praten: niveau 1, 10 punten, nog geen beloning.
        let stap = db
            .pad_stap(user, pad, Teller::Praat)
            .await
            .expect("stap")
            .expect("telt");
        assert_eq!(stap.niveau, Some(1));
        assert!(stap.beloningen.is_empty());
        assert_eq!(stap.knopen, None);

        // Wat niet op het pad staat, telt niet.
        assert_eq!(
            db.pad_stap(user, Pad::December(2026), Teller::Markt)
                .await
                .expect("stap"),
            None
        );

        // Tien keer: niveau 2, samen 30 punten: de eerste beloning.
        let stap = stappen(&db, user, pad, Teller::Praat, 9)
            .await
            .expect("telt");
        assert_eq!(stap.niveau, Some(2));
        assert_eq!(pad.punten(&stap.tellers), 30);
        assert_eq!(stap.beloningen.len(), 1);
        assert_eq!(stap.knopen, Some(START_KNOPEN + 50));

        // Tot vijftig en niet verder.
        let stap = stappen(&db, user, pad, Teller::Praat, 40)
            .await
            .expect("telt");
        assert_eq!(stap.niveau, Some(3));
        assert_eq!(
            db.pad_stap(user, pad, Teller::Praat).await.expect("stap"),
            None,
            "voorbij het laatste niveau"
        );
        assert_eq!(
            db.spaarpad(user, pad).await.expect("pad"),
            vec![TellerStand {
                teller: Teller::Praat,
                aantal: 50
            }]
        );

        // Zwaaien tot 80 punten: de plant komt in de rugzak.
        let stap = stappen(&db, user, pad, Teller::Zwaai, 5)
            .await
            .expect("telt");
        assert_eq!(pad.punten(&stap.tellers), 90);
        let (beloning, item) = &stap.beloningen[0];
        assert_eq!(beloning.prijs, Prijs::Spul("plant"));
        let item = item.clone().expect("spul");
        assert!(db.rugzak(user).await.expect("rugzak").contains(&item));

        // Het logboek telt op tot het saldo.
        let audit = db.transactions(user).await.expect("audit");
        let som: i64 = audit.iter().map(|(d, _)| d).sum();
        assert_eq!(som, i64::from(db.knopen(user).await.expect("knopen")));
        assert!(audit.iter().any(|(_, r)| r == "spaarpad:start:80"));
    }

    #[tokio::test]
    async fn het_hele_winterpad_geeft_al_het_winterspul() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Winter").await;
        let pad = Pad::December(2026);
        for o in pad.opdrachten() {
            stappen(&db, user, pad, o.teller, o.max() + 3).await;
        }
        let tellers = db.spaarpad(user, pad).await.expect("pad");
        assert_eq!(pad.punten(&tellers), pad.max_punten());
        let rugzak: Vec<String> = db
            .rugzak(user)
            .await
            .expect("rugzak")
            .into_iter()
            .map(|i| i.def)
            .collect();
        for def in ["sneeuwvlokkleed", "sterrenlantaarn", "sneeuwbol", "ijsbeer"] {
            assert_eq!(rugzak.iter().filter(|d| *d == def).count(), 1, "{def}");
        }
        assert_eq!(
            db.knopen(user).await.expect("knopen"),
            START_KNOPEN + 25 + 50 + 100
        );
        // Volgend jaar begint het opnieuw.
        assert!(
            db.spaarpad(user, Pad::December(2027))
                .await
                .expect("pad")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn tegelijk_stappen_geeft_elke_beloning_een_keer() {
        let path =
            std::env::temp_dir().join(format!("pixelplein-spaarpad-{}.db", std::process::id()));
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let db = Db::open(&format!("sqlite://{}", path.display()))
            .await
            .expect("db");
        let user = account(&db, "Druk").await;
        let tasks: Vec<_> = (0..60)
            .map(|_| {
                let db = db.clone();
                tokio::spawn(async move { db.pad_stap(user, Pad::Start, Teller::Praat).await })
            })
            .collect();
        let mut beloningen = 0;
        for task in tasks {
            if let Some(stap) = task.await.expect("task").expect("db") {
                beloningen += stap.beloningen.len();
            }
        }
        assert_eq!(beloningen, 1, "alleen de 50 Knopen bij 30 punten");
        assert_eq!(
            db.spaarpad(user, Pad::Start).await.expect("pad")[0].aantal,
            50
        );
        assert_eq!(db.knopen(user).await.expect("knopen"), START_KNOPEN + 50);
        db.close().await;
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
