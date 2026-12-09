//! Huisdieren in de database, en hoe het met een dier gaat: honger,
//! energie en ervaring. Een dier gaat nooit dood: met honger of zonder
//! energie luistert het alleen niet meer.

use pixelplein_protocol::dier::niveau as niveau_van;
use pixelplein_protocol::dier::{
    Commando, DierLook, GEEN_HONGER, Huisdier, MAX_DIEREN, MAX_DIEREN_IN_PLEK, Soort, TE_WEINIG,
    Voer,
};
use pixelplein_protocol::{RoomId, TilePos, UserId};
use sqlx::FromRow;

use crate::db::{Db, DbError, user_db_id};
use crate::knopen::audit;

/// Na zoveel seconden zonder eten is een dier één punt minder vol: van
/// vol naar honger in ruim acht uur.
pub const HONGER_PER: i64 = 300;
/// Na zoveel seconden heeft een dier één punt energie terug.
pub const RUST_PER: i64 = 60;
/// Zo vaak (van de honderd) doet een dier wat het al kan.
pub const KANS_GELEERD: u8 = 95;
/// Zo vaak doet het een commando dat het nog leert.
pub const KANS_LEREN: u8 = 30;

/// Hoe het met een dier gaat, zoals het bewaard wordt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toestand {
    pub ervaring: u32,
    /// Wanneer het voor het laatst gevoerd werd, in seconden sinds 1970.
    pub gevoerd: i64,
    /// De energie op tijdstip `energie_at`.
    pub energie: u8,
    pub energie_at: i64,
}

/// Wat een dier met een commando doet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gehoor {
    /// Het luistert.
    Doet,
    /// Het luistert deze keer niet.
    Weigert,
    Honger,
    Moe,
}

impl Toestand {
    /// Een nieuw dier op tijdstip `now`: vol en fit.
    pub fn nieuw(now: i64) -> Self {
        Self {
            ervaring: 0,
            gevoerd: now,
            energie: 100,
            energie_at: now,
        }
    }

    /// Hoe vol het is op tijdstip `now`, van 0 tot 100.
    pub fn vol(&self, now: i64) -> u8 {
        let weg = (now - self.gevoerd).max(0) / HONGER_PER;
        u8::try_from((100 - weg).clamp(0, 100)).unwrap_or(0)
    }

    /// De energie op tijdstip `now`, van 0 tot 100.
    pub fn energie(&self, now: i64) -> u8 {
        let erbij = (now - self.energie_at).max(0) / RUST_PER;
        u8::try_from((i64::from(self.energie) + erbij).clamp(0, 100)).unwrap_or(100)
    }

    pub fn niveau(&self) -> u8 {
        niveau_van(self.ervaring)
    }

    /// Gebruikt `n` energie op tijdstip `now`. Wat er al aan rust
    /// opgebouwd was voor het volgende punt, blijft staan.
    pub fn verbruik(&mut self, now: i64, n: u8) {
        let nu = self.energie(now);
        let rest = if nu < 100 {
            (now - self.energie_at).max(0) % RUST_PER
        } else {
            0
        };
        self.energie = nu.saturating_sub(n);
        self.energie_at = now - rest;
    }

    /// Of het eten wil: niet als het nog bijna vol is.
    pub fn wil_eten(&self, now: i64) -> bool {
        self.vol(now) <= GEEN_HONGER
    }

    /// Voert het dier op tijdstip `now`: daarna is het helemaal vol.
    pub fn voer(&mut self, now: i64) {
        self.gevoerd = now;
    }

    /// Geeft het dier op tijdstip `now` een portie `voer`: de buik loopt
    /// zoveel procent voller (tot vol) en het krijgt de ervaring erbij.
    pub fn eet(&mut self, now: i64, voer: Voer) {
        let vol = (i64::from(self.vol(now)) + i64::from(voer.vult())).min(100);
        self.gevoerd = now - (100 - vol) * HONGER_PER;
        self.ervaring = self.ervaring.saturating_add(voer.ervaring());
    }

    /// Of het `voer` wil: brokjes alleen met honger, een lekkernij zolang
    /// het niet helemaal vol is.
    pub fn wil(&self, now: i64, voer: Voer) -> bool {
        match voer {
            Voer::Brokjes => self.wil_eten(now),
            Voer::Lekkernij => self.vol(now) < 100,
        }
    }

