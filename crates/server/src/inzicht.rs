//! Inzicht voor de beheerders (beheerpaneel, stap 1): de server bewaart de
//! chat van alle plekken (30 dagen), gebeurtenissen voor de statistieken
//! (een jaar) en elke minuut een meting van zichzelf (een jaar). Alles staat
//! in de eigen SQLite-database; er gaat niets naar een andere dienst.
//!
//! Plekken en sessies tellen mee via goedkope tellers ([`count_chat`],
//! [`count_message`], [`record_tick`]); [`spawn_metingen`] leest ze elke
//! minuut uit en schrijft een rij in `metrics`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pixelplein_protocol::{ChatMode, RoomId, UserId};

use crate::db::{Db, DbError, unix_now, user_db_id};
use crate::registry::RoomRegistry;

/// Hoe lang chatregels blijven staan.
pub const CHAT_DAYS: i64 = 30;
/// Hoe lang gebeurtenissen en metingen blijven staan.
pub const STATS_DAYS: i64 = 366;
/// Hoe vaak de server zichzelf meet.
pub const METING_INTERVAL: Duration = Duration::from_secs(60);
/// Hoeveel drukke plekken een meting noemt.
pub const BUSIEST: usize = 10;

/// Gebeurtenis: een nieuw account.
pub const EVENT_REGISTREREN: &str = "registreren";
/// Gebeurtenis: inloggen met naam of e-mail en wachtwoord.
pub const EVENT_INLOGGEN: &str = "inloggen";
/// Gebeurtenis: een plek in.
pub const EVENT_BEZOEK: &str = "bezoek";

static CHAT_LINES: AtomicU64 = AtomicU64::new(0);
static MESSAGES: AtomicU64 = AtomicU64::new(0);
static TICK_MAX_US: AtomicU64 = AtomicU64::new(0);

/// Telt één chatregel voor de meting.
pub fn count_chat() {
    CHAT_LINES.fetch_add(1, Ordering::Relaxed);
}

/// Telt één bericht van een client voor de meting.
pub fn count_message() {
    MESSAGES.fetch_add(1, Ordering::Relaxed);
}

/// Onthoudt hoe lang een tick van een plek duurde, als die de langste is.
pub fn record_tick(took: Duration) {
    let us = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
    TICK_MAX_US.fetch_max(us, Ordering::Relaxed);
}

/// De naam van een chatsoort in `chat_lines.mode`.
pub fn mode_key(mode: ChatMode) -> &'static str {
    match mode {
        ChatMode::Say => "zeg",
        ChatMode::Shout => "roep",
        ChatMode::Think => "denk",
        ChatMode::Announce => "omroep",
        ChatMode::Whisper { .. } => "fluister",
    }
}

/// Een chatregel om te bewaren.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewChatLine {
    pub room: RoomId,
    pub room_name: String,
    pub user: UserId,
    pub user_name: String,
    pub mode: &'static str,
    /// Bij fluisteren: tegen wie.
    pub target: Option<(UserId, String)>,
    /// Wat de anderen zagen.
    pub text: String,
    /// Wat de speler typte, als het woordfilter er iets uit weghaalde.
    pub raw: Option<String>,
}

/// Een bewaarde chatregel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    pub id: i64,
    /// Unix-seconden.
    pub at: i64,
    pub room_id: i64,
    pub room_name: String,
    pub user_id: i64,
    pub user_name: String,
    pub mode: String,
    pub target_name: Option<String>,
    pub text: String,
    pub raw: Option<String>,
}

/// Eén meting van de server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Meting {
    /// Unix-seconden.
    pub at: i64,
    pub online: i64,
    pub rooms: i64,
    pub chat: i64,
    pub messages: i64,
    pub cpu_permille: i64,
    pub rss_kb: i64,
    pub db_kb: i64,
    pub tick_max_us: i64,
    /// `[[id, bezoekers], ...]` als JSON.
    pub busiest: String,
}

type ChatRow = (
    i64,
    i64,
    i64,
    String,
    i64,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
);

fn chat_line(row: ChatRow) -> ChatLine {
    let (id, at, room_id, room_name, user_id, user_name, mode, target_name, text, raw) = row;
    ChatLine {
        id,
        at,
        room_id,
        room_name,
        user_id,
        user_name,
        mode,
        target_name,
        text,
        raw,
    }
}

fn room_db_id(room: RoomId) -> i64 {
    i64::try_from(room.0).unwrap_or(-1)
}

