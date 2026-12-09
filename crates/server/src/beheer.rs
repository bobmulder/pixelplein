//! Het beheerpaneel (stap 2): de pagina `/beheer` en de routes onder
//! `/api/beheer/`. Alleen voor beheerders: elke route krijgt het token van
//! een sessie in de body (zoals `/api/account`) en controleert de rol
//! opnieuw. Geen token of een verlopen token geeft `401`, geen beheerder
//! `403`, te snel `429`.
//!
//! De pagina is gewone HTML met een los script en een los stijlblad, in de
//! server ingebakken; alles wat spelers schreven, zet het script er als
//! tekst in (nooit als HTML). Wie een privégesprek opent, komt in het
//! moderatielogboek.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use pixelplein_protocol::{ErrorCode, RoomId, ServerMsg};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::db::{Account, Db, DbError, unix_now, user_id};
use crate::limits::KeyedLimits;
use crate::moderatie::LogEntry;
use crate::plein::builtin_room;

/// Het adres van het paneel.
pub const PAGE_PATH: &str = "/beheer";

const PAGE: &str = include_str!("../beheer/index.html");
const SCRIPT: &str = include_str!("../beheer/beheer.js");
const STYLE: &str = include_str!("../beheer/beheer.css");
const NUNITO: &[u8] = include_bytes!("../../../assets/fonts/Nunito.ttf");
const PIXELIFY: &[u8] = include_bytes!("../../../assets/fonts/PixelifySans.ttf");

/// Alleen eigen bestanden, geen inline script, en de pagina mag niet in een
/// frame van een ander.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
                   img-src 'self' data:; connect-src 'self'; base-uri 'none'; \
                   form-action 'none'; frame-ancestors 'none'";

/// Vragen per minuut per token: ruim voor iemand die klikt, te weinig om
/// de database leeg te trekken.
const REQUESTS_PER_MINUTE: usize = 120;

/// Hoogstens zoveel regels per antwoord.
const MAX_ROWS: u32 = 200;
const DAY: i64 = 86_400;

/// De routes van het paneel.
pub fn routes(state: AppState) -> Router {
    let limits = std::sync::Arc::new(KeyedLimits::new(
        REQUESTS_PER_MINUTE,
        Duration::from_secs(60),
        10_000,
    ));
    Router::new()
        .route(PAGE_PATH, get(page))
        .route("/beheer/beheer.js", get(script))
        .route("/beheer/beheer.css", get(style))
        .route("/beheer/nunito.ttf", get(nunito))
        .route("/beheer/pixelify.ttf", get(pixelify))
        .route("/api/beheer/ik", post(ik))
        .route("/api/beheer/overzicht", post(overzicht))
        .route("/api/beheer/plekken", post(plekken))
        .route("/api/beheer/chat", post(chat))
        .route("/api/beheer/gesprekken", post(gesprekken))
        .route("/api/beheer/prive", post(prive))
        .route("/api/beheer/knopen", post(knopen))
        .route("/api/beheer/statistieken", post(statistieken))
        .route("/api/beheer/spelers", post(spelers))
        .route("/api/beheer/speler", post(speler))
        .route("/api/beheer/logboek", post(logboek))
        .route("/api/beheer/meldingen", post(meldingen))
        .route("/api/beheer/melding", post(melding))
        .route("/api/beheer/ban", post(ban))
        .route("/api/beheer/woordfilter", post(woordfilter))
        .route("/api/beheer/ai", post(ai))
        .route("/api/beheer/ai/pauze", post(ai_pauze))
        .route("/api/beheer/ai/spelregels", post(ai_spelregels))
        .route("/api/beheer/ai/sleutel", post(ai_sleutel))
        .route(
            "/api/beheer/ai/sleutel/intrekken",
            post(ai_sleutel_intrekken),
        )
        .route("/api/beheer/ai/terugdraaien", post(ai_terugdraaien))
        .route("/api/beheer/ai/mens/klaar", post(ai_mens_klaar))
        .route("/api/beheer/woordfilter/zet", post(woordfilter_zet))
        .route("/api/beheer/woordfilter/test", post(woordfilter_test))
        .with_state(Beheer { state, limits })
}

#[derive(Clone)]
struct Beheer {
    state: AppState,
    limits: std::sync::Arc<KeyedLimits<String>>,
}

fn page_response(body: &'static str, kind: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CONTENT_SECURITY_POLICY, CSP),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

async fn page() -> Response {
    page_response(PAGE, "text/html; charset=utf-8")
}

async fn script() -> Response {
    page_response(SCRIPT, "text/javascript; charset=utf-8")
}

async fn style() -> Response {
    page_response(STYLE, "text/css; charset=utf-8")
}

async fn nunito() -> Response {
    ([(header::CONTENT_TYPE, "font/ttf")], NUNITO).into_response()
}

async fn pixelify() -> Response {
    ([(header::CONTENT_TYPE, "font/ttf")], PIXELIFY).into_response()
}

/// Wat elke vraag meestuurt.
#[derive(Debug, Deserialize)]
struct Vraag {
    /// Ontbreekt of `null` wordt een lege token, en dat geeft netjes 401.
    #[serde(default, deserialize_with = "token_of_leeg")]
    token: String,
    #[serde(flatten)]
    rest: Value,
}

fn token_of_leeg<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

impl Vraag {
    fn str(&self, key: &str) -> Option<String> {
        self.rest
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(100).collect())
    }

    fn int(&self, key: &str) -> Option<i64> {
        self.rest.get(key).and_then(Value::as_i64)
    }
}

/// Een fout, als JSON `{fout}`.
fn fout(status: StatusCode, tekst: &str) -> Response {
    (status, Json(json!({ "fout": tekst }))).into_response()
}

fn intern(err: DbError) -> Response {
    tracing::error!(%err, "beheerpaneel");
    fout(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Er ging iets mis op de server.",
    )
}

