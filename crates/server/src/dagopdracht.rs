//! Dagopdrachten in de database: welke opdracht van vandaag al gehaald is,
//! en de Knopen die erbij horen.
//!
//! Een opdracht halen is één SQL-transactie: de regel in `dagopdrachten`,
//! de Knopen en hun regel in `transactions`. De sleutel van de tabel zorgt
//! dat dezelfde opdracht op dezelfde dag maar één keer betaalt, ook als
//! twee berichten tegelijk binnenkomen.

use pixelplein_protocol::UserId;
use pixelplein_protocol::dagopdracht::{
    ALLES_KLAAR, BELONING, Dagopdracht, OpdrachtKind, PER_DAG, van_vandaag,
};
use pixelplein_protocol::markt::MAX_KNOPEN;

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::knopen::audit;

/// Een opdracht die net gehaald is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gehaald {
    /// Het saldo daarna.
    pub knopen: u32,
    /// Knopen voor de opdracht zelf.
    pub beloning: u32,
    /// Knopen extra omdat het de laatste van vandaag was; anders 0.
    pub alles: u32,
}

impl Db {
    /// De opdrachten van `user` op `day`, met wat al gehaald is.
    pub async fn dagopdrachten(&self, user: UserId, day: i64) -> Result<Vec<Dagopdracht>, DbError> {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT kind FROM dagopdrachten WHERE user_id = ? AND day = ?")
                .bind(user_db_id(user))
                .bind(day)
                .fetch_all(&self.pool)
                .await?;
        let done: Vec<OpdrachtKind> = rows
            .iter()
            .filter_map(|(k,)| OpdrachtKind::from_key(k))
            .collect();
        Ok(van_vandaag(user, day)
            .into_iter()
            .map(|kind| Dagopdracht {
                kind,
                done: done.contains(&kind),
            })
            .collect())
    }

    /// `user` deed `kind` op `day`. Hoort die bij de opdrachten van die dag
    /// en was hij nog niet gehaald, dan komen de Knopen erbij. `None` als
    /// er niets te halen viel.
    pub async fn haal_dagopdracht(
        &self,
        user: UserId,
        day: i64,
        kind: OpdrachtKind,
    ) -> Result<Option<Gehaald>, DbError> {
        if !van_vandaag(user, day).contains(&kind) {
            return Ok(None);
        }
        let mut tx = self.write().await?;
        let id = user_db_id(user);
        let nieuw = sqlx::query(
            "INSERT OR IGNORE INTO dagopdrachten (user_id, day, kind, done_at) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(day)
        .bind(kind.key())
        .bind(unix_now())
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if !nieuw {
            return Ok(None);
        }
        let (gehaald,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM dagopdrachten WHERE user_id = ? AND day = ?")
                .bind(id)
                .bind(day)
                .fetch_one(&mut *tx)
                .await?;
        let alles = if usize::try_from(gehaald).unwrap_or(0) == PER_DAG {
            ALLES_KLAAR
        } else {
            0
        };
        sqlx::query("UPDATE users SET knopen = MIN(knopen + ?, ?) WHERE id = ?")
            .bind(i64::from(BELONING + alles))
            .bind(i64::from(MAX_KNOPEN))
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let reden = format!("dagopdracht:{}", kind.key());
        audit(&mut tx, id, i64::from(BELONING), &reden, None, None).await?;
        if alles > 0 {
            audit(
                &mut tx,
                id,
                i64::from(alles),
                "dagopdrachten:alle",
                None,
                None,
            )
            .await?;
        }
        let (saldo,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(Gehaald {
            knopen: u32::try_from(saldo).unwrap_or(0),
            beloning: BELONING,
            alles,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knopen::today;
    use pixelplein_protocol::markt::START_KNOPEN;

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{name}@example.nl"), "geheimpje")
            .await
            .expect("account")
            .account
            .id
    }

    #[tokio::test]
    async fn elke_opdracht_betaalt_een_keer_en_alle_drie_geven_extra() {
        let db = Db::memory().await.expect("db");
        let user = account(&db, "Doener").await;
        let day = today();
        let vandaag = van_vandaag(user, day);
        let lijst = db.dagopdrachten(user, day).await.expect("lijst");
        assert_eq!(lijst.iter().map(|o| o.kind).collect::<Vec<_>>(), vandaag);
        assert!(lijst.iter().all(|o| !o.done));

        let anders = OpdrachtKind::ALL
            .into_iter()
            .find(|k| !vandaag.contains(k))
            .expect("er zijn er meer dan drie");
        assert_eq!(
            db.haal_dagopdracht(user, day, anders).await.expect("haal"),
            None,
            "niet van vandaag"
        );

        let eerste = db
            .haal_dagopdracht(user, day, vandaag[0])
            .await
            .expect("haal");
        assert_eq!(
            eerste,
            Some(Gehaald {
                knopen: START_KNOPEN + BELONING,
                beloning: BELONING,
                alles: 0
            })
        );
        assert_eq!(
            db.haal_dagopdracht(user, day, vandaag[0])
                .await
                .expect("haal"),
            None,
            "een keer per dag"
        );
        db.haal_dagopdracht(user, day, vandaag[1])
            .await
            .expect("haal")
            .expect("tweede");
        let laatste = db
            .haal_dagopdracht(user, day, vandaag[2])
            .await
            .expect("haal")
            .expect("derde");
        assert_eq!(laatste.alles, ALLES_KLAAR);
        assert_eq!(laatste.knopen, START_KNOPEN + 3 * BELONING + ALLES_KLAAR);
        assert!(
            db.dagopdrachten(user, day)
                .await
                .expect("lijst")
                .iter()
                .all(|o| o.done)
        );

        // Het logboek telt op tot het saldo.
        let audit = db.transactions(user).await.expect("audit");
        let som: i64 = audit.iter().map(|(d, _)| d).sum();
        assert_eq!(som, i64::from(laatste.knopen));
        assert!(audit.iter().any(|(_, r)| r == "dagopdrachten:alle"));

        // Morgen begint het opnieuw.
        let morgen = van_vandaag(user, day + 1)[0];
        assert!(
            db.haal_dagopdracht(user, day + 1, morgen)
                .await
                .expect("haal")
                .is_some()
        );
    }

    #[tokio::test]
    async fn tegelijk_halen_betaalt_een_keer() {
        let path =
            std::env::temp_dir().join(format!("pixelplein-dagopdracht-{}.db", std::process::id()));
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let db = Db::open(&format!("sqlite://{}", path.display()))
            .await
            .expect("db");
        let user = account(&db, "Haastig").await;
        let day = today();
        let kind = van_vandaag(user, day)[0];
        let tasks: Vec<_> = (0..20)
            .map(|_| {
                let db = db.clone();
                tokio::spawn(async move { db.haal_dagopdracht(user, day, kind).await })
            })
            .collect();
        let mut betaald = 0;
        for task in tasks {
            if task.await.expect("task").expect("db").is_some() {
                betaald += 1;
            }
        }
        assert_eq!(betaald, 1);
        assert_eq!(
            db.knopen(user).await.expect("knopen"),
            START_KNOPEN + BELONING
        );
        db.close().await;
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