impl Db {
    /// Bewaart een chatregel.
    pub async fn log_chat(&self, line: &NewChatLine) -> Result<(), DbError> {
        sqlx::query(
            "INSERT INTO chat_lines (at, room_id, room_name, user_id, user_name, mode, \
             target_id, target_name, text, raw) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(unix_now())
        .bind(room_db_id(line.room))
        .bind(&line.room_name)
        .bind(user_db_id(line.user))
        .bind(&line.user_name)
        .bind(line.mode)
        .bind(line.target.as_ref().map(|(id, _)| user_db_id(*id)))
        .bind(line.target.as_ref().map(|(_, name)| name.as_str()))
        .bind(&line.text)
        .bind(line.raw.as_deref())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// De nieuwste chatregels van een plek, oudste eerst; met `before` alleen
    /// regels met een kleiner id (om verder terug te lezen).
    pub async fn room_chat(
        &self,
        room: RoomId,
        before: Option<i64>,
        limit: u32,
    ) -> Result<Vec<ChatLine>, DbError> {
        let mut rows: Vec<ChatRow> = sqlx::query_as(
            "SELECT id, at, room_id, room_name, user_id, user_name, mode, target_name, text, \
             raw FROM chat_lines WHERE room_id = ? AND id < ? ORDER BY id DESC LIMIT ?",
        )
        .bind(room_db_id(room))
        .bind(before.unwrap_or(i64::MAX))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.reverse();
        Ok(rows.into_iter().map(chat_line).collect())
    }

    /// De nieuwste chatregels van of aan een speler, oudste eerst.
    pub async fn user_chat(&self, user: UserId, limit: u32) -> Result<Vec<ChatLine>, DbError> {
        let mut rows: Vec<ChatRow> = sqlx::query_as(
            "SELECT id, at, room_id, room_name, user_id, user_name, mode, target_name, text, \
             raw FROM chat_lines WHERE user_id = ?1 OR target_id = ?1 ORDER BY id DESC LIMIT ?2",
        )
        .bind(user_db_id(user))
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.reverse();
        Ok(rows.into_iter().map(chat_line).collect())
    }

    /// Schrijft een gebeurtenis op voor de statistieken. Mislukt het, dan
    /// staat dat in de log; het spel gaat gewoon door.
    pub async fn log_event(
        &self,
        kind: &str,
        user: Option<UserId>,
        room: Option<RoomId>,
        detail: &str,
    ) {
        let result = sqlx::query(
            "INSERT INTO events (at, kind, user_id, room_id, detail) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(unix_now())
        .bind(kind)
        .bind(user.map(user_db_id))
        .bind(room.map(room_db_id))
        .bind(detail)
        .execute(&self.pool)
        .await;
        if let Err(err) = result {
            tracing::warn!(%err, kind, "gebeurtenis opschrijven mislukt");
        }
    }

    /// Hoeveel gebeurtenissen van deze soort er sinds `since` waren.
    pub async fn count_events(&self, kind: &str, since: i64) -> Result<i64, DbError> {
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM events WHERE kind = ? AND at >= ?")
            .bind(kind)
            .bind(since)
            .fetch_one(&self.pool)
            .await?;
        Ok(n)
    }

    /// Bewaart een meting; een tweede meting in dezelfde seconde vervangt de
    /// eerste.
    pub async fn store_meting(&self, m: &Meting) -> Result<(), DbError> {
        sqlx::query(
            "INSERT OR REPLACE INTO metrics (at, online, rooms, chat, messages, cpu_permille, \
             rss_kb, db_kb, tick_max_us, busiest) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(m.at)
        .bind(m.online)
        .bind(m.rooms)
        .bind(m.chat)
        .bind(m.messages)
        .bind(m.cpu_permille)
        .bind(m.rss_kb)
        .bind(m.db_kb)
        .bind(m.tick_max_us)
        .bind(&m.busiest)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Metingen vanaf `since`, oudste eerst.
    pub async fn metingen(&self, since: i64) -> Result<Vec<Meting>, DbError> {
        type Row = (i64, i64, i64, i64, i64, i64, i64, i64, i64, String);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT at, online, rooms, chat, messages, cpu_permille, rss_kb, db_kb, \
             tick_max_us, busiest FROM metrics WHERE at >= ? ORDER BY at",
        )
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    at,
                    online,
                    rooms,
                    chat,
                    messages,
                    cpu_permille,
                    rss_kb,
                    db_kb,
                    tick_max_us,
                    busiest,
                )| {
                    Meting {
                        at,
                        online,
                        rooms,
                        chat,
                        messages,
                        cpu_permille,
                        rss_kb,
                        db_kb,
                        tick_max_us,
                        busiest,
                    }
                },
            )
            .collect())
    }

    /// Grootte van de database in KB.
    pub async fn size_kb(&self) -> Result<i64, DbError> {
        let (pages,): (i64,) = sqlx::query_as("PRAGMA page_count")
            .fetch_one(&self.pool)
            .await?;
        let (size,): (i64,) = sqlx::query_as("PRAGMA page_size")
            .fetch_one(&self.pool)
            .await?;
        Ok(pages.saturating_mul(size) / 1024)
    }

    /// Gooit chatregels ouder dan [`CHAT_DAYS`] en gebeurtenissen en
    /// metingen ouder dan [`STATS_DAYS`] weg, gerekend vanaf `now`.
    /// Geeft het aantal weggegooide rijen.
    pub async fn prune_inzicht(&self, now: i64) -> Result<u64, DbError> {
        let day = 86_400;
        let chat = sqlx::query("DELETE FROM chat_lines WHERE at < ?")
            .bind(now - CHAT_DAYS * day)
            .execute(&self.pool)
            .await?
            .rows_affected();
        let events = sqlx::query("DELETE FROM events WHERE at < ?")
            .bind(now - STATS_DAYS * day)
            .execute(&self.pool)
            .await?
            .rows_affected();
        let metrics = sqlx::query("DELETE FROM metrics WHERE at < ?")
            .bind(now - STATS_DAYS * day)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(chat + events + metrics)
    }
}

/// Processortijd (in klokticks van 1/100 s) en geheugen (KB) van dit
/// proces, uit `/proc`. Buiten Linux: nullen.
fn process_stats() -> (u64, i64) {
    let ticks = std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|stat| {
            // Na de naam tussen haakjes: veld 14 en 15 zijn utime en stime.
            let rest = stat.rsplit_once(')')?.1;
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let utime: u64 = fields.get(11)?.parse().ok()?;
            let stime: u64 = fields.get(12)?.parse().ok()?;
            Some(utime + stime)
        })
        .unwrap_or(0);
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
            line.split_whitespace().nth(1)?.parse().ok()
        })
        .unwrap_or(0);
    (ticks, rss)
}