/// Controleert token, rol en tempo; geeft de beheerder.
async fn beheerder(b: &Beheer, token: &str) -> Result<Account, Response> {
    let key: String = token.chars().take(64).collect();
    if !b.limits.allow(&key, Instant::now()) {
        return Err(fout(StatusCode::TOO_MANY_REQUESTS, "Even rustig aan."));
    }
    match b.state.db.account_for_token(token).await {
        Ok(Some(account)) if account.admin => Ok(account),
        Ok(Some(_)) => Err(fout(
            StatusCode::FORBIDDEN,
            "Alleen beheerders kunnen hier in.",
        )),
        Ok(None) => Err(fout(StatusCode::UNAUTHORIZED, "Log opnieuw in.")),
        Err(err) => Err(intern(err)),
    }
}

macro_rules! beheerder {
    ($b:expr, $v:expr) => {
        match beheerder(&$b, &$v.token).await {
            Ok(account) => account,
            Err(response) => return response,
        }
    };
}

macro_rules! of_fout {
    ($e:expr) => {
        match $e {
            Ok(value) => value,
            Err(err) => return intern(err.into()),
        }
    };
}

/// De naam van een plek, ook van een Pleinplek die niet in de database staat.
async fn room_name(db: &Db, id: i64) -> String {
    if let Some(def) = u64::try_from(id)
        .ok()
        .and_then(|id| builtin_room(RoomId(id)))
    {
        return def.info.name;
    }
    sqlx::query_as::<_, (String,)>("SELECT name FROM rooms WHERE id = ?")
        .bind(id)
        .fetch_optional(&db.pool)
        .await
        .ok()
        .flatten()
        .map_or_else(|| format!("Plek {id}"), |(name,)| name)
}

/// Het id van een account met deze naam (hoofdletters maken niet uit).
async fn user_by_name(db: &Db, name: &str) -> Result<Option<(i64, String)>, sqlx::Error> {
    sqlx::query_as("SELECT id, name FROM users WHERE name = ? COLLATE NOCASE")
        .bind(name)
        .fetch_optional(&db.pool)
        .await
}

fn begin_van_dag(now: i64, offset: i64) -> i64 {
    (now + offset).div_euclid(DAY) * DAY - offset
}

/// Verschil met UTC in seconden, uit de minuten die de browser geeft
/// (`getTimezoneOffset`: positief ten westen van Greenwich).
fn tz_offset(v: &Vraag) -> i64 {
    -v.int("tz").unwrap_or(-60).clamp(-14 * 60, 14 * 60) * 60
}

async fn ik(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    Json(json!({ "naam": account.name })).into_response()
}

async fn overzicht(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let now = unix_now();
    let vandaag = begin_van_dag(now, tz_offset(&v));
    let count = |sql: &'static str, since: i64| async move {
        sqlx::query_as::<_, (i64,)>(sql)
            .bind(since)
            .fetch_one(&db.pool)
            .await
            .map(|(n,)| n)
    };
    let spelers_vandaag = of_fout!(
        count(
            "SELECT COUNT(DISTINCT user_id) FROM events WHERE at >= ? AND user_id IS NOT NULL",
            vandaag
        )
        .await
    );
    let nieuw = of_fout!(
        count(
            "SELECT COUNT(*) FROM events WHERE kind = 'registreren' AND at >= ?",
            vandaag
        )
        .await
    );
    let chat = of_fout!(count("SELECT COUNT(*) FROM chat_lines WHERE at >= ?", vandaag).await);
    let gefilterd = of_fout!(
        count(
            "SELECT COUNT(*) FROM chat_lines WHERE at >= ? AND raw IS NOT NULL",
            vandaag
        )
        .await
    );
    let open = of_fout!(
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM reports WHERE handled_at IS NULL")
            .fetch_one(&db.pool)
            .await
    )
    .0;
    let (omloop, accounts): (i64, i64) = of_fout!(
        sqlx::query_as("SELECT COALESCE(SUM(knopen), 0), COUNT(*) FROM users")
            .fetch_one(&db.pool)
            .await
    );
    let erbij = of_fout!(
        count(
            "SELECT COALESCE(SUM(delta), 0) FROM transactions WHERE created_at >= ?",
            vandaag
        )
        .await
    );
    let mut drukst = Vec::new();
    for (id, n) in b.state.registry.busiest().into_iter().take(8) {
        let id = i64::try_from(id.0).unwrap_or(-1);
        drukst.push(json!({ "id": id, "naam": room_name(db, id).await, "bezoekers": n }));
    }
    let online24 = of_fout!(per_uur(db, now - DAY, tz_offset(&v)).await);
    let laatste = of_fout!(db.metingen(now - 300).await).pop();
    let log = of_fout!(log_rows(db, None, None, None, 8).await);
    Json(json!({
        "online": b.state.online(),
        "plekken": b.state.registry.running(),
        "spelersVandaag": spelers_vandaag,
        "nieuweAccounts": nieuw,
        "chatVandaag": chat,
        "gefilterdVandaag": gefilterd,
        "openMeldingen": open,
        "knopenInOmloop": omloop,
        "accounts": accounts,
        "knopenVandaag": erbij,
        "drukst": drukst,
        "onlinePerUur": online24,
        "server": laatste.map(|m| json!({
            "cpu": m.cpu_permille, "geheugenKb": m.rss_kb, "databaseKb": m.db_kb,
            "tickUs": m.tick_max_us, "op": m.at,
        })),
        "logboek": log,
    }))
    .into_response()
}

/// Het hoogste aantal spelers online per uur vanaf `since`, uit de metingen.
async fn per_uur(db: &Db, since: i64, offset: i64) -> Result<Vec<Value>, DbError> {
    let rows: Vec<(i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT (at + ?1) / 3600, MAX(online), SUM(chat), MAX(cpu_permille) FROM metrics \
         WHERE at >= ?2 GROUP BY (at + ?1) / 3600 ORDER BY 1",
    )
    .bind(offset)
    .bind(since)
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(uur, online, chat, cpu)| {
            json!({ "uur": (uur * 3600 - offset), "online": online, "chat": chat, "cpu": cpu })
        })
        .collect())
}

