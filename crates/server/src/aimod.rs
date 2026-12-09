//! De AI-moderator (beheerpaneel stap 3): wat een AI via het MCP-endpoint
//! ([`crate::mcp`]) mag, en de grenzen die de server zelf bewaakt.
//!
//! - Dempen hoogstens [`MAX_DEMP_MINUTEN`], bannen hoogstens
//!   [`MAX_BAN_DAGEN`], samen hoogstens [`MAX_ACTIES_PER_UUR`] acties per uur.
//! - Nooit aan Knopen, spul, rollen of accounts: daar is geen actie voor.
//!   Beheerders zelf kan de AI niet dempen, bannen of waarschuwen.
//! - Elke actie staat in `ai_acties` en in het moderatielogboek, en is
//!   (waar dat kan) terug te draaien vanuit het paneel.
//! - Met de pauzeknop doet de AI niets meer; lezen en "Voor een mens" kan
//!   dan nog wel.
//!
//! Een AI komt binnen met een sleutel die een beheerder in het paneel maakt;
//! de server bewaart alleen de SHA-256 ervan.

use std::time::{Duration, Instant};

use pixelplein_protocol::{ErrorCode, ServerMsg, UserId};
use pixelplein_tekst::tekst;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::db::{Db, DbError, unix_now, user_id};
use crate::moderatie::LogEntry;

/// De langste demping die de AI mag geven.
pub const MAX_DEMP_MINUTEN: i64 = 24 * 60;
/// De langste ban die de AI mag geven.
pub const MAX_BAN_DAGEN: i64 = 7;
/// Hoeveel acties de AI per uur mag doen ("Voor een mens" telt niet mee).
pub const MAX_ACTIES_PER_UUR: i64 = 30;
/// Zo heet de AI in het logboek.
pub const AI_NAAM: &str = "AI-moderator";
/// Elke sleutel begint zo, zodat je hem herkent.
pub const SLEUTEL_BEGIN: &str = "ppai_";
/// De langste reden of tekst die we bewaren.
const MAX_TEKST: usize = 500;

const UUR: i64 = 60 * 60;
const DAG: i64 = 24 * UUR;

/// Instelling: `1` als de AI gepauzeerd is.
const PAUZE: &str = "pauze";
/// Instelling: de spelregels die de AI meekrijgt.
const SPELREGELS: &str = "spelregels";

/// De spelregels zolang een beheerder er geen andere neerzet.
pub const STANDAARD_SPELREGELS: &str = "\
Pixelplein is een online plek voor jongeren van 16 jaar en ouder. Houd het gezellig en veilig.

- Schelden, pesten, bedreigen, discrimineren en seksuele praat zijn niet goed.
- Grof taalgebruik zonder iemand te raken: eerst waarschuwen.
- Pesten of iemand blijven lastigvallen na een waarschuwing: dempen (een uur tot een dag).
- Bedreigen, haat, seksuele praat tegen anderen, of steeds terugkomen na dempen: ban van 1 tot 7 dagen.
- Persoonlijke gegevens vragen of delen (adres, telefoon, foto's) of iemand naar een andere app lokken: naar een mens.
- Iets wat op gevaar lijkt (zelfbeschadiging, misbruik, iemand in nood): altijd naar een mens, meteen.
- Twijfel je, of past het niet in deze regels: naar een mens.
- Een melding die nergens op slaat: afhandelen zonder actie. Iemand die steeds onterecht meldt: naar een mens.
- Leg bij elke actie in één zin uit waarom, in gewone taal.";

/// Een sleutel voor het MCP-endpoint, zoals het paneel hem laat zien.
#[derive(Debug, Clone, Serialize)]
pub struct Sleutel {
    pub id: i64,
    pub begin: String,
    pub door: String,
    pub op: i64,
    pub laatst_gebruikt: Option<i64>,
    pub ingetrokken: Option<i64>,
}

/// Iets wat de AI deed.
#[derive(Debug, Clone, Serialize)]
pub struct AiActie {
    pub id: i64,
    pub op: i64,
    pub actie: String,
    #[serde(skip)]
    pub doel_id: Option<i64>,
    pub doel: String,
    pub minuten: Option<i64>,
    pub tot: Option<i64>,
    pub melding: Option<i64>,
    pub detail: String,
    pub reden: String,
    pub ongedaan: Option<i64>,
    pub ongedaan_door: Option<String>,
    /// Of het paneel een knop Terugdraaien laat zien.
    pub terug_te_draaien: bool,
}

/// Iets wat de AI aan een mens overliet.
#[derive(Debug, Clone, Serialize)]
pub struct VoorEenMens {
    pub id: i64,
    pub op: i64,
    pub melding: Option<i64>,
    pub onderwerp: String,
    pub samenvatting: String,
    pub klaar: Option<i64>,
    pub klaar_door: Option<String>,
}

/// Een nieuwe actie om te bewaren.
#[derive(Debug, Default)]
pub struct NieuweActie<'a> {
    pub actie: &'a str,
    pub doel: Option<(UserId, String)>,
    pub minuten: Option<i64>,
    pub tot: Option<i64>,
    pub melding: Option<i64>,
    pub detail: String,
    pub reden: String,
}