/// Meet de server elke [`METING_INTERVAL`] en ruimt elk uur oude regels op,
/// zolang het proces draait. `online` zegt hoeveel spelers er nu zijn.
pub fn spawn_metingen(
    db: Db,
    registry: RoomRegistry,
    online: impl Fn() -> usize + Send + 'static,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(METING_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval.tick().await;
        let mut last = (Instant::now(), process_stats().0);
        let mut last_prune: Option<Instant> = None;
        loop {
            interval.tick().await;
            let now = Instant::now();
            let (ticks, rss_kb) = process_stats();
            let elapsed = now.duration_since(last.0).as_secs_f64().max(0.001);
            // Een kloktick is 10 ms: promille van één kern.
            let cpu = (ticks.saturating_sub(last.1) as f64 * 10.0 / elapsed).round();
            last = (now, ticks);
            let busiest: Vec<(u64, u16)> = registry
                .busiest()
                .into_iter()
                .take(BUSIEST)
                .map(|(id, n)| (id.0, n))
                .collect();
            let meting = Meting {
                at: unix_now(),
                online: i64::try_from(online()).unwrap_or(i64::MAX),
                rooms: i64::try_from(registry.running()).unwrap_or(i64::MAX),
                chat: to_i64(CHAT_LINES.swap(0, Ordering::Relaxed)),
                messages: to_i64(MESSAGES.swap(0, Ordering::Relaxed)),
                cpu_permille: cpu as i64,
                rss_kb,
                db_kb: db.size_kb().await.unwrap_or(0),
                tick_max_us: to_i64(TICK_MAX_US.swap(0, Ordering::Relaxed)),
                busiest: serde_json::to_string(&busiest).unwrap_or_else(|_| "[]".to_owned()),
            };
            if let Err(err) = db.store_meting(&meting).await {
                tracing::warn!(%err, "meting opslaan mislukt");
            }
            if last_prune.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(3600)) {
                last_prune = Some(now);
                match db.prune_inzicht(unix_now()).await {
                    Ok(0) => {}
                    Ok(n) => {
                        tracing::info!("{n} oude chatregels, gebeurtenissen en metingen opgeruimd")
                    }
                    Err(err) => tracing::warn!(%err, "oude inzichtregels opruimen mislukt"),
                }
            }
        }
    })
}

fn to_i64(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_have_dutch_keys() {
        assert_eq!(mode_key(ChatMode::Say), "zeg");
        assert_eq!(
            mode_key(ChatMode::Whisper {
                target: Default::default()
            }),
            "fluister"
        );
    }

    #[test]
    fn process_stats_do_not_panic() {
        let (_, rss) = process_stats();
        assert!(rss >= 0);
    }

    #[tokio::test]
    async fn old_lines_go_away() {
        let db = Db::memory().await.expect("db");
        db.store_meting(&Meting {
            at: 1_000,
            busiest: "[]".into(),
            ..Meting::default()
        })
        .await
        .expect("oud");
        let now = 1_000 + STATS_DAYS * 86_400 + 10;
        db.store_meting(&Meting {
            at: now,
            online: 3,
            busiest: "[]".into(),
            ..Meting::default()
        })
        .await
        .expect("nieuw");
        assert_eq!(db.prune_inzicht(now).await.expect("prune"), 1);
        let left = db.metingen(0).await.expect("metingen");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].online, 3);
        assert!(db.size_kb().await.expect("size") > 0);
    }
}