async fn plekken(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let since = unix_now() - DAY;
    let rows: Vec<(i64, String, i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT room_id, room_name, COUNT(*), MAX(at) FROM chat_lines WHERE at >= ? \
             GROUP BY room_id ORDER BY MAX(at) DESC LIMIT 100",
        )
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let live: BTreeMap<u64, u16> = b
        .state
        .registry
        .busiest()
        .into_iter()
        .map(|(id, n)| (id.0, n))
        .collect();
    let mut plekken: Vec<Value> = rows
        .into_iter()
        .map(|(id, naam, regels, laatst)| {
            let n = u64::try_from(id)
                .ok()
                .and_then(|id| live.get(&id).copied())
                .unwrap_or(0);
            json!({ "id": id, "naam": naam, "regels": regels, "laatst": laatst, "bezoekers": n })
        })
        .collect();
    for (&id, &n) in &live {
        let id = i64::try_from(id).unwrap_or(-1);
        if !plekken.iter().any(|p| p["id"] == id) {
            plekken.push(json!({ "id": id, "naam": room_name(db, id).await, "regels": 0, "laatst": Value::Null, "bezoekers": n }));
        }
    }
    Json(json!({ "plekken": plekken })).into_response()
}

fn chat_json(line: crate::inzicht::ChatLine) -> Value {
    json!({
        "id": line.id, "op": line.at, "plek": line.room_name, "plekId": line.room_id,
        "van": line.user_name, "soort": line.mode, "tegen": line.target_name,
        "tekst": line.text, "getypt": line.raw,
    })
}

async fn chat(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let before = v.int("voor");
    if let Some(zoek) = v.str("zoek") {
        let pattern = format!("%{}%", zoek.replace(['%', '_', '\\'], ""));
        type Row = (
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
        let rows: Vec<Row> = of_fout!(
            sqlx::query_as(
                "SELECT id, at, room_id, room_name, user_id, user_name, mode, target_name, text, raw \
                 FROM chat_lines WHERE (text LIKE ?1 OR raw LIKE ?1 OR user_name LIKE ?1) AND id < ?2 \
                 ORDER BY id DESC LIMIT ?3",
            )
            .bind(&pattern)
            .bind(before.unwrap_or(i64::MAX))
            .bind(MAX_ROWS)
            .fetch_all(&db.pool)
            .await
        );
        let pm: Vec<(i64, String, String, String, i64)> = of_fout!(
            sqlx::query_as(
                "SELECT pm.id, f.name, t.name, pm.text, pm.sent_at FROM private_messages pm \
                 JOIN users f ON f.id = pm.from_id JOIN users t ON t.id = pm.to_id \
                 WHERE pm.text LIKE ? ORDER BY pm.id DESC LIMIT 50",
            )
            .bind(&pattern)
            .fetch_all(&db.pool)
            .await
        );
        let lines: Vec<Value> = rows
            .into_iter()
            .rev()
            .map(|r| {
                chat_json(crate::inzicht::ChatLine {
                    id: r.0,
                    at: r.1,
                    room_id: r.2,
                    room_name: r.3,
                    user_id: r.4,
                    user_name: r.5,
                    mode: r.6,
                    target_name: r.7,
                    text: r.8,
                    raw: r.9,
                })
            })
            .collect();
        let prive: Vec<Value> = pm
            .into_iter()
            .map(|(id, van, aan, tekst, op)| json!({ "id": id, "van": van, "aan": aan, "tekst": tekst, "op": op }))
            .collect();
        return Json(json!({ "regels": lines, "prive": prive })).into_response();
    }
    let lines = if let Some(naam) = v.str("speler") {
        let Some((id, _)) = of_fout!(user_by_name(db, &naam).await) else {
            return fout(StatusCode::NOT_FOUND, "Die speler bestaat niet.");
        };
        of_fout!(db.user_chat(user_id(id), MAX_ROWS).await)
    } else {
        let room = v
            .int("plek")
            .and_then(|id| u64::try_from(id).ok())
            .unwrap_or(pixelplein_protocol::PLEIN_ID.0);
        of_fout!(db.room_chat(RoomId(room), before, MAX_ROWS).await)
    };
    let lines: Vec<Value> = lines.into_iter().map(chat_json).collect();
    Json(json!({ "regels": lines })).into_response()
}

async fn gesprekken(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let Some(naam) = v.str("speler") else {
        return fout(StatusCode::BAD_REQUEST, "Welke speler?");
    };
    let Some((id, naam)) = of_fout!(user_by_name(db, &naam).await) else {
        return fout(StatusCode::NOT_FOUND, "Die speler bestaat niet.");
    };
    let rows: Vec<(String, i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT u.name, COUNT(*), MAX(pm.sent_at) FROM private_messages pm \
             JOIN users u ON u.id = CASE WHEN pm.from_id = ?1 THEN pm.to_id ELSE pm.from_id END \
             WHERE pm.from_id = ?1 OR pm.to_id = ?1 GROUP BY u.id ORDER BY MAX(pm.sent_at) DESC",
        )
        .bind(id)
        .fetch_all(&db.pool)
        .await
    );
    let lijst: Vec<Value> = rows
        .into_iter()
        .map(|(met, berichten, laatst)| json!({ "met": met, "berichten": berichten, "laatst": laatst }))
        .collect();
    Json(json!({ "speler": naam, "gesprekken": lijst })).into_response()
}