    /// Of het dier `commando` uitvoert op tijdstip `now`, met `worp` een
    /// willekeurig getal onder de 100. Luistert het, dan kost dat energie
    /// en levert het ervaring op.
    pub fn hoor(&mut self, commando: Commando, now: i64, worp: u8) -> Gehoor {
        // Komen, blijven en slapen gaan altijd, ook met honger of moe.
        let altijd = matches!(commando, Commando::Kom | Commando::Blijf | Commando::Slaap);
        if !altijd && self.vol(now) < TE_WEINIG {
            return Gehoor::Honger;
        }
        if !altijd && self.energie(now) < TE_WEINIG.max(commando.energie()) {
            return Gehoor::Moe;
        }
        let kans = if self.niveau() >= commando.niveau() {
            KANS_GELEERD
        } else {
            KANS_LEREN
        };
        if worp >= kans {
            return Gehoor::Weigert;
        }
        self.verbruik(now, commando.energie());
        self.ervaring = self.ervaring.saturating_add(1);
        Gehoor::Doet
    }
}

/// Een dier uit de database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DierRij {
    pub id: u64,
    pub baas: UserId,
    pub naam: String,
    pub look: DierLook,
    pub toestand: Toestand,
    pub mee: bool,
    /// De plek waar het woont, met naam en de tegel waar het thuis is.
    pub plek: Option<Thuis>,
}

/// Waar een dier woont: een plek van zijn baas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thuis {
    pub plek: RoomId,
    pub naam: String,
    pub pos: TilePos,
}

impl DierRij {
    /// Het dier zoals de baas het ziet, op tijdstip `now`.
    pub fn huisdier(&self, now: i64) -> Huisdier {
        Huisdier {
            id: self.id,
            naam: self.naam.clone(),
            look: self.look,
            ervaring: self.toestand.ervaring,
            vol: self.toestand.vol(now),
            energie: self.toestand.energie(now),
            mee: self.mee,
            plek: self.plek.as_ref().map(|t| t.plek),
            plek_naam: self.plek.as_ref().map(|t| t.naam.clone()),
        }
    }
}

#[derive(FromRow)]
struct Rij {
    id: i64,
    owner_id: i64,
    soort: String,
    kleur: i64,
    ras: i64,
    naam: String,
    ervaring: i64,
    gevoerd: i64,
    energie: i64,
    energie_at: i64,
    mee: i64,
    plek: Option<i64>,
    plek_naam: Option<String>,
    plek_x: i64,
    plek_y: i64,
}

fn soort_uit(text: &str) -> Soort {
    match text {
        "kat" => Soort::Kat,
        "konijn" => Soort::Konijn,
        "paard" => Soort::Paard,
        _ => Soort::Hond,
    }
}

fn soort_naam(soort: Soort) -> &'static str {
    match soort {
        Soort::Hond => "hond",
        Soort::Kat => "kat",
        Soort::Konijn => "konijn",
        Soort::Paard => "paard",
    }
}

impl From<Rij> for DierRij {
    fn from(r: Rij) -> Self {
        Self {
            id: u64::try_from(r.id).unwrap_or(0),
            baas: crate::db::user_id(r.owner_id),
            naam: r.naam,
            look: DierLook {
                soort: soort_uit(&r.soort),
                kleur: u8::try_from(r.kleur).unwrap_or(0),
                ras: u8::try_from(r.ras).unwrap_or(0),
            },
            toestand: Toestand {
                ervaring: u32::try_from(r.ervaring).unwrap_or(0),
                gevoerd: r.gevoerd,
                energie: u8::try_from(r.energie.clamp(0, 100)).unwrap_or(100),
                energie_at: r.energie_at,
            },
            mee: r.mee != 0,
            plek: r.plek.map(|plek| Thuis {
                plek: RoomId(u64::try_from(plek).unwrap_or(0)),
                naam: r.plek_naam.unwrap_or_default(),
                pos: TilePos::new(
                    i16::try_from(r.plek_x).unwrap_or(0),
                    i16::try_from(r.plek_y).unwrap_or(0),
                ),
            }),
        }
    }
}

/// Waarom een dier neerzetten niet lukte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZetDierFout {
    NietVanJou,
    PlekVol,
}

/// Waarom een dier kopen niet lukte.
#[derive(Debug)]
pub enum KoopDierFout {
    NietGenoegKnopen,
    TeVeel,
    /// De aankoopsleutel was al voor iets anders dan een dier gebruikt.
    SleutelGebruikt,
    Db(DbError),
}

