//! Feature flags op de server (zie [`pixelplein_protocol::flags`]).
//!
//! [`Flags`] houdt de stand van elke flag in het geheugen, zodat een
//! controle niets kost, en bewaart elke wijziging in de tabel `flags`.
//! Wie een wijziging moet horen (elke sessie, voor de client), abonneert
//! zich met [`Flags::subscribe`]. Eens per [`HERLAAD`] leest de server de
//! tabel opnieuw, zodat ook `pixelplein-server flag` vanaf de
//! opdrachtregel doorkomt zonder herstart.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use pixelplein_protocol::flags::{FlagInfo, FlagsLijst};
use pixelplein_protocol::{ActieveFlags, Flag, FlagStand, UserInfo};
use tokio::sync::watch;

use crate::db::{Db, DbError, unix_now};
use crate::moderatie::LogEntry;

/// Hoe vaak de server de tabel `flags` opnieuw leest.
pub const HERLAAD: Duration = Duration::from_secs(15);

/// Een flag die iemand zette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gezet {
    pub stand: FlagStand,
    /// Op naam; leeg vanaf de opdrachtregel.
    pub door: String,
    pub op: i64,
}

/// De stand van alle flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Standen {
    gezet: BTreeMap<Flag, Gezet>,
}

impl Standen {
    pub fn stand(&self, flag: Flag) -> FlagStand {
        self.gezet
            .get(&flag)
            .map_or_else(|| flag.standaard(), |g| g.stand)
    }

    /// Of `flag` aan staat voor een speler, of een beheerder.
    pub fn aan(&self, flag: Flag, admin: bool) -> bool {
        self.stand(flag).aan_voor(admin)
    }

    /// Of `flag` voor iedereen aan staat: voor wat de hele plek raakt.
    pub fn voor_iedereen(&self, flag: Flag) -> bool {
        self.stand(flag) == FlagStand::Aan
    }

    /// De flags die aan staan voor een speler, of een beheerder.
    pub fn actief(&self, admin: bool) -> ActieveFlags {
        let aan: Vec<&str> = Flag::ALLE
            .into_iter()
            .filter(|&f| self.aan(f, admin))
            .map(Flag::key)
            .collect();
        ActieveFlags::uit_keys(&aan)
    }

    /// Alle flags zoals het beheerpaneel ze toont.
    pub fn lijst(&self) -> FlagsLijst {
        let flags = Flag::ALLE
            .into_iter()
            .map(|flag| {
                let gezet = self.gezet.get(&flag);
                FlagInfo {
                    flag: flag.key().to_owned(),
                    naam: flag.naam().to_owned(),
                    omschrijving: flag.omschrijving().to_owned(),
                    stand: self.stand(flag),
                    standaard: flag.standaard(),
                    door: gezet.map(|g| g.door.clone()).filter(|d| !d.is_empty()),
                    op: gezet.map(|g| g.op),
                }
            })
            .collect();
        FlagsLijst { flags }
    }
}

/// De flags van een server. Klonen deelt dezelfde standen.
#[derive(Debug, Clone)]
pub struct Flags {
    tx: Arc<watch::Sender<Standen>>,
}

impl Default for Flags {
    /// Elke flag op zijn standaard.
    fn default() -> Self {
        Self {
            tx: Arc::new(watch::Sender::new(Standen::default())),
        }
    }
}

impl Flags {
    /// De standen van nu.
    pub fn standen(&self) -> Standen {
        self.tx.borrow().clone()
    }

    pub fn stand(&self, flag: Flag) -> FlagStand {
        self.tx.borrow().stand(flag)
    }

    /// Of `flag` aan staat voor een speler, of een beheerder.
    pub fn aan(&self, flag: Flag, admin: bool) -> bool {
        self.tx.borrow().aan(flag, admin)
    }

    /// Of `flag` voor iedereen aan staat.
    pub fn voor_iedereen(&self, flag: Flag) -> bool {
        self.tx.borrow().voor_iedereen(flag)
    }

    /// Hoort elke wijziging.
    pub fn subscribe(&self) -> watch::Receiver<Standen> {
        self.tx.subscribe()
    }

    /// Leest de standen uit de database; wie meeluistert, hoort het alleen
    /// als er iets veranderde.
    pub async fn laad(&self, db: &Db) -> Result<(), DbError> {
        let standen = db.flags().await?;
        self.tx.send_if_modified(|oud| {
            if *oud == standen {
                false
            } else {
                *oud = standen;
                true
            }
        });
        Ok(())
    }