async fn prive(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let db = &b.state.db;
    let (Some(a), Some(c)) = (v.str("a"), v.str("b")) else {
        return fout(StatusCode::BAD_REQUEST, "Welk gesprek?");
    };
    let (Some((a_id, a_naam)), Some((b_id, b_naam))) = (
        of_fout!(user_by_name(db, &a).await),
        of_fout!(user_by_name(db, &c).await),
    ) else {
        return fout(StatusCode::NOT_FOUND, "Die speler bestaat niet.");
    };
    let rows: Vec<(i64, i64, String, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT id, from_id, text, sent_at FROM private_messages \
             WHERE ((from_id = ?1 AND to_id = ?2) OR (from_id = ?2 AND to_id = ?1)) AND id < ?3 \
             ORDER BY id DESC LIMIT ?4",
        )
        .bind(a_id)
        .bind(b_id)
        .bind(v.int("voor").unwrap_or(i64::MAX))
        .bind(MAX_ROWS)
        .fetch_all(&db.pool)
        .await
    );
    // Inzage in een privégesprek staat in het logboek, één keer per opening.
    if v.int("voor").is_none() {
        db.log_moderation(&LogEntry {
            target: Some(user_id(a_id)),
            target_name: format!("{a_naam} en {b_naam}"),
            action: "inzage_prive",
            reason: "",
            minutes: None,
            room_name: String::new(),
            by: Some((account.id, account.name.clone())),
        })
        .await;
    }
    let berichten: Vec<Value> = rows
        .into_iter()
        .rev()
        .map(|(id, from, tekst, op)| {
            json!({ "id": id, "van": if from == a_id { &a_naam } else { &b_naam }, "tekst": tekst, "op": op })
        })
        .collect();
    Json(json!({ "a": a_naam, "b": b_naam, "berichten": berichten })).into_response()
}

/// De soort van een Knopenregel: alles voor de eerste `:`.
const SOORT: &str = "CASE WHEN instr(reason, ':') > 0 THEN substr(reason, 1, instr(reason, ':') - 1) ELSE reason END";

async fn knopen(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let offset = tz_offset(&v);
    let now = unix_now();
    let vandaag = begin_van_dag(now, offset);
    let speler = match v.str("speler") {
        Some(naam) => match of_fout!(user_by_name(db, &naam).await) {
            Some(found) => Some(found),
            None => return fout(StatusCode::NOT_FOUND, "Die speler bestaat niet."),
        },
        None => None,
    };
    let per_soort: Vec<(String, i64, i64)> = of_fout!(
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {SOORT}, SUM(delta), COUNT(*) FROM transactions WHERE created_at >= ? \
             GROUP BY 1 ORDER BY ABS(SUM(delta)) DESC"
        )))
        .bind(vandaag)
        .fetch_all(&db.pool)
        .await
    );
    let markt: Vec<(String, i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT substr(reason, 7), COUNT(*), -SUM(delta) FROM transactions \
             WHERE reason LIKE 'markt:%' AND created_at >= ? GROUP BY 1 ORDER BY 2 DESC LIMIT 10",
        )
        .bind(vandaag)
        .fetch_all(&db.pool)
        .await
    );
    let per_dag: Vec<(i64, i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT (created_at + ?1) / 86400, SUM(CASE WHEN delta > 0 THEN delta ELSE 0 END), \
             SUM(CASE WHEN delta < 0 THEN -delta ELSE 0 END) FROM transactions \
             WHERE created_at >= ?2 GROUP BY 1 ORDER BY 1",
        )
        .bind(offset)
        .bind(vandaag - 13 * DAY)
        .fetch_all(&db.pool)
        .await
    );
    let mutaties: Vec<(i64, String, i64, String, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT t.created_at, u.name, t.delta, t.reason, t.id FROM transactions t \
             JOIN users u ON u.id = t.user_id WHERE (?1 IS NULL OR t.user_id = ?1) AND t.id < ?2 \
             ORDER BY t.id DESC LIMIT ?3",
        )
        .bind(speler.as_ref().map(|(id, _)| *id))
        .bind(v.int("voor").unwrap_or(i64::MAX))
        .bind(MAX_ROWS)
        .fetch_all(&db.pool)
        .await
    );
    let rijkst: Vec<(String, i64)> = of_fout!(
        sqlx::query_as("SELECT name, knopen FROM users ORDER BY knopen DESC LIMIT 10")
            .fetch_all(&db.pool)
            .await
    );
    let opvallend = of_fout!(opvallend(db, now).await);
    let (omloop, accounts): (i64, i64) = of_fout!(
        sqlx::query_as("SELECT COALESCE(SUM(knopen), 0), COUNT(*) FROM users")
            .fetch_one(&db.pool)
            .await
    );
    Json(json!({
        "omloop": omloop,
        "accounts": accounts,
        "saldo": speler.as_ref().map(|_| Value::Null),
        "perSoort": per_soort.into_iter().map(|(s, som, n)| json!({ "soort": s, "som": som, "aantal": n })).collect::<Vec<_>>(),
        "markt": markt.into_iter().map(|(def, n, som)| json!({ "spul": def, "aantal": n, "som": som })).collect::<Vec<_>>(),
        "perDag": per_dag.into_iter().map(|(d, erbij, eraf)| json!({ "dag": d * DAY - offset, "erbij": erbij, "eraf": eraf })).collect::<Vec<_>>(),
        "mutaties": mutaties.into_iter().map(|(op, naam, delta, reden, id)| json!({ "op": op, "speler": naam, "delta": delta, "reden": reden, "id": id })).collect::<Vec<_>>(),
        "rijkst": rijkst.into_iter().map(|(naam, knopen)| json!({ "speler": naam, "knopen": knopen })).collect::<Vec<_>>(),
        "opvallend": opvallend,
    }))
    .into_response()
}