impl From<sqlx::Error> for KoopDierFout {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err.into())
    }
}

fn dier_db_id(id: u64) -> i64 {
    i64::try_from(id).unwrap_or(-1)
}

impl Db {
    /// De dieren van `baas`, oudste eerst.
    pub async fn dieren(&self, baas: UserId) -> Result<Vec<DierRij>, DbError> {
        let rows: Vec<Rij> = sqlx::query_as(
            "SELECT h.id, h.owner_id, h.soort, h.kleur, h.ras, h.naam, h.ervaring, h.gevoerd, h.energie, \
             h.energie_at, h.mee, h.plek, r.name AS plek_naam, h.plek_x, h.plek_y \
             FROM huisdieren h LEFT JOIN rooms r ON r.id = h.plek WHERE h.owner_id = ? ORDER BY h.id",
        )
        .bind(user_db_id(baas))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(DierRij::from).collect())
    }

    /// Het dier dat met `baas` meegaat, als dat er is.
    pub async fn dier_mee(&self, baas: UserId) -> Result<Option<DierRij>, DbError> {
        let row: Option<Rij> = sqlx::query_as(
            "SELECT h.id, h.owner_id, h.soort, h.kleur, h.ras, h.naam, h.ervaring, h.gevoerd, h.energie, \
             h.energie_at, h.mee, h.plek, r.name AS plek_naam, h.plek_x, h.plek_y \
             FROM huisdieren h LEFT JOIN rooms r ON r.id = h.plek WHERE h.owner_id = ? AND h.mee = 1 ORDER BY h.id LIMIT 1",
        )
        .bind(user_db_id(baas))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(DierRij::from))
    }

    /// Koopt een dier voor `baas` op tijdstip `now`, als `key` nog niet
    /// gebruikt is; met dezelfde `key` komt hetzelfde dier terug zonder dat
    /// er opnieuw betaald wordt. Geeft het dier en het saldo daarna.
    pub async fn buy_dier(
        &self,
        baas: UserId,
        look: DierLook,
        naam: &str,
        key: u32,
        now: i64,
    ) -> Result<(DierRij, u32), KoopDierFout> {
        let mut tx = self.write().await?;
        let id = user_db_id(baas);
        let before: Option<(String, Option<i64>)> = sqlx::query_as(
            "SELECT reason, item_id FROM transactions WHERE user_id = ? AND purchase_key = ?",
        )
        .bind(id)
        .bind(i64::from(key))
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((reason, dier)) = before {
            let rij: Option<Rij> = sqlx::query_as(
                "SELECT h.id, h.owner_id, h.soort, h.kleur, h.ras, h.naam, h.ervaring, h.gevoerd, h.energie, \
                 h.energie_at, h.mee, h.plek, r.name AS plek_naam, h.plek_x, h.plek_y \
                 FROM huisdieren h LEFT JOIN rooms r ON r.id = h.plek WHERE h.id = ? AND h.owner_id = ?",
            )
            .bind(dier.unwrap_or(-1))
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            let (knopen,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            tx.commit().await?;
            return match rij {
                Some(rij) if reason.starts_with("huisdier:") => {
                    Ok((rij.into(), u32::try_from(knopen).unwrap_or(0)))
                }
                // De sleutel was al voor iets anders gebruikt.
                _ => Err(KoopDierFout::SleutelGebruikt),
            };
        }
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM huisdieren WHERE owner_id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_DIEREN {
            return Err(KoopDierFout::TeVeel);
        }
        let prijs = i64::from(look.soort.prijs());
        let paid = sqlx::query("UPDATE users SET knopen = knopen - ? WHERE id = ? AND knopen >= ?")
            .bind(prijs)
            .bind(id)
            .bind(prijs)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
        if !paid {
            return Err(KoopDierFout::NietGenoegKnopen);
        }
        let row: Rij = sqlx::query_as(
            "INSERT INTO huisdieren (owner_id, soort, kleur, ras, naam, gevoerd, energie, \
             energie_at, gekocht) VALUES (?, ?, ?, ?, ?, ?, 100, ?, ?) RETURNING id, owner_id, \
             soort, kleur, ras, naam, ervaring, gevoerd, energie, energie_at, mee, plek, NULL AS plek_naam, plek_x, \
             plek_y",
        )
        .bind(id)
        .bind(soort_naam(look.soort))
        .bind(i64::from(look.kleur))
        .bind(i64::from(look.ras))
        .bind(naam)
        .bind(now)
        .bind(now)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        crate::voer::geef_voer(
            &mut tx,
            id,
            pixelplein_protocol::dier::Voer::Brokjes,
            pixelplein_protocol::dier::START_VOER,
        )
        .await?;
        audit(
            &mut tx,
            id,
            -prijs,
            &format!("huisdier:{}", soort_naam(look.soort)),
            Some(key),
            Some(row.id),
        )
        .await?;
        let (knopen,): (i64,) = sqlx::query_as("SELECT knopen FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok((row.into(), u32::try_from(knopen).unwrap_or(0)))
    }

    /// Laat dier `dier` met `baas` meegaan, en de rest thuis; `None` laat
    /// ze allemaal thuis. Woonde het dier in een plek, dan woont het daar
    /// niet meer. `None` als `baas` zo'n dier niet heeft, anders de plek
    /// waar het woonde.
    pub async fn neem_dier_mee(
        &self,
        baas: UserId,
        dier: Option<u64>,
    ) -> Result<Option<Option<RoomId>>, DbError> {
        let mut tx = self.write().await?;
        let id = user_db_id(baas);
        let mut woonde = None;
        if let Some(dier) = dier {
            let rij: Option<(Option<i64>,)> =
                sqlx::query_as("SELECT plek FROM huisdieren WHERE id = ? AND owner_id = ?")
                    .bind(dier_db_id(dier))
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            let Some((plek,)) = rij else {
                return Ok(None);
            };
            woonde = plek.and_then(|p| u64::try_from(p).ok()).map(RoomId);
        }
        let dier = dier.map_or(-1, dier_db_id);
        sqlx::query(
            "UPDATE huisdieren SET mee = (id = ?), \
             plek = CASE WHEN id = ? THEN NULL ELSE plek END WHERE owner_id = ?",
        )
        .bind(dier)
        .bind(dier)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(woonde))
    }

    /// Dier `dier` van `baas` gaat wonen in plek `plek`, op tegel `pos`, en
    /// gaat niet meer mee. Geeft het dier en de plek waar het eerst woonde.
    pub async fn zet_dier_neer(
        &self,
        baas: UserId,
        dier: u64,
        plek: RoomId,
        pos: TilePos,
    ) -> Result<Result<(DierRij, Option<RoomId>), ZetDierFout>, DbError> {
        let mut tx = self.write().await?;
        let id = user_db_id(baas);
        let plek_id = i64::try_from(plek.0).unwrap_or(-1);
        let rij: Option<(Option<i64>,)> =
            sqlx::query_as("SELECT plek FROM huisdieren WHERE id = ? AND owner_id = ?")
                .bind(dier_db_id(dier))
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some((woonde,)) = rij else {
            return Ok(Err(ZetDierFout::NietVanJou));
        };
        let (aantal,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM huisdieren WHERE plek = ? AND id != ?")
                .bind(plek_id)
                .bind(dier_db_id(dier))
                .fetch_one(&mut *tx)
                .await?;
        if usize::try_from(aantal).unwrap_or(usize::MAX) >= MAX_DIEREN_IN_PLEK {
            return Ok(Err(ZetDierFout::PlekVol));
        }
        sqlx::query("UPDATE huisdieren SET mee = 0, plek = ?, plek_x = ?, plek_y = ? WHERE id = ?")
            .bind(plek_id)
            .bind(i64::from(pos.x))
            .bind(i64::from(pos.y))
            .bind(dier_db_id(dier))
            .execute(&mut *tx)
            .await?;
        let rij: Rij = sqlx::query_as(
            "SELECT h.id, h.owner_id, h.soort, h.kleur, h.ras, h.naam, h.ervaring, h.gevoerd, h.energie, \
            h.energie_at, h.mee, h.plek, r.name AS plek_naam, h.plek_x, h.plek_y \
            FROM huisdieren h LEFT JOIN rooms r ON r.id = h.plek WHERE h.id = ?",
        )
        .bind(dier_db_id(dier))
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let woonde = woonde.and_then(|p| u64::try_from(p).ok()).map(RoomId);
        Ok(Ok((rij.into(), woonde.filter(|&w| w != plek))))
    }

    /// De dieren die in plek `plek` wonen, met de naam van hun baas.
    pub async fn dieren_in_plek(&self, plek: RoomId) -> Result<Vec<(DierRij, String)>, DbError> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT h.id, u.name FROM huisdieren h JOIN users u ON u.id = h.owner_id \
             WHERE h.plek = ? ORDER BY h.id",
        )
        .bind(i64::try_from(plek.0).unwrap_or(-1))
        .fetch_all(&self.pool)
        .await?;
        let mut dieren = Vec::new();
        for (id, baas_naam) in rows {
            let rij: Option<Rij> = sqlx::query_as(
                "SELECT h.id, h.owner_id, h.soort, h.kleur, h.ras, h.naam, h.ervaring, h.gevoerd, h.energie, \
                 h.energie_at, h.mee, h.plek, r.name AS plek_naam, h.plek_x, h.plek_y \
                 FROM huisdieren h LEFT JOIN rooms r ON r.id = h.plek WHERE h.id = ?",
            )
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
            if let Some(rij) = rij {
                dieren.push((rij.into(), baas_naam));
            }
        }
        Ok(dieren)
    }

    /// Bewaart hoe het met dier `dier` gaat.
    pub async fn bewaar_dier(&self, dier: u64, toestand: &Toestand) -> Result<(), DbError> {
        sqlx::query(
            "UPDATE huisdieren SET ervaring = ?, gevoerd = ?, energie = ?, energie_at = ? \
             WHERE id = ?",
        )
        .bind(i64::from(toestand.ervaring))
        .bind(toestand.gevoerd)
        .bind(i64::from(toestand.energie))
        .bind(toestand.energie_at)
        .bind(dier_db_id(dier))
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honger_en_energie_lopen_met_de_tijd() {
        let mut t = Toestand::nieuw(1_000);
        assert_eq!(t.vol(1_000), 100);
        assert_eq!(t.vol(1_000 + HONGER_PER * 30), 70);
        assert_eq!(t.vol(1_000 + HONGER_PER * 500), 0);
        assert!(!t.wil_eten(1_000));
        assert!(t.wil_eten(1_000 + HONGER_PER * 20));
        t.voer(1_000 + HONGER_PER * 50);
        assert_eq!(t.vol(1_000 + HONGER_PER * 50), 100);

        t.verbruik(2_000, 30);
        assert_eq!(t.energie(2_000), 70);
        assert_eq!(t.energie(2_000 + RUST_PER * 10), 80);
        assert_eq!(t.energie(2_000 + RUST_PER * 1_000), 100);
        // Een halve minuut rust gaat niet verloren bij het volgende
        // commando.
        t.verbruik(2_000 + RUST_PER / 2, 0);
        assert_eq!(t.energie(2_000 + RUST_PER), 71);
    }

    #[test]
    fn een_dier_luistert_naar_wat_het_kan() {
        let mut t = Toestand::nieuw(0);
        assert_eq!(t.hoor(Commando::Zit, 0, 50), Gehoor::Doet);
        assert_eq!(t.ervaring, 1);
        assert_eq!(t.energie(0), 100 - Commando::Zit.energie());
        // Ook wat het kan, doet het niet altijd.
        assert_eq!(t.hoor(Commando::Zit, 0, 99), Gehoor::Weigert);
        // Draaien leert het nog: alleen met een lage worp.
        assert_eq!(t.hoor(Commando::Draai, 0, KANS_LEREN), Gehoor::Weigert);
        assert_eq!(t.hoor(Commando::Draai, 0, 0), Gehoor::Doet);
        t.ervaring = 300;
        assert_eq!(t.hoor(Commando::Draai, 0, 90), Gehoor::Doet);
    }

    #[test]
    fn met_honger_of_moe_alleen_komen_blijven_en_slapen() {
        let mut t = Toestand::nieuw(0);
        let later = HONGER_PER * 95;
        assert_eq!(t.hoor(Commando::Spring, later, 0), Gehoor::Honger);
        assert_eq!(t.hoor(Commando::Kom, later, 0), Gehoor::Doet);
        t.voer(later);
        t.verbruik(later, 97);
        assert_eq!(t.hoor(Commando::Spring, later, 0), Gehoor::Moe);
        assert_eq!(t.hoor(Commando::Slaap, later, 0), Gehoor::Doet);
    }

    #[test]
    fn een_lekkernij_vult_een_beetje_en_leert() {
        let mut t = Toestand::nieuw(0);
        assert!(!t.wil(0, Voer::Brokjes));
        assert!(!t.wil(0, Voer::Lekkernij), "helemaal vol");
        let later = HONGER_PER * 10;
        assert_eq!(t.vol(later), 90);
        assert!(!t.wil(later, Voer::Brokjes));
        assert!(t.wil(later, Voer::Lekkernij));
        t.eet(later, Voer::Lekkernij);
        assert_eq!(t.vol(later), 100);
        assert_eq!(t.ervaring, Voer::Lekkernij.ervaring());
        let honger = later + HONGER_PER * 50;
        assert!(t.wil(honger, Voer::Brokjes));
        t.eet(honger, Voer::Lekkernij);
        assert_eq!(t.vol(honger), 75);
        t.eet(honger, Voer::Brokjes);
        assert_eq!(t.vol(honger), 100);
    }

    async fn account(db: &Db, name: &str) -> UserId {
        db.register(name, &format!("{name}@example.nl"), "geheim-wachtwoord")
            .await
            .expect("account")
            .account
            .id
    }

    #[tokio::test]
    async fn kopen_meenemen_en_bewaren() {
        let db = Db::memory().await.expect("database");
        let noor = account(&db, "Noor").await;
        let look = DierLook {
            soort: Soort::Kat,
            kleur: 4,
            ras: 0,
        };
        let (dier, knopen) = db
            .buy_dier(noor, look, "Minoes", 7, 1_000)
            .await
            .expect("gekocht");
        assert_eq!(dier.naam, "Minoes");
        assert_eq!(dier.look, look);
        assert!(!dier.mee);
        let start = pixelplein_protocol::markt::START_KNOPEN;
        assert_eq!(knopen, start - Soort::Kat.prijs());
        // Dezelfde sleutel koopt niet nog een keer.
        let (zelfde, knopen) = db
            .buy_dier(noor, look, "Minoes", 7, 1_001)
            .await
            .expect("zelfde");
        assert_eq!(zelfde.id, dier.id);
        assert_eq!(knopen, start - Soort::Kat.prijs());
        assert_eq!(db.dieren(noor).await.expect("dieren").len(), 1);

        assert_eq!(
            db.neem_dier_mee(noor, Some(dier.id)).await.expect("mee"),
            Some(None)
        );
        assert_eq!(
            db.dier_mee(noor).await.expect("mee").map(|d| d.id),
            Some(dier.id)
        );
        // Een dier van een ander neem je niet mee.
        let mira = account(&db, "Mira").await;
        assert_eq!(
            db.neem_dier_mee(mira, Some(dier.id)).await.expect("niet"),
            None
        );
        assert_eq!(
            db.neem_dier_mee(noor, None).await.expect("thuis"),
            Some(None)
        );
        assert_eq!(db.dier_mee(noor).await.expect("mee"), None);

        let mut toestand = dier.toestand;
        toestand.ervaring = 12;
        toestand.verbruik(2_000, 40);
        db.bewaar_dier(dier.id, &toestand).await.expect("bewaard");
        let terug = db.dieren(noor).await.expect("dieren").remove(0);
        assert_eq!(terug.toestand, toestand);
    }

    #[tokio::test]
    async fn niet_genoeg_knopen_en_niet_te_veel_dieren() {
        let db = Db::memory().await.expect("database");
        let noor = account(&db, "Noor").await;
        let look = DierLook {
            soort: Soort::Hond,
            kleur: 0,
            ras: 0,
        };
        let start = pixelplein_protocol::markt::START_KNOPEN;
        let kan = start / Soort::Hond.prijs();
        for key in 0..kan {
            db.buy_dier(noor, look, "Bello", key, 0)
                .await
                .expect("gekocht");
        }
        assert!(matches!(
            db.buy_dier(noor, look, "Bello", 99, 0).await,
            Err(KoopDierFout::NietGenoegKnopen)
        ));
        sqlx::query("UPDATE users SET knopen = 100000")
            .execute(&db.pool)
            .await
            .expect("rijk");
        for key in 100..200 {
            if let Err(KoopDierFout::TeVeel) = db.buy_dier(noor, look, "Bello", key, 0).await {
                assert_eq!(db.dieren(noor).await.expect("dieren").len(), MAX_DIEREN);
                return;
            }
        }
        panic!("geen grens aan het aantal dieren");
    }
}