/// Waarom de AI iets niet mag of kan; de tekst gaat terug naar de AI.
#[derive(Debug)]
pub enum Geweigerd {
    /// Mag niet of kan niet, met uitleg.
    Nee(String),
    Db(DbError),
}

impl From<DbError> for Geweigerd {
    fn from(err: DbError) -> Self {
        Geweigerd::Db(err)
    }
}

impl From<sqlx::Error> for Geweigerd {
    fn from(err: sqlx::Error) -> Self {
        Geweigerd::Db(err.into())
    }
}

fn nee<T>(tekst: impl Into<String>) -> Result<T, Geweigerd> {
    Err(Geweigerd::Nee(tekst.into()))
}

/// Kort een tekst in tot wat we bewaren.
pub fn kort(tekst: &str) -> String {
    tekst.trim().chars().take(MAX_TEKST).collect()
}

fn hash(sleutel: &str) -> String {
    Sha256::digest(sleutel.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn terug_te_draaien(actie: &str) -> bool {
    matches!(
        actie,
        "demp" | "ban" | "melding_afgehandeld" | "filtervoorstel"
    )
}

#[allow(clippy::type_complexity)]
type ActieRij = (
    i64,
    i64,
    String,
    Option<i64>,
    String,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    String,
    Option<i64>,
    Option<String>,
);

fn actie_uit_rij(r: ActieRij) -> AiActie {
    let (id, op, actie, doel_id, doel, minuten, tot, melding, detail, reden, ongedaan, door) = r;
    AiActie {
        terug_te_draaien: ongedaan.is_none() && terug_te_draaien(&actie),
        id,
        op,
        actie,
        doel_id,
        doel,
        minuten,
        tot,
        melding,
        detail,
        reden,
        ongedaan,
        ongedaan_door: door,
    }
}

const ACTIE_KOLOMMEN: &str = "id, at, actie, doel_id, doel_naam, minuten, tot, melding_id, detail, reden, ongedaan_at, ongedaan_door";

impl Db {
    /// Maakt een nieuwe sleutel; geeft hem één keer terug.
    pub async fn maak_ai_sleutel(&self, door: UserId, naam: &str) -> Result<String, DbError> {
        let mut bytes = [0u8; 24];
        getrandom::fill(&mut bytes).map_err(|e| DbError::Internal(e.to_string()))?;
        let geheim: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let sleutel = format!("{SLEUTEL_BEGIN}{geheim}");
        sqlx::query(
            "INSERT INTO ai_sleutels (hash, begin, gemaakt_door, gemaakt_door_naam, at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(hash(&sleutel))
        .bind(
            sleutel
                .chars()
                .take(SLEUTEL_BEGIN.len() + 4)
                .collect::<String>(),
        )
        .bind(crate::db::user_db_id(door))
        .bind(naam)
        .bind(unix_now())
        .execute(&self.pool)
        .await?;
        Ok(sleutel)
    }

    /// De beheerder die de sleutel maakte (voor het logboek), als de
    /// sleutel geldt: niet ingetrokken, en wie hem maakte is nog beheerder
    /// (een oud-beheerder houdt zo geen AI met banrechten over). Onthoudt
    /// dat hij net gebruikt is.
    pub async fn ai_sleutel_geldig(&self, sleutel: &str) -> Result<Option<UserId>, DbError> {
        if !sleutel.starts_with(SLEUTEL_BEGIN) || sleutel.len() > 100 {
            return Ok(None);
        }
        let rij: Option<(i64, Option<i64>)> = sqlx::query_as(
            "UPDATE ai_sleutels SET laatst_gebruikt = ? \
             WHERE hash = ? AND ingetrokken_at IS NULL \
             AND gemaakt_door IN (SELECT id FROM users WHERE role = ?) \
             RETURNING id, gemaakt_door",
        )
        .bind(unix_now())
        .bind(hash(sleutel))
        .bind(crate::db::ADMIN_ROLE)
        .fetch_optional(&self.pool)
        .await?;
        Ok(rij.map(|(_, door)| user_id(door.unwrap_or(0))))
    }

    pub async fn ai_sleutels(&self) -> Result<Vec<Sleutel>, DbError> {
        #[allow(clippy::type_complexity)]
        let rijen: Vec<(i64, String, String, i64, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT id, begin, gemaakt_door_naam, at, laatst_gebruikt, ingetrokken_at \
             FROM ai_sleutels ORDER BY id DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rijen
            .into_iter()
            .map(
                |(id, begin, door, op, laatst_gebruikt, ingetrokken)| Sleutel {
                    id,
                    begin,
                    door,
                    op,
                    laatst_gebruikt,
                    ingetrokken,
                },
            )
            .collect())
    }

    pub async fn trek_ai_sleutel_in(&self, id: i64) -> Result<bool, DbError> {
        let gedaan = sqlx::query(
            "UPDATE ai_sleutels SET ingetrokken_at = ? WHERE id = ? AND ingetrokken_at IS NULL",
        )
        .bind(unix_now())
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(gedaan.rows_affected() > 0)
    }

    async fn ai_instelling(&self, sleutel: &str) -> Result<Option<String>, DbError> {
        let rij: Option<(String,)> =
            sqlx::query_as("SELECT waarde FROM ai_instellingen WHERE sleutel = ?")
                .bind(sleutel)
                .fetch_optional(&self.pool)
                .await?;
        Ok(rij.map(|(w,)| w))
    }

    async fn zet_ai_instelling(&self, sleutel: &str, waarde: &str) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO ai_instellingen (sleutel, waarde) VALUES (?, ?) \
             ON CONFLICT (sleutel) DO UPDATE SET waarde = excluded.waarde",
        )
        .bind(sleutel)
        .bind(waarde)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn ai_gepauzeerd(&self) -> Result<bool, DbError> {
        Ok(self.ai_instelling(PAUZE).await?.as_deref() == Some("1"))
    }

    pub async fn zet_ai_pauze(&self, pauze: bool) -> Result<(), DbError> {
        self.zet_ai_instelling(PAUZE, if pauze { "1" } else { "0" })
            .await
    }

    /// De spelregels voor de AI: die van een beheerder, of de standaard.
    pub async fn ai_spelregels(&self) -> Result<String, DbError> {
        Ok(self
            .ai_instelling(SPELREGELS)
            .await?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| STANDAARD_SPELREGELS.to_owned()))
    }

    pub async fn zet_ai_spelregels(&self, regels: &str) -> Result<(), DbError> {
        let regels: String = regels.trim().chars().take(5000).collect();
        self.zet_ai_instelling(SPELREGELS, &regels).await
    }

    pub async fn bewaar_ai_actie(&self, a: &NieuweActie<'_>) -> Result<i64, DbError> {
        let (doel_id, doel_naam) = match &a.doel {
            Some((id, naam)) => (Some(crate::db::user_db_id(*id)), naam.as_str()),
            None => (None, ""),
        };
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO ai_acties (at, actie, doel_id, doel_naam, minuten, tot, melding_id, detail, reden) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(unix_now())
        .bind(a.actie)
        .bind(doel_id)
        .bind(doel_naam)
        .bind(a.minuten)
        .bind(a.tot)
        .bind(a.melding)
        .bind(kort(&a.detail))
        .bind(kort(&a.reden))
        .fetch_one(&self.pool)
        .await?;
        Ok(id)
    }

    /// De laatste acties, nieuwste eerst.
    pub async fn ai_acties(&self, limiet: i64) -> Result<Vec<AiActie>, DbError> {
        let rijen: Vec<ActieRij> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {ACTIE_KOLOMMEN} FROM ai_acties ORDER BY id DESC LIMIT ?"
        )))
        .bind(limiet)
        .fetch_all(&self.pool)
        .await?;
        Ok(rijen.into_iter().map(actie_uit_rij).collect())
    }

    pub async fn ai_actie(&self, id: i64) -> Result<Option<AiActie>, DbError> {
        let rij: Option<ActieRij> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {ACTIE_KOLOMMEN} FROM ai_acties WHERE id = ?"
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(rij.map(actie_uit_rij))
    }

    /// Hoeveel acties de AI het afgelopen uur deed.
    pub async fn ai_acties_laatste_uur(&self) -> Result<i64, DbError> {
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ai_acties WHERE at > ?")
            .bind(unix_now() - UUR)
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    async fn markeer_ongedaan(&self, id: i64, door: &str) -> Result<bool, DbError> {
        let gedaan = sqlx::query(
            "UPDATE ai_acties SET ongedaan_at = ?, ongedaan_door = ? \
             WHERE id = ? AND ongedaan_at IS NULL",
        )
        .bind(unix_now())
        .bind(door)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(gedaan.rows_affected() > 0)
    }

    /// Dempingen van de AI die nog lopen: na een herstart zetten we ze terug.
    pub async fn lopende_ai_dempingen(&self) -> Result<Vec<(UserId, i64)>, DbError> {
        let rijen: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT doel_id, MAX(tot) FROM ai_acties WHERE actie = 'demp' AND ongedaan_at IS NULL \
             AND doel_id IS NOT NULL AND tot > ? GROUP BY doel_id",
        )
        .bind(unix_now())
        .fetch_all(&self.pool)
        .await?;
        Ok(rijen
            .into_iter()
            .map(|(id, tot)| (user_id(id), tot))
            .collect())
    }

    pub async fn naar_mens(
        &self,
        melding: Option<i64>,
        onderwerp: &str,
        samenvatting: &str,
    ) -> Result<i64, DbError> {
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO ai_wachtrij (at, melding_id, onderwerp, samenvatting) VALUES (?, ?, ?, ?) RETURNING id",
        )
        .bind(unix_now())
        .bind(melding)
        .bind(kort(onderwerp))
        .bind(kort(samenvatting))
        .fetch_one(&self.pool)
        .await?;
        Ok(id)
    }

    /// De wachtrij "Voor een mens": open eerst, dan de laatste afgehandelde.
    pub async fn voor_een_mens(&self) -> Result<Vec<VoorEenMens>, DbError> {
        #[allow(clippy::type_complexity)]
        let rijen: Vec<(
            i64,
            i64,
            Option<i64>,
            String,
            String,
            Option<i64>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT id, at, melding_id, onderwerp, samenvatting, klaar_at, klaar_door \
                 FROM ai_wachtrij ORDER BY klaar_at IS NOT NULL, id DESC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rijen
            .into_iter()
            .map(
                |(id, op, melding, onderwerp, samenvatting, klaar, klaar_door)| VoorEenMens {
                    id,
                    op,
                    melding,
                    onderwerp,
                    samenvatting,
                    klaar,
                    klaar_door,
                },
            )
            .collect())
    }

    /// Hoeveel er nog open staat voor een mens.
    pub async fn open_voor_een_mens(&self) -> Result<i64, DbError> {
        let (n,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM ai_wachtrij WHERE klaar_at IS NULL")
                .fetch_one(&self.pool)
                .await?;
        Ok(n)
    }

    pub async fn voor_een_mens_klaar(&self, id: i64, door: &str) -> Result<bool, DbError> {
        let gedaan = sqlx::query(
            "UPDATE ai_wachtrij SET klaar_at = ?, klaar_door = ? WHERE id = ? AND klaar_at IS NULL",
        )
        .bind(unix_now())
        .bind(door)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(gedaan.rows_affected() > 0)
    }

    /// Zet een afgehandelde melding weer open.
    async fn heropen_melding(&self, id: i64) -> Result<bool, DbError> {
        let gedaan = sqlx::query(
            "UPDATE reports SET handled_by = NULL, handled_at = NULL WHERE id = ? AND handled_at IS NOT NULL",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(gedaan.rows_affected() > 0)
    }
}

/// Wie de AI is in het logboek: de beheerder van de sleutel, met de naam
/// van de AI.
#[derive(Debug, Clone, Copy)]
pub struct Ai {
    pub namens: UserId,
}

impl Ai {
    fn door(self) -> Option<(UserId, String)> {
        Some((self.namens, AI_NAAM.to_owned()))
    }
}

/// Een speler bij naam, met id en of het een beheerder is.
async fn speler(db: &Db, naam: &str) -> Result<(UserId, String, bool), Geweigerd> {
    let rij: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id, name, role FROM users WHERE name = ? COLLATE NOCASE")
            .bind(naam.trim())
            .fetch_optional(&db.pool)
            .await?;
    match rij {
        Some((id, naam, rol)) => Ok((user_id(id), naam, rol == crate::db::ADMIN_ROLE)),
        None => nee(format!("Er is geen speler die {naam} heet.")),
    }
}

/// Controleert pauze en tempo, voor elke actie die meetelt.
async fn mag_iets_doen(db: &Db) -> Result<(), Geweigerd> {
    if db.ai_gepauzeerd().await? {
        return nee("De AI-moderator staat op pauze. Zet wat je wilde doen in naar_mens.");
    }
    if db.ai_acties_laatste_uur().await? >= MAX_ACTIES_PER_UUR {
        return nee(format!(
            "Je deed al {MAX_ACTIES_PER_UUR} acties in het afgelopen uur. Wacht, of zet het in naar_mens."
        ));
    }
    Ok(())
}

/// Een speler voor een actie: bestaat, en is geen beheerder.
async fn doelwit(db: &Db, naam: &str) -> Result<(UserId, String), Geweigerd> {
    let (id, naam, admin) = speler(db, naam).await?;
    if admin {
        return nee(format!(
            "{naam} is beheerder; daar doet de AI niets mee. Zet het in naar_mens."
        ));
    }
    Ok((id, naam))
}

fn reden_nodig(reden: &str) -> Result<String, Geweigerd> {
    let reden = kort(reden);
    if reden.chars().count() < 3 {
        return nee("Geef een reden in één zin.");
    }
    Ok(reden)
}

async fn log(
    state: &AppState,
    ai: Ai,
    actie: &'static str,
    doel: Option<(UserId, &str)>,
    minuten: Option<i64>,
) {
    state
        .db
        .log_moderation(&LogEntry {
            target: doel.map(|(id, _)| id),
            target_name: doel.map(|(_, n)| n.to_owned()).unwrap_or_default(),
            action: actie,
            reason: "ai",
            minutes: minuten.and_then(|m| u64::try_from(m).ok()),
            room_name: String::new(),
            by: ai.door(),
        })
        .await;
}

/// Een waarschuwing aan een speler die online is.
pub async fn waarschuw(
    state: &AppState,
    ai: Ai,
    naam: &str,
    tekst: &str,
    reden: &str,
    melding: Option<i64>,
) -> Result<String, Geweigerd> {
    let reden = reden_nodig(reden)?;
    let tekst = kort(tekst);
    if tekst.is_empty() {
        return nee("Wat is de waarschuwing?");
    }
    let (id, naam) = doelwit(&state.db, naam).await?;
    if !state.presence.is_online(id) {
        return nee(format!(
            "{naam} is nu niet online; een waarschuwing komt dan niet aan."
        ));
    }
    mag_iets_doen(&state.db).await?;
    state.presence.send(
        id,
        ServerMsg::Notice {
            text: tekst!(ModeratieWaarschuwing, tekst = &tekst),
        },
    );
    state
        .db
        .bewaar_ai_actie(&NieuweActie {
            actie: "waarschuw",
            doel: Some((id, naam.clone())),
            melding,
            detail: tekst,
            reden,
            ..NieuweActie::default()
        })
        .await?;
    log(state, ai, "ai_waarschuwing", Some((id, &naam)), None).await;
    Ok(format!("{naam} is gewaarschuwd."))
}

/// Dempt een speler overal, hoogstens [`MAX_DEMP_MINUTEN`].
pub async fn demp(
    state: &AppState,
    ai: Ai,
    naam: &str,
    minuten: i64,
    reden: &str,
    melding: Option<i64>,
) -> Result<String, Geweigerd> {
    let reden = reden_nodig(reden)?;
    if !(1..=MAX_DEMP_MINUTEN).contains(&minuten) {
        return nee(format!(
            "Dempen kan van 1 tot {MAX_DEMP_MINUTEN} minuten. Langer: ban, of naar_mens."
        ));
    }
    let (id, naam) = doelwit(&state.db, naam).await?;
    mag_iets_doen(&state.db).await?;
    let lengte = Duration::from_secs(u64::try_from(minuten).unwrap_or(1) * 60);
    state
        .registry
        .automod()
        .mute_for(id, lengte, Instant::now());
    state.presence.send(
        id,
        ServerMsg::Notice {
            text: tekst!(ModeratieHeeftJeGedempt, minuten, reden = &reden),
        },
    );
    state
        .db
        .bewaar_ai_actie(&NieuweActie {
            actie: "demp",
            doel: Some((id, naam.clone())),
            minuten: Some(minuten),
            tot: Some(unix_now() + minuten * 60),
            melding,
            reden,
            ..NieuweActie::default()
        })
        .await?;
    log(state, ai, "ai_demping", Some((id, &naam)), Some(minuten)).await;
    Ok(format!("{naam} is {minuten} minuten gedempt."))
}

/// Bant een speler uit heel Pixelplein, hoogstens [`MAX_BAN_DAGEN`].
pub async fn ban(
    state: &AppState,
    ai: Ai,
    naam: &str,
    dagen: i64,
    reden: &str,
    melding: Option<i64>,
) -> Result<String, Geweigerd> {
    let reden = reden_nodig(reden)?;
    if !(1..=MAX_BAN_DAGEN).contains(&dagen) {
        return nee(format!(
            "Een ban kan van 1 tot {MAX_BAN_DAGEN} dagen. Langer is aan een mens: naar_mens."
        ));
    }
    let (id, naam) = doelwit(&state.db, naam).await?;
    mag_iets_doen(&state.db).await?;
    let tot = unix_now() + dagen * DAG;
    if state.db.banned_until(id).await?.is_some() {
        return nee(format!("{naam} is al verbannen."));
    }
    state.presence.send(
        id,
        ServerMsg::Error {
            code: ErrorCode::BannedEverywhere,
            message: tekst!(ModeratieHeeftJeVerbannen, dagen, reden = &reden),
        },
    );
    state.db.ban_account(id, Some(tot)).await?;
    state
        .db
        .bewaar_ai_actie(&NieuweActie {
            actie: "ban",
            doel: Some((id, naam.clone())),
            minuten: Some(dagen * 24 * 60),
            tot: Some(tot),
            melding,
            reden,
            ..NieuweActie::default()
        })
        .await?;
    log(
        state,
        ai,
        "ai_ban",
        Some((id, &naam)),
        Some(dagen * 24 * 60),
    )
    .await;
    Ok(format!("{naam} is {dagen} dagen verbannen."))
}

/// Handelt een melding af, met of zonder actie.
pub async fn melding_afhandelen(
    state: &AppState,
    ai: Ai,
    melding: i64,
    uitkomst: &str,
) -> Result<String, Geweigerd> {
    let uitkomst = reden_nodig(uitkomst)?;
    mag_iets_doen(&state.db).await?;
    let Ok(id) = u64::try_from(melding) else {
        return nee("Die melding bestaat niet.");
    };
    if !state.db.handle_report(id, ai.namens).await? {
        return nee("Die melding is er niet, of al afgehandeld.");
    }
    state
        .db
        .bewaar_ai_actie(&NieuweActie {
            actie: "melding_afgehandeld",
            melding: Some(melding),
            reden: uitkomst,
            ..NieuweActie::default()
        })
        .await?;
    log(state, ai, "melding_afgehandeld", None, None).await;
    Ok(format!("Melding {melding} is afgehandeld."))
}

/// Wist een bericht uit een gastenboek.
pub async fn wis_gastenboekbericht(
    state: &AppState,
    ai: Ai,
    plek: i64,
    bericht: i64,
    reden: &str,
    melding: Option<i64>,
) -> Result<String, Geweigerd> {
    let reden = reden_nodig(reden)?;
    mag_iets_doen(&state.db).await?;
    let (Ok(plek_id), Ok(bericht_id)) = (u64::try_from(plek), u64::try_from(bericht)) else {
        return nee("Dat bericht bestaat niet.");
    };
    let room = pixelplein_protocol::RoomId(plek_id);
    let Some(entry) = state.db.gastenboek_entry(room, bericht_id).await? else {
        return nee("Dat bericht bestaat niet (meer).");
    };
    if !state.db.wipe_gastenboek(room, bericht_id).await? {
        return nee("Dat bericht bestaat niet (meer).");
    }
    let doel = Some((entry.user, entry.name.clone()));
    state
        .db
        .bewaar_ai_actie(&NieuweActie {
            actie: "gastenboek_gewist",
            doel,
            melding,
            detail: entry.text.clone(),
            reden,
            ..NieuweActie::default()
        })
        .await?;
    log(
        state,
        ai,
        "gastenboek_gewist",
        Some((entry.user, &entry.name)),
        None,
    )
    .await;
    Ok(format!("Het bericht van {} is gewist.", entry.name))
}

/// Stelt een woord voor het woordfilter voor; een beheerder neemt het aan.
pub async fn stel_filterwoord_voor(
    state: &AppState,
    woord: &str,
    reden: &str,
) -> Result<String, Geweigerd> {
    let reden = reden_nodig(reden)?;
    mag_iets_doen(&state.db).await?;
    let getypt = woord.trim().to_lowercase();
    let Some(regel) = crate::filter::lijstregel(&getypt) else {
        return nee("Welk woord?");
    };
    if state.filter.in_vaste_lijst(&regel) || state.filter.catches(&getypt.replace('*', "")) {
        return nee("Dat woord houdt het filter al tegen.");
    }
    let getypt: String = getypt.chars().take(40).collect();
    if state
        .db
        .filterwoorden()
        .await?
        .iter()
        .any(|w| w.regel == getypt)
    {
        return nee("Dat woord staat al in de lijst of bij de voorstellen.");
    }
    state
        .db
        .zet_filterwoord(&getypt, "voorstel", &reden, AI_NAAM)
        .await?;
    state
        .db
        .bewaar_ai_actie(&NieuweActie {
            actie: "filtervoorstel",
            detail: getypt.clone(),
            reden,
            ..NieuweActie::default()
        })
        .await?;
    Ok(format!(
        "{getypt} staat bij de voorstellen; een beheerder beslist."
    ))
}

/// Draait een actie van de AI terug, vanuit het paneel.
pub async fn terugdraaien(
    state: &AppState,
    id: i64,
    door: (UserId, &str),
) -> Result<String, Geweigerd> {
    let Some(actie) = state.db.ai_actie(id).await? else {
        return nee("Die actie bestaat niet.");
    };
    if actie.ongedaan.is_some() {
        return nee("Die actie is al teruggedraaid.");
    }
    let doel = actie.doel_id.map(user_id);
    match actie.actie.as_str() {
        "demp" => {
            if let Some(doel) = doel {
                state.registry.automod().unmute(doel);
            }
        }
        "ban" => {
            if let Some(doel) = doel
                && state.db.banned_until(doel).await? == actie.tot
            {
                state.db.ban_account(doel, None).await?;
            }
        }
        "melding_afgehandeld" => {
            if let Some(melding) = actie.melding {
                state.db.heropen_melding(melding).await?;
            }
        }
        "filtervoorstel" => {
            state.db.wis_filterwoord(&actie.detail, "voorstel").await?;
        }
        _ => return nee("Deze actie kan niet terug."),
    }
    if !state.db.markeer_ongedaan(id, door.1).await? {
        return nee("Die actie is al teruggedraaid.");
    }
    state
        .db
        .log_moderation(&LogEntry {
            target: doel,
            target_name: actie.doel.clone(),
            action: "ai_teruggedraaid",
            reason: "",
            minutes: None,
            room_name: String::new(),
            by: Some((door.0, door.1.to_owned())),
        })
        .await;
    Ok("Teruggedraaid.".to_owned())
}

/// Zet de dempingen van de AI die nog lopen terug na een herstart.
pub async fn herstel_dempingen(state: &AppState) {
    match state.db.lopende_ai_dempingen().await {
        Ok(lijst) => {
            let nu = unix_now();
            for (user, tot) in lijst {
                let over = Duration::from_secs(u64::try_from(tot - nu).unwrap_or(0));
                state
                    .registry
                    .automod()
                    .mute_for(user, over, Instant::now());
            }
        }
        Err(err) => tracing::warn!(%err, "dempingen van de AI-moderator terugzetten mislukt"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_hash_is_hex_en_vast() {
        assert_eq!(hash("a").len(), 64);
        assert_eq!(hash("a"), hash("a"));
        assert_ne!(hash("a"), hash("b"));
    }

    #[test]
    fn wat_terug_kan() {
        assert!(terug_te_draaien("demp") && terug_te_draaien("ban"));
        assert!(!terug_te_draaien("waarschuw") && !terug_te_draaien("gastenboek_gewist"));
    }
}