/// Wat bij de Knopen opvalt: veel ruilen naar één account vanaf nieuwe
/// accounts, en meer verdiend in een dag dan het spel toelaat.
async fn opvallend(db: &Db, now: i64) -> Result<Vec<Value>, DbError> {
    let mut out = Vec::new();
    let ruilers: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT u.name, COUNT(*), COUNT(DISTINCT ri.from_id) FROM ruil_items ri \
         JOIN ruilen r ON r.id = ri.ruil_id JOIN users u ON u.id = ri.to_id \
         JOIN users f ON f.id = ri.from_id \
         WHERE r.created_at >= ?1 AND f.created_at >= ?1 - 7 * 86400 \
         GROUP BY ri.to_id HAVING COUNT(DISTINCT ri.from_id) >= 3 ORDER BY 2 DESC LIMIT 5",
    )
    .bind(now - 7 * DAY)
    .fetch_all(&db.pool)
    .await?;
    for (naam, stuks, van) in ruilers {
        out.push(json!({
            "soort": "ruilen",
            "tekst": format!("{naam} kreeg deze week {stuks} stuks spul via ruilen van {van} nieuwe accounts. Mogelijk een tweede account."),
        }));
    }
    let verdieners: Vec<(String, i64)> = sqlx::query_as(
        "SELECT u.name, SUM(t.delta) FROM transactions t JOIN users u ON u.id = t.user_id \
         WHERE t.created_at >= ? AND t.delta > 0 AND t.reason NOT IN ('welkom', 'beheer') \
         GROUP BY t.user_id HAVING SUM(t.delta) > 400 ORDER BY 2 DESC LIMIT 5",
    )
    .bind(now - DAY)
    .fetch_all(&db.pool)
    .await?;
    for (naam, som) in verdieners {
        out.push(json!({
            "soort": "verdienen",
            "tekst": format!("{naam} verdiende de afgelopen 24 uur {som} Knopen; dat is meer dan het spel per dag geeft."),
        }));
    }
    Ok(out)
}

async fn statistieken(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let offset = tz_offset(&v);
    let dagen = v.int("dagen").unwrap_or(30).clamp(1, 366);
    let now = unix_now();
    let since = begin_van_dag(now, offset) - (dagen - 1) * DAY;
    let spelers: Vec<(i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT (at + ?1) / 86400, COUNT(DISTINCT user_id) FROM events \
             WHERE at >= ?2 AND user_id IS NOT NULL GROUP BY 1 ORDER BY 1",
        )
        .bind(offset)
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let nieuw: Vec<(i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT (at + ?1) / 86400, COUNT(*) FROM events WHERE kind = 'registreren' \
             AND at >= ?2 GROUP BY 1 ORDER BY 1",
        )
        .bind(offset)
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let terug = |na: i64, tot: i64| {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT COUNT(*), COALESCE(SUM(EXISTS(SELECT 1 FROM events e WHERE e.user_id = r.user_id \
             AND e.at >= r.at + ?1 AND e.at < r.at + ?2)), 0) FROM events r \
             WHERE r.kind = 'registreren' AND r.at >= ?3 AND r.at < ?4",
        )
        .bind(na)
        .bind(tot)
        .bind(since)
        .bind(now - tot)
        .fetch_one(&db.pool)
    };
    let dag2 = of_fout!(terug(DAY, 2 * DAY).await);
    let week = of_fout!(terug(7 * DAY, 8 * DAY).await);
    let maand = of_fout!(terug(30 * DAY, 31 * DAY).await);
    let uren: Vec<(i64, i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT ((at + ?1) / 86400 + 3) % 7, ((at + ?1) / 3600) % 24, COUNT(*) FROM events \
             WHERE kind = 'bezoek' AND at >= ?2 GROUP BY 1, 2",
        )
        .bind(offset)
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let plekken_rows: Vec<(i64, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT room_id, COUNT(*) FROM events WHERE kind = 'bezoek' AND at >= ? \
             AND room_id IS NOT NULL GROUP BY room_id ORDER BY 2 DESC LIMIT 10",
        )
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let mut plekken = Vec::new();
    for (id, n) in plekken_rows {
        plekken.push(json!({ "naam": room_name(db, id).await, "bezoeken": n }));
    }
    let spul: Vec<(String, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT substr(reason, 7), COUNT(*) FROM transactions WHERE reason LIKE 'markt:%' \
             AND created_at >= ? GROUP BY 1 ORDER BY 2 DESC LIMIT 10",
        )
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let spellen: Vec<(String, i64)> = of_fout!(
        sqlx::query_as(
            "SELECT reason, COUNT(*) FROM transactions WHERE reason IN ('kleurvlak', 'quiz', \
             'stoelendans') AND created_at >= ? GROUP BY 1 ORDER BY 2 DESC",
        )
        .bind(since)
        .fetch_all(&db.pool)
        .await
    );
    let metingen = of_fout!(per_uur(db, now - 7 * DAY, offset).await);
    let laatste = of_fout!(db.metingen(now - 2 * DAY).await);
    let tick_max = laatste.iter().map(|m| m.tick_max_us).max().unwrap_or(0);
    let piek = laatste.iter().map(|m| m.messages).max().unwrap_or(0);
    let nu = laatste.last();
    let pct = |(n, k): (i64, i64)| {
        if n == 0 {
            Value::Null
        } else {
            json!(k * 100 / n)
        }
    };
    Json(json!({
        "dagen": dagen,
        "spelersPerDag": spelers.into_iter().map(|(d, n)| json!({ "dag": d * DAY - offset, "spelers": n })).collect::<Vec<_>>(),
        "nieuwPerDag": nieuw.into_iter().map(|(d, n)| json!({ "dag": d * DAY - offset, "nieuw": n })).collect::<Vec<_>>(),
        "terug": { "dag2": pct(dag2), "week": pct(week), "maand": pct(maand) },
        "uren": uren.into_iter().map(|(wd, h, n)| json!([wd, h, n])).collect::<Vec<_>>(),
        "plekken": plekken,
        "spul": spul.into_iter().map(|(s, n)| json!({ "spul": s, "aantal": n })).collect::<Vec<_>>(),
        "spellen": spellen.into_iter().map(|(s, n)| json!({ "spel": s, "gewonnen": n })).collect::<Vec<_>>(),
        "metingen": metingen,
        "server": {
            "cpu": nu.map(|m| m.cpu_permille),
            "geheugenKb": nu.map(|m| m.rss_kb),
            "databaseKb": nu.map(|m| m.db_kb),
            "tickMaxUs": tick_max,
            "berichtenPiek": piek,
        },
    }))
    .into_response()
}