    /// Zet `flag` op `stand`, bewaart het, schrijft het in het
    /// moderatielogboek en vertelt het iedereen online. `door` is de
    /// beheerder; `None` vanaf de opdrachtregel.
    pub async fn zet(
        &self,
        db: &Db,
        flag: Flag,
        stand: FlagStand,
        door: Option<&UserInfo>,
    ) -> Result<(), DbError> {
        let naam = door.map_or("", |u| u.name.as_str());
        let op = unix_now();
        db.set_flag(flag, stand, naam, op).await?;
        db.log_moderation(&LogEntry {
            target_name: flag.key().to_owned(),
            action: match stand {
                FlagStand::Aan => "flag_aan",
                FlagStand::Uit => "flag_uit",
                FlagStand::Beheerders => "flag_beheerders",
            },
            by: door.map(|u| (u.id, u.name.clone())),
            ..LogEntry::default()
        })
        .await;
        tracing::info!(%flag, stand = stand.key(), door = naam, "flag gezet");
        self.tx.send_modify(|standen| {
            standen.gezet.insert(
                flag,
                Gezet {
                    stand,
                    door: naam.to_owned(),
                    op,
                },
            );
        });
        Ok(())
    }

    /// Leest de tabel eens per [`HERLAAD`] opnieuw, zolang de server
    /// draait.
    pub fn herlaad_vanzelf(&self, db: Db) {
        let flags = self.clone();
        tokio::spawn(async move {
            let mut klok = tokio::time::interval(HERLAAD);
            klok.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                klok.tick().await;
                if let Err(err) = flags.laad(&db).await {
                    tracing::warn!(%err, "flags opnieuw lezen mislukt");
                }
            }
        });
    }
}

impl Db {
    /// De standen in de tabel `flags`; onbekende namen en standen vallen
    /// weg.
    pub async fn flags(&self) -> Result<Standen, DbError> {
        let rows: Vec<(String, String, String, i64)> =
            sqlx::query_as("SELECT name, stand, set_by, set_at FROM flags")
                .fetch_all(&self.pool)
                .await?;
        let gezet = rows
            .into_iter()
            .filter_map(|(name, stand, door, op)| {
                let flag = Flag::uit_key(&name)?;
                let stand = FlagStand::uit_key(&stand)?;
                Some((flag, Gezet { stand, door, op }))
            })
            .collect();
        Ok(Standen { gezet })
    }

    /// Bewaart de stand van `flag`.
    pub async fn set_flag(
        &self,
        flag: Flag,
        stand: FlagStand,
        door: &str,
        op: i64,
    ) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO flags (name, stand, set_by, set_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT(name) DO UPDATE SET stand = excluded.stand, \
             set_by = excluded.set_by, set_at = excluded.set_at",
        )
        .bind(flag.key())
        .bind(stand.key())
        .bind(door)
        .bind(op)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::UserId;

    #[tokio::test]
    async fn zetten_bewaart_en_vertelt_het_door() {
        let db = Db::memory().await.expect("test");
        let flags = Flags::default();
        flags.laad(&db).await.expect("test");
        assert!(flags.aan(Flag::Gastenboek, false));
        let mut rx = flags.subscribe();
        let bob = UserInfo {
            id: UserId(1),
            name: "Bob".into(),
        };
        flags
            .zet(&db, Flag::Gastenboek, FlagStand::Beheerders, Some(&bob))
            .await
            .expect("test");
        assert!(rx.has_changed().expect("test"));
        assert!(!flags.aan(Flag::Gastenboek, false));
        assert!(flags.aan(Flag::Gastenboek, true));
        assert!(!flags.voor_iedereen(Flag::Gastenboek));

        // Een tweede server leest het uit de database.
        let ander = Flags::default();
        ander.laad(&db).await.expect("test");
        assert_eq!(ander.stand(Flag::Gastenboek), FlagStand::Beheerders);
        let info = &ander.standen().lijst().flags;
        let gastenboek = info.iter().find(|f| f.flag == "gastenboek").expect("test");
        assert_eq!(gastenboek.door.as_deref(), Some("Bob"));
        assert_eq!(info.len(), Flag::ALLE.len());

        // Opnieuw lezen zonder wijziging stoort niemand.
        rx.mark_unchanged();
        flags.laad(&db).await.expect("test");
        assert!(!rx.has_changed().expect("test"));
    }

    #[tokio::test]
    async fn onbekende_flags_in_de_database_vallen_weg() {
        let db = Db::memory().await.expect("test");
        sqlx::query("INSERT INTO flags (name, stand, set_at) VALUES ('weg', 'uit', 0), ('markt', 'raar', 0)")
            .execute(&db.pool)
            .await
            .expect("test");
        let flags = Flags::default();
        flags.laad(&db).await.expect("test");
        assert_eq!(flags.standen(), Standen::default());
    }

    #[test]
    fn actief_volgt_de_stand() {
        let mut standen = Standen::default();
        standen.gezet.insert(
            Flag::Markt,
            Gezet {
                stand: FlagStand::Uit,
                door: String::new(),
                op: 0,
            },
        );
        assert!(!standen.actief(true).aan(Flag::Markt));
        assert!(standen.actief(false).aan(Flag::Ruilen));
    }
}