async fn spelers(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let zoek = v.str("zoek").unwrap_or_default();
    let pattern = format!("%{}%", zoek.replace(['%', '_', '\\'], ""));
    let rows: Vec<(i64, String, i64, Option<i64>, String)> = of_fout!(
        sqlx::query_as(
            "SELECT id, name, created_at, banned_until, role FROM users WHERE name LIKE ? \
             ORDER BY name COLLATE NOCASE LIMIT 50",
        )
        .bind(&pattern)
        .fetch_all(&db.pool)
        .await
    );
    let now = unix_now();
    let lijst: Vec<Value> = rows
        .into_iter()
        .map(|(id, naam, sinds, ban, rol)| {
            json!({
                "naam": naam, "sinds": sinds, "rol": rol,
                "online": b.state.presence.is_online(user_id(id)),
                "geband": ban.filter(|&t| t > now),
            })
        })
        .collect();
    Json(json!({ "spelers": lijst })).into_response()
}

/// Een e-mailadres half verborgen: `d•••••@gmail.com`.
fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((name, domain)) => {
            let first: String = name.chars().take(1).collect();
            format!("{first}•••••@{domain}")
        }
        None => "•••••".to_owned(),
    }
}

async fn speler(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let Some(naam) = v.str("naam") else {
        return fout(StatusCode::BAD_REQUEST, "Welke speler?");
    };
    type Row = (
        i64,
        String,
        i64,
        Option<i64>,
        String,
        i64,
        Option<String>,
        String,
    );
    let row: Option<Row> = of_fout!(
        sqlx::query_as(
            "SELECT id, name, created_at, banned_until, role, knopen, email, zin FROM users \
             WHERE name = ? COLLATE NOCASE",
        )
        .bind(&naam)
        .fetch_optional(&db.pool)
        .await
    );
    let Some((id, naam, sinds, ban, rol, knopen, email, zin)) = row else {
        return fout(StatusCode::NOT_FOUND, "Die speler bestaat niet.");
    };
    let (laatst,): (Option<i64>,) = of_fout!(
        sqlx::query_as(
            "SELECT MAX(at) FROM events WHERE user_id = ? AND kind IN ('inloggen', 'bezoek')"
        )
        .bind(id)
        .fetch_one(&db.pool)
        .await
    );
    let plekken: Vec<(i64, String)> = of_fout!(
        sqlx::query_as("SELECT id, name FROM rooms WHERE owner_id = ? ORDER BY id")
            .bind(id)
            .fetch_all(&db.pool)
            .await
    );
    let over: Vec<(i64, String, String, String, i64, Option<i64>)> = of_fout!(
        sqlx::query_as(
            "SELECT id, reporter_name, reason, room_name, created_at, handled_at FROM reports \
             WHERE target_id = ? ORDER BY id DESC LIMIT 50",
        )
        .bind(id)
        .fetch_all(&db.pool)
        .await
    );
    let (door,): (i64,) = of_fout!(
        sqlx::query_as("SELECT COUNT(*) FROM reports WHERE reporter_id = ?")
            .bind(id)
            .fetch_one(&db.pool)
            .await
    );
    let vrienden: (i64,) = of_fout!(
        sqlx::query_as("SELECT COUNT(*) FROM buren WHERE user_id = ?")
            .bind(id)
            .fetch_one(&db.pool)
            .await
    );
    let log = of_fout!(log_rows(db, Some(id), None, None, 50).await);
    let now = unix_now();
    let user = user_id(id);
    Json(json!({
        "naam": naam,
        "sinds": sinds,
        "rol": rol,
        "knopen": knopen,
        "email": email.as_deref().map(mask_email),
        "zin": zin,
        "online": b.state.presence.is_online(user),
        "gedemptMinuten": b.state.registry.automod().muted(user, Instant::now()).map(|d| d.as_secs().div_ceil(60)),
        "geband": ban.filter(|&t| t > now),
        "laatst": laatst,
        "plekken": plekken.into_iter().map(|(id, naam)| json!({ "id": id, "naam": naam })).collect::<Vec<_>>(),
        "meldingenOver": over.into_iter().map(|(id, door, reden, plek, op, af)| json!({ "id": id, "door": door, "reden": reden, "plek": plek, "op": op, "afgehandeld": af })).collect::<Vec<_>>(),
        "meldingenDoor": door,
        "vrienden": vrienden.0,
        "logboek": log,
    }))
    .into_response()
}

/// Regels uit het moderatielogboek, nieuwste eerst.
async fn log_rows(
    db: &Db,
    over: Option<i64>,
    door: Option<&str>,
    voor: Option<i64>,
    limit: u32,
) -> Result<Vec<Value>, DbError> {
    type Row = (
        i64,
        i64,
        String,
        String,
        String,
        Option<i64>,
        String,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, created_at, target_name, action, reason, minutes, room_name, by_name \
         FROM moderation_log WHERE (?1 IS NULL OR target_id = ?1) \
         AND (?2 IS NULL OR (?2 = '' AND by_name = '') OR (?2 <> '' AND by_name = ?2)) \
         AND id < ?3 ORDER BY id DESC LIMIT ?4",
    )
    .bind(over)
    .bind(door)
    .bind(voor.unwrap_or(i64::MAX))
    .bind(limit)
    .fetch_all(&db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, op, over, wat, waarom, minuten, plek, door)| {
            json!({ "id": id, "op": op, "over": over, "wat": wat, "waarom": waarom, "minuten": minuten, "plek": plek, "door": door })
        })
        .collect())
}

async fn logboek(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    let over = match v.str("speler") {
        Some(naam) => match of_fout!(user_by_name(db, &naam).await) {
            Some((id, _)) => Some(id),
            None => return Json(json!({ "regels": [] })).into_response(),
        },
        None => None,
    };
    // `door`: een naam, of "automatisch" voor wat de server zelf deed.
    let door = v
        .str("door")
        .map(|d| if d == "automatisch" { String::new() } else { d });
    let rows = of_fout!(log_rows(db, over, door.as_deref(), v.int("voor"), MAX_ROWS).await);
    Json(json!({ "regels": rows })).into_response()
}

async fn meldingen(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let reports = of_fout!(b.state.db.open_reports().await);
    let lijst: Vec<Value> = reports
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id, "door": r.reporter, "over": r.target, "plek": r.room,
                "reden": format!("{:?}", r.reason).to_lowercase(), "chat": r.chat, "op": r.at,
            })
        })
        .collect();
    Json(json!({ "meldingen": lijst })).into_response()
}

async fn melding(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let Some(id) = v.int("id").and_then(|id| u64::try_from(id).ok()) else {
        return fout(StatusCode::BAD_REQUEST, "Welke melding?");
    };
    let db = &b.state.db;
    if !of_fout!(db.handle_report(id, account.id).await) {
        return fout(StatusCode::NOT_FOUND, "Die melding is al afgehandeld.");
    }
    db.log_moderation(&LogEntry {
        target: None,
        target_name: String::new(),
        action: "melding_afgehandeld",
        reason: "",
        minutes: None,
        room_name: String::new(),
        by: Some((account.id, account.name.clone())),
    })
    .await;
    Json(json!({ "ok": true })).into_response()
}

/// Een ban voor "altijd": tot het jaar 9999.
const ALTIJD: i64 = 253_402_300_799;

async fn ban(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let db = &b.state.db;
    let Some(naam) = v.str("naam") else {
        return fout(StatusCode::BAD_REQUEST, "Wie?");
    };
    let Some((id, naam)) = of_fout!(user_by_name(db, &naam).await) else {
        return fout(StatusCode::NOT_FOUND, "Die speler bestaat niet.");
    };
    let user = user_id(id);
    if user == account.id {
        return fout(StatusCode::BAD_REQUEST, "Jezelf bannen kan niet.");
    }
    // 0: opheffen, -1: altijd, anders een aantal dagen (hoogstens een jaar).
    let dagen = v.int("dagen").unwrap_or(0);
    if !(-1..=365).contains(&dagen) {
        return fout(
            StatusCode::BAD_REQUEST,
            "Kies 1 tot 365 dagen, altijd, of opheffen.",
        );
    }
    let until = match dagen {
        0 => None,
        -1 => Some(ALTIJD),
        d => Some(unix_now().saturating_add(d * DAY)),
    };
    of_fout!(db.ban_account(user, until).await);
    if until.is_some() {
        b.state.presence.send(
            user,
            ServerMsg::Error {
                code: ErrorCode::BannedEverywhere,
                message: pixelplein_tekst::Tekst::BeheerderHeeftVerbannenPixelplein
                    .tekst()
                    .to_owned(),
            },
        );
    }
    let notitie = v.str("notitie").unwrap_or_default();
    db.log_moderation(&LogEntry {
        target: Some(user),
        target_name: naam.clone(),
        action: if until.is_some() {
            "ban_overal"
        } else {
            "ban_opgeheven"
        },
        reason: if notitie.is_empty() {
            ""
        } else {
            "beheerpaneel"
        },
        minutes: match dagen {
            d if d > 0 => u64::try_from(d * 24 * 60).ok(),
            _ => None,
        },
        room_name: String::new(),
        by: Some((account.id, account.name.clone())),
    })
    .await;
    tracing::info!(by = %account.id, target = %user, dagen, "ban via het beheerpaneel");
    Json(json!({ "ok": true, "naam": naam, "tot": until })).into_response()
}

async fn woordfilter(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let filter = &b.state.filter;
    let aangepast = of_fout!(b.state.db.filterwoorden().await);
    let uit: std::collections::HashSet<&str> = aangepast
        .iter()
        .filter(|w| w.soort == "uit")
        .map(|w| w.regel.as_str())
        .collect();
    let vast: Vec<Value> = filter
        .vaste_regels()
        .into_iter()
        .map(|regel| json!({ "regel": regel, "aan": !uit.contains(regel.as_str()) }))
        .collect();
    let van = |soort: &str| -> Vec<&crate::filterbeheer::Filterwoord> {
        aangepast.iter().filter(|w| w.soort == soort).collect()
    };
    Json(json!({
        "vast": vast,
        "erbij": van("erbij"),
        "uit": van("uit"),
        "voorstellen": van("voorstel"),
    }))
    .into_response()
}

/// Past één regel aan. `doe` is `erbij` (ook: voorstel aannemen), `weg`
/// (een woord erbij weghalen), `uit` en `aan` (een regel van de vaste
/// lijst) of `afwijzen` (een voorstel).
async fn woordfilter_zet(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    // Woorden erbij en voorstellen bewaren we zoals getypt (klein), zodat
    // ze herkenbaar blijven; regels van de vaste lijst staan genormaliseerd.
    let getypt = v.str("regel").unwrap_or_default().to_lowercase();
    let Some(genormaliseerd) = crate::filter::lijstregel(&getypt) else {
        return fout(StatusCode::BAD_REQUEST, "Welk woord?");
    };
    let filter = &b.state.filter;
    let db = &b.state.db;
    let vast = filter.in_vaste_lijst(&genormaliseerd);
    let doe = v.str("doe");
    let regel = match doe.as_deref() {
        Some("uit" | "aan") => genormaliseerd,
        _ => getypt,
    };
    let (actie, gelukt) = match doe.as_deref() {
        Some("erbij") if vast => {
            return fout(
                StatusCode::CONFLICT,
                "Dat woord staat al in de vaste lijst.",
            );
        }
        Some("erbij") => {
            of_fout!(db.zet_filterwoord(&regel, "erbij", "", &account.name).await);
            ("filter_erbij", true)
        }
        Some("weg") => (
            "filter_weg",
            of_fout!(db.wis_filterwoord(&regel, "erbij").await),
        ),
        Some("uit") if !vast => {
            return fout(
                StatusCode::NOT_FOUND,
                "Dat woord staat niet in de vaste lijst.",
            );
        }
        Some("uit") => {
            of_fout!(db.zet_filterwoord(&regel, "uit", "", &account.name).await);
            ("filter_uit", true)
        }
        Some("aan") => (
            "filter_aan",
            of_fout!(db.wis_filterwoord(&regel, "uit").await),
        ),
        Some("afwijzen") => (
            "filter_voorstel_af",
            of_fout!(db.wis_filterwoord(&regel, "voorstel").await),
        ),
        _ => return fout(StatusCode::BAD_REQUEST, "Wat moet er met dat woord?"),
    };
    if !gelukt {
        return fout(StatusCode::NOT_FOUND, "Dat woord stond er niet zo in.");
    }
    of_fout!(crate::filterbeheer::herlaad(db, filter).await);
    db.log_moderation(&LogEntry {
        target: None,
        target_name: regel,
        action: actie,
        reason: "",
        minutes: None,
        room_name: String::new(),
        by: Some((account.id, account.name.clone())),
    })
    .await;
    Json(json!({ "ok": true })).into_response()
}

/// Wat het filter met een stukje tekst doet, zonder iets te bewaren.
async fn woordfilter_test(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let tekst: String = v
        .rest
        .get("tekst")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
        .take(500)
        .collect();
    let filter = &b.state.filter;
    Json(json!({
        "gefilterd": filter.censor(&tekst),
        "treffer": filter.eerste_treffer(&tekst),
        "naam_geweigerd": filter.catches_name(&tekst),
    }))
    .into_response()
}

async fn log_ai(db: &Db, account: &Account, actie: &'static str) {
    db.log_moderation(&LogEntry {
        target: None,
        target_name: String::new(),
        action: actie,
        reason: "",
        minutes: None,
        room_name: String::new(),
        by: Some((account.id, account.name.clone())),
    })
    .await;
}

async fn ai(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    beheerder!(b, v);
    let db = &b.state.db;
    Json(json!({
        "gepauzeerd": of_fout!(db.ai_gepauzeerd().await),
        "spelregels": of_fout!(db.ai_spelregels().await),
        "standaard": crate::aimod::STANDAARD_SPELREGELS,
        "sleutels": of_fout!(db.ai_sleutels().await),
        "acties": of_fout!(db.ai_acties(100).await),
        "mens": of_fout!(db.voor_een_mens().await),
        "dit_uur": of_fout!(db.ai_acties_laatste_uur().await),
        "per_uur": crate::aimod::MAX_ACTIES_PER_UUR,
    }))
    .into_response()
}

async fn ai_pauze(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let pauze = v.rest.get("pauze").and_then(Value::as_bool).unwrap_or(true);
    of_fout!(b.state.db.zet_ai_pauze(pauze).await);
    log_ai(
        &b.state.db,
        &account,
        if pauze { "ai_pauze" } else { "ai_hervat" },
    )
    .await;
    Json(json!({ "ok": true })).into_response()
}

async fn ai_spelregels(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let regels = v
        .rest
        .get("regels")
        .and_then(Value::as_str)
        .unwrap_or_default();
    of_fout!(b.state.db.zet_ai_spelregels(regels).await);
    log_ai(&b.state.db, &account, "ai_spelregels").await;
    Json(json!({ "ok": true })).into_response()
}

async fn ai_sleutel(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let sleutel = of_fout!(b.state.db.maak_ai_sleutel(account.id, &account.name).await);
    log_ai(&b.state.db, &account, "ai_sleutel_gemaakt").await;
    Json(json!({ "sleutel": sleutel })).into_response()
}

async fn ai_sleutel_intrekken(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let Some(id) = v.int("id") else {
        return fout(StatusCode::BAD_REQUEST, "Welke sleutel?");
    };
    if !of_fout!(b.state.db.trek_ai_sleutel_in(id).await) {
        return fout(
            StatusCode::NOT_FOUND,
            "Die sleutel is er niet, of al ingetrokken.",
        );
    }
    log_ai(&b.state.db, &account, "ai_sleutel_ingetrokken").await;
    Json(json!({ "ok": true })).into_response()
}

async fn ai_terugdraaien(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let Some(id) = v.int("id") else {
        return fout(StatusCode::BAD_REQUEST, "Welke actie?");
    };
    match crate::aimod::terugdraaien(&b.state, id, (account.id, &account.name)).await {
        Ok(tekst) => Json(json!({ "ok": true, "tekst": tekst })).into_response(),
        Err(crate::aimod::Geweigerd::Nee(tekst)) => fout(StatusCode::CONFLICT, &tekst),
        Err(crate::aimod::Geweigerd::Db(err)) => intern(err),
    }
}

async fn ai_mens_klaar(State(b): State<Beheer>, Json(v): Json<Vraag>) -> Response {
    let account = beheerder!(b, v);
    let Some(id) = v.int("id") else {
        return fout(StatusCode::BAD_REQUEST, "Welke?");
    };
    if !of_fout!(b.state.db.voor_een_mens_klaar(id, &account.name).await) {
        return fout(StatusCode::NOT_FOUND, "Die is er niet, of al klaar.");
    }
    Json(json!({ "ok": true })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_half_hidden() {
        assert_eq!(mask_email("donder@gmail.com"), "d•••••@gmail.com");
        assert_eq!(mask_email("raar"), "•••••");
    }

    #[test]
    fn days_start_at_local_midnight() {
        // 9 december 2026 17:00 UTC is 18:00 in Amsterdam; de dag begon
        // daar om 23:00 UTC de avond ervoor.
        let now = 1_796_835_600;
        let offset = 3600;
        let start = begin_van_dag(now, offset);
        assert_eq!((start + offset) % DAY, 0);
        assert!(now - start < DAY);
    }
}
