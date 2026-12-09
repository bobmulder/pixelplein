//! Het MCP-endpoint voor de AI-moderator: `POST /mcp`, JSON-RPC 2.0 zoals
//! het Model Context Protocol (streamable HTTP, alleen gewone JSON-antwoorden).
//!
//! Binnenkomen gaat met `Authorization: Bearer ppai_...`, een sleutel die
//! een beheerder in het beheerpaneel maakt. Wat de AI mag en de grenzen
//! daarvan staan in [`crate::aimod`]; hier staan de tools en het lezen.
//!
//! Privégesprekken leest de AI alleen rond een melding: in [`lees_melding`]
//! de berichten tussen melder en gemelde, een uur voor tot een uur na de
//! melding. Dat lezen komt in het logboek.

use std::time::{Duration, Instant};

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use pixelplein_protocol::RoomId;
use serde_json::{Value, json};

use crate::AppState;
use crate::aimod::{self, Ai, Geweigerd};
use crate::db::{Db, DbError, unix_now, user_id};
use crate::limits::KeyedLimits;
use crate::moderatie::LogEntry;

/// Het adres van het endpoint.
pub const MCP_PATH: &str = "/mcp";

/// De versie van het protocol die we spreken als de client niets zegt.
const PROTOCOL: &str = "2025-06-18";
const PROTOCOLLEN: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Vragen per minuut per sleutel.
const VRAGEN_PER_MINUUT: usize = 120;

/// Hoe ver rond een melding de AI chat en privéberichten ziet.
const VOOR_MELDING: i64 = 15 * 60;
const NA_MELDING: i64 = 5 * 60;
const PRIVE_RAND: i64 = 60 * 60;

#[derive(Clone)]
struct Mcp {
    state: AppState,
    limits: std::sync::Arc<KeyedLimits<String>>,
}

/// De route van het endpoint.
pub fn routes(state: AppState) -> Router {
    let limits = std::sync::Arc::new(KeyedLimits::new(
        VRAGEN_PER_MINUUT,
        Duration::from_secs(60),
        1_000,
    ));
    Router::new()
        .route(MCP_PATH, post(mcp).get(alleen_post).delete(alleen_post))
        .with_state(Mcp { state, limits })
}

async fn alleen_post() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "POST")]).into_response()
}

fn rpc_fout(id: Value, code: i64, tekst: &str) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": tekst } }))
        .into_response()
}

fn rpc_ok(id: Value, result: Value) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
}

async fn mcp(State(m): State<Mcp>, headers: HeaderMap, body: String) -> Response {
    let sleutel = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or_default()
        .trim()
        .to_owned();
    if !m
        .limits
        .allow(&sleutel.chars().take(64).collect(), Instant::now())
    {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let namens = match m.state.db.ai_sleutel_geldig(&sleutel).await {
        Ok(Some(namens)) => namens,
        Ok(None) => {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Bearer")],
            )
                .into_response();
        }
        Err(err) => {
            tracing::error!(%err, "mcp: sleutel controleren");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let Ok(vraag) = serde_json::from_str::<Value>(&body) else {
        return rpc_fout(Value::Null, -32700, "Geen geldige JSON.");
    };
    if vraag.is_array() {
        return rpc_fout(Value::Null, -32600, "Stuur één vraag tegelijk.");
    }
    let methode = vraag["method"].as_str().unwrap_or_default();
    let Some(id) = vraag.get("id").cloned() else {
        // Een notificatie (zoals notifications/initialized): geen antwoord.
        return StatusCode::ACCEPTED.into_response();
    };
    let params = vraag.get("params").cloned().unwrap_or(Value::Null);
    match methode {
        "initialize" => {
            let gevraagd = params["protocolVersion"].as_str().unwrap_or(PROTOCOL);
            let versie = if PROTOCOLLEN.contains(&gevraagd) {
                gevraagd
            } else {
                PROTOCOL
            };
            let regels = m
                .state
                .db
                .ai_spelregels()
                .await
                .unwrap_or_else(|_| aimod::STANDAARD_SPELREGELS.to_owned());
            rpc_ok(
                id,
                json!({
                    "protocolVersion": versie,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "pixelplein-moderatie", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": format!("Je bent de moderator van Pixelplein. Begin met open_meldingen. Spelregels:\n\n{regels}"),
                }),
            )
        }
        "ping" => rpc_ok(id, json!({})),
        "tools/list" => rpc_ok(id, json!({ "tools": tools() })),
        "tools/call" => {
            let naam = params["name"].as_str().unwrap_or_default().to_owned();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let ai = Ai { namens };
            match roep(&m.state, ai, &naam, &args).await {
                Ok(uit) => rpc_ok(id, tool_uit(&uit, false)),
                Err(Geweigerd::Nee(tekst)) => rpc_ok(id, tool_uit(&json!(tekst), true)),
                Err(Geweigerd::Db(err)) => {
                    tracing::error!(%err, tool = %naam, "mcp");
                    rpc_ok(id, tool_uit(&json!("Er ging iets mis op de server."), true))
                }
            }
        }
        _ => rpc_fout(id, -32601, "Die methode ken ik niet."),
    }
}

fn tool_uit(uit: &Value, fout: bool) -> Value {
    let tekst = match uit {
        Value::String(s) => s.clone(),
        anders => serde_json::to_string_pretty(anders).unwrap_or_default(),
    };
    json!({ "content": [{ "type": "text", "text": tekst }], "isError": fout })
}

fn tool(naam: &str, uitleg: &str, velden: Value, nodig: &[&str]) -> Value {
    json!({
        "name": naam,
        "description": uitleg,
        "inputSchema": { "type": "object", "properties": velden, "required": nodig },
    })
}

/// De tools die de AI krijgt.
fn tools() -> Vec<Value> {
    let naam = json!({ "type": "string", "description": "De naam van de speler." });
    let reden = json!({ "type": "string", "description": "Waarom, in één zin. Komt in het logboek en (bij dempen en bannen) bij de speler." });
    let melding = json!({ "type": "integer", "description": "De melding waar dit bij hoort, als die er is." });
    vec![
        tool(
            "spelregels",
            "De spelregels waar je je aan houdt. Lees ze aan het begin.",
            json!({}),
            &[],
        ),
        tool(
            "open_meldingen",
            "De meldingen die nog open staan, nieuwste eerst.",
            json!({}),
            &[],
        ),
        tool(
            "lees_melding",
            "Eén melding met alles wat erbij hoort: de chat in de plek rond dat moment, privéberichten tussen melder en gemelde rond dat moment, eerdere stappen tegen de gemelde, en hoe vaak de melder al meldde.",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "lees_chat",
            "Chat in een plek, nieuwste 100 regels (of die vóór regel `voor`).",
            json!({ "plek": { "type": "integer", "description": "Het nummer van de plek." }, "voor": { "type": "integer" } }),
            &["plek"],
        ),
        tool(
            "speler",
            "Wat we van een speler weten: sinds wanneer, online, ban, meldingen over en door hem, stappen in het logboek en zijn laatste chat in plekken.",
            json!({ "naam": naam }),
            &["naam"],
        ),
        tool(
            "meldingen_door",
            "De meldingen die een speler deed, met wat ermee gebeurde: om te zien of iemand vaak onterecht meldt.",
            json!({ "naam": naam }),
            &["naam"],
        ),
        tool(
            "logboek",
            "Het moderatielogboek, nieuwste 100 regels, eventueel alleen over één speler.",
            json!({ "speler": { "type": "string" } }),
            &[],
        ),
        tool(
            "gastenboek",
            "De berichten in het gastenboek van een plek, met hun nummer.",
            json!({ "plek": { "type": "integer" } }),
            &["plek"],
        ),
        tool(
            "statistieken",
            "Hoe druk het is: online nu, chat en meldingen vandaag, en hoeveel acties je dit uur nog mag.",
            json!({}),
            &[],
        ),
        tool(
            "waarschuw",
            "Stuur een speler die online is een waarschuwing.",
            json!({ "naam": naam, "tekst": { "type": "string", "description": "De waarschuwing, vriendelijk en duidelijk." }, "reden": reden, "melding": melding }),
            &["naam", "tekst", "reden"],
        ),
        tool(
            "demp",
            "Demp een speler overal: hij kan dan niet chatten. 1 tot 1440 minuten.",
            json!({ "naam": naam, "minuten": { "type": "integer", "minimum": 1, "maximum": aimod::MAX_DEMP_MINUTEN }, "reden": reden, "melding": melding }),
            &["naam", "minuten", "reden"],
        ),
        tool(
            "ban",
            "Ban een speler uit heel Pixelplein, 1 tot 7 dagen. Alleen bij ernstige of herhaalde overtredingen.",
            json!({ "naam": naam, "dagen": { "type": "integer", "minimum": 1, "maximum": aimod::MAX_BAN_DAGEN }, "reden": reden, "melding": melding }),
            &["naam", "dagen", "reden"],
        ),
        tool(
            "melding_afhandelen",
            "Sluit een melding, met of zonder actie. Zeg wat de uitkomst is.",
            json!({ "id": { "type": "integer" }, "uitkomst": { "type": "string", "description": "Wat je besloot, in één zin." } }),
            &["id", "uitkomst"],
        ),
        tool(
            "wis_gastenboekbericht",
            "Wis een bericht uit het gastenboek van een plek.",
            json!({ "plek": { "type": "integer" }, "bericht": { "type": "integer" }, "reden": reden, "melding": melding }),
            &["plek", "bericht", "reden"],
        ),
        tool(
            "naar_mens",
            "Leg iets bij een mens neer: bij twijfel, gevaar, persoonlijke gegevens, iets buiten de regels, of wat je niet mag. Werkt ook als je gepauzeerd bent.",
            json!({ "onderwerp": { "type": "string" }, "samenvatting": { "type": "string", "description": "Wat er speelt en wat je zou adviseren." }, "melding": melding }),
            &["onderwerp", "samenvatting"],
        ),
        tool(
            "stel_filterwoord_voor",
            "Stel een woord voor het woordfilter voor dat je vaak ziet; een beheerder beslist. Met * erachter: alles wat zo begint.",
            json!({ "woord": { "type": "string" }, "reden": reden }),
            &["woord", "reden"],
        ),
    ]
}

fn tekst(args: &Value, veld: &str) -> String {
    args[veld].as_str().unwrap_or_default().trim().to_owned()
}

fn getal(args: &Value, veld: &str) -> Option<i64> {
    args[veld]
        .as_i64()
        .or_else(|| args[veld].as_str().and_then(|s| s.trim().parse().ok()))
}

fn nodig(args: &Value, veld: &str) -> Result<i64, Geweigerd> {
    getal(args, veld).ok_or_else(|| Geweigerd::Nee(format!("Geef {veld} mee, als getal.")))
}

async fn roep(state: &AppState, ai: Ai, naam: &str, args: &Value) -> Result<Value, Geweigerd> {
    let db = &state.db;
    let melding = getal(args, "melding");
    let klaar = |s: String| Ok(Value::String(s));
    match naam {
        "spelregels" => Ok(Value::String(db.ai_spelregels().await?)),
        "open_meldingen" => open_meldingen(db).await,
        "lees_melding" => lees_melding(state, ai, nodig(args, "id")?).await,
        "lees_chat" => lees_chat(db, nodig(args, "plek")?, getal(args, "voor")).await,
        "speler" => speler(state, &tekst(args, "naam")).await,
        "meldingen_door" => meldingen_door(db, &tekst(args, "naam")).await,
        "logboek" => logboek(db, &tekst(args, "speler")).await,
        "gastenboek" => gastenboek(db, nodig(args, "plek")?).await,
        "statistieken" => statistieken(state).await,
        "waarschuw" => klaar(
            aimod::waarschuw(
                state,
                ai,
                &tekst(args, "naam"),
                &tekst(args, "tekst"),
                &tekst(args, "reden"),
                melding,
            )
            .await?,
        ),
        "demp" => klaar(
            aimod::demp(
                state,
                ai,
                &tekst(args, "naam"),
                nodig(args, "minuten")?,
                &tekst(args, "reden"),
                melding,
            )
            .await?,
        ),
        "ban" => klaar(
            aimod::ban(
                state,
                ai,
                &tekst(args, "naam"),
                nodig(args, "dagen")?,
                &tekst(args, "reden"),
                melding,
            )
            .await?,
        ),
        "melding_afhandelen" => klaar(
            aimod::melding_afhandelen(state, ai, nodig(args, "id")?, &tekst(args, "uitkomst"))
                .await?,
        ),
        "wis_gastenboekbericht" => klaar(
            aimod::wis_gastenboekbericht(
                state,
                ai,
                nodig(args, "plek")?,
                nodig(args, "bericht")?,
                &tekst(args, "reden"),
                melding,
            )
            .await?,
        ),
        "naar_mens" => {
            let onderwerp = tekst(args, "onderwerp");
            let samenvatting = tekst(args, "samenvatting");
            if onderwerp.is_empty() || samenvatting.is_empty() {
                return Err(Geweigerd::Nee(
                    "Geef een onderwerp en een samenvatting.".into(),
                ));
            }
            let id = db.naar_mens(melding, &onderwerp, &samenvatting).await?;
            klaar(format!("Staat bij Voor een mens (nummer {id})."))
        }
        "stel_filterwoord_voor" => klaar(
            aimod::stel_filterwoord_voor(state, &tekst(args, "woord"), &tekst(args, "reden"))
                .await?,
        ),
        _ => Err(Geweigerd::Nee(format!("De tool {naam} bestaat niet."))),
    }
}

fn chat_regel(l: &crate::inzicht::ChatLine) -> Value {
    json!({
        "regel": l.id, "op": l.at, "plek": l.room_name, "wie": l.user_name, "hoe": l.mode,
        "aan": l.target_name, "tekst": l.text, "getypt": l.raw,
    })
}

async fn open_meldingen(db: &Db) -> Result<Value, Geweigerd> {
    let lijst: Vec<Value> = db
        .open_reports()
        .await?
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id, "op": r.at, "melder": r.reporter, "gemeld": r.target, "plek": r.room,
                "reden": format!("{:?}", r.reason).to_lowercase(), "chat": r.chat,
            })
        })
        .collect();
    let open_voor_mens = db.open_voor_een_mens().await?;
    Ok(json!({ "meldingen": lijst, "open_bij_een_mens": open_voor_mens }))
}

async fn lees_melding(state: &AppState, ai: Ai, id: i64) -> Result<Value, Geweigerd> {
    let db = &state.db;
    #[allow(clippy::type_complexity)]
    let rij: Option<(i64, String, i64, String, i64, String, String, String, i64, Option<i64>)> =
        sqlx::query_as(
            "SELECT reporter_id, reporter_name, target_id, target_name, room_id, room_name, reason, chat, \
             created_at, handled_at FROM reports WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&db.pool)
        .await?;
    let Some((melder_id, melder, doel_id, doel, plek_id, plek, reden, chat, op, afgehandeld)) = rij
    else {
        return Err(Geweigerd::Nee("Die melding bestaat niet.".into()));
    };
    let rond: Vec<crate::inzicht::ChatLine> =
        chat_tussen(db, plek_id, op - VOOR_MELDING, op + NA_MELDING).await?;
    let prive: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT u.name, pm.text, pm.sent_at FROM private_messages pm JOIN users u ON u.id = pm.from_id \
         WHERE ((pm.from_id = ?1 AND pm.to_id = ?2) OR (pm.from_id = ?2 AND pm.to_id = ?1)) \
         AND pm.sent_at BETWEEN ?3 AND ?4 ORDER BY pm.id LIMIT 200",
    )
    .bind(melder_id)
    .bind(doel_id)
    .bind(op - PRIVE_RAND)
    .bind(op + PRIVE_RAND)
    .fetch_all(&db.pool)
    .await?;
    if !prive.is_empty() {
        db.log_moderation(&LogEntry {
            target: Some(user_id(doel_id)),
            target_name: format!("{melder} en {doel}"),
            action: "inzage_prive",
            reason: "ai",
            minutes: None,
            room_name: String::new(),
            by: Some((ai.namens, aimod::AI_NAAM.to_owned())),
        })
        .await;
    }
    let (eerder,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM reports WHERE target_id = ? AND id != ?")
            .bind(doel_id)
            .bind(id)
            .fetch_one(&db.pool)
            .await?;
    let (door_melder,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM reports WHERE reporter_id = ?")
            .bind(melder_id)
            .fetch_one(&db.pool)
            .await?;
    let stappen = log_over(db, &doel).await?;
    let ai_eerder: Vec<Value> = db
        .ai_acties(200)
        .await?
        .into_iter()
        .filter(|a| a.doel_id == Some(doel_id))
        .take(20)
        .map(|a| json!({ "op": a.op, "actie": a.actie, "minuten": a.minuten, "reden": a.reden, "teruggedraaid": a.ongedaan.is_some() }))
        .collect();
    Ok(json!({
        "id": id, "op": op, "afgehandeld": afgehandeld.is_some(),
        "melder": melder, "gemeld": doel, "plek": plek, "plek_nummer": plek_id, "reden": reden,
        "chat_bij_melding": chat.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(),
        "chat_rond_melding": rond.iter().map(chat_regel).collect::<Vec<_>>(),
        "prive_tussen_melder_en_gemelde": prive.iter().map(|(wie, tekst, op)| json!({ "wie": wie, "tekst": tekst, "op": op })).collect::<Vec<_>>(),
        "meldingen_eerder_over_gemelde": eerder,
        "meldingen_door_melder": door_melder,
        "logboek_over_gemelde": stappen,
        "eerdere_ai_acties_tegen_gemelde": ai_eerder,
    }))
}

async fn chat_tussen(
    db: &Db,
    plek: i64,
    van: i64,
    tot: i64,
) -> Result<Vec<crate::inzicht::ChatLine>, DbError> {
    let mut regels = db
        .room_chat(RoomId(u64::try_from(plek).unwrap_or(0)), None, 500)
        .await?;
    regels.retain(|l| l.at >= van && l.at <= tot);
    Ok(regels)
}

async fn lees_chat(db: &Db, plek: i64, voor: Option<i64>) -> Result<Value, Geweigerd> {
    let Ok(plek) = u64::try_from(plek) else {
        return Err(Geweigerd::Nee("Die plek bestaat niet.".into()));
    };
    let regels = db.room_chat(RoomId(plek), voor, 100).await?;
    Ok(json!({ "regels": regels.iter().map(chat_regel).collect::<Vec<_>>() }))
}

async fn log_over(db: &Db, naam: &str) -> Result<Vec<Value>, DbError> {
    let rijen: Vec<(i64, String, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT created_at, action, reason, minutes, by_name FROM moderation_log \
         WHERE target_name = ? COLLATE NOCASE ORDER BY id DESC LIMIT 30",
    )
    .bind(naam)
    .fetch_all(&db.pool)
    .await?;
    Ok(rijen
        .into_iter()
        .map(|(op, actie, reden, minuten, door)| json!({ "op": op, "actie": actie, "reden": reden, "minuten": minuten, "door": door }))
        .collect())
}

async fn speler(state: &AppState, naam: &str) -> Result<Value, Geweigerd> {
    let db = &state.db;
    #[allow(clippy::type_complexity)]
    let rij: Option<(i64, String, i64, Option<i64>, String)> = sqlx::query_as(
        "SELECT id, name, created_at, banned_until, role FROM users WHERE name = ? COLLATE NOCASE",
    )
    .bind(naam)
    .fetch_optional(&db.pool)
    .await?;
    let Some((id, naam, sinds, ban, rol)) = rij else {
        return Err(Geweigerd::Nee(format!(
            "Er is geen speler die {naam} heet."
        )));
    };
    let user = user_id(id);
    let (gemeld,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM reports WHERE target_id = ?")
        .bind(id)
        .fetch_one(&db.pool)
        .await?;
    let (meldde,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM reports WHERE reporter_id = ?")
        .bind(id)
        .fetch_one(&db.pool)
        .await?;
    let chat = db.user_chat(user, 50).await?;
    Ok(json!({
        "naam": naam, "sinds": sinds, "beheerder": rol == crate::db::ADMIN_ROLE,
        "online": state.presence.is_online(user),
        "gedempt_nog_seconden": state.registry.automod().muted(user, Instant::now()).map(|d| d.as_secs()),
        "verbannen_tot": ban.filter(|t| *t > unix_now()),
        "keer_gemeld": gemeld, "keer_zelf_gemeld": meldde,
        "logboek": log_over(db, &naam).await?,
        "laatste_chat": chat.iter().map(chat_regel).collect::<Vec<_>>(),
    }))
}

async fn meldingen_door(db: &Db, naam: &str) -> Result<Value, Geweigerd> {
    let rijen: Vec<(i64, String, String, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT id, target_name, room_name, reason, created_at, handled_at FROM reports \
         WHERE reporter_name = ? COLLATE NOCASE ORDER BY id DESC LIMIT 50",
    )
    .bind(naam)
    .fetch_all(&db.pool)
    .await?;
    let acties = db.ai_acties(500).await?;
    let lijst: Vec<Value> = rijen
        .into_iter()
        .map(|(id, gemeld, plek, reden, op, af)| {
            let gevolg: Vec<&str> = acties
                .iter()
                .filter(|a| a.melding == Some(id) && a.actie != "melding_afgehandeld")
                .map(|a| a.actie.as_str())
                .collect();
            json!({ "id": id, "gemeld": gemeld, "plek": plek, "reden": reden, "op": op, "afgehandeld": af.is_some(), "acties": gevolg })
        })
        .collect();
    Ok(json!({ "meldingen": lijst }))
}

async fn logboek(db: &Db, speler: &str) -> Result<Value, Geweigerd> {
    if !speler.is_empty() {
        return Ok(json!({ "regels": log_over(db, speler).await? }));
    }
    let regels: Vec<Value> = db
        .moderation_log(100)
        .await?
        .into_iter()
        .map(|e| json!({ "op": e.at, "over": e.target_name, "actie": e.action, "reden": e.reason, "minuten": e.minutes, "plek": e.room_name, "door": e.by_name }))
        .collect();
    Ok(json!({ "regels": regels }))
}

async fn gastenboek(db: &Db, plek: i64) -> Result<Value, Geweigerd> {
    let Ok(plek) = u64::try_from(plek) else {
        return Err(Geweigerd::Nee("Die plek bestaat niet.".into()));
    };
    let berichten: Vec<Value> = db
        .gastenboek(RoomId(plek), None)
        .await?
        .into_iter()
        .map(|e| json!({ "bericht": e.id, "wie": e.name, "tekst": e.text, "op": e.at }))
        .collect();
    Ok(json!({ "berichten": berichten }))
}

async fn statistieken(state: &AppState) -> Result<Value, Geweigerd> {
    let db = &state.db;
    let dag = unix_now() - 24 * 60 * 60;
    let (chat,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM chat_lines WHERE at > ?")
        .bind(dag)
        .fetch_one(&db.pool)
        .await?;
    let (meldingen,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM reports WHERE created_at > ?")
        .bind(dag)
        .fetch_one(&db.pool)
        .await?;
    let gedaan = db.ai_acties_laatste_uur().await?;
    Ok(json!({
        "online": state.online(),
        "chatregels_24_uur": chat,
        "meldingen_24_uur": meldingen,
        "gepauzeerd": db.ai_gepauzeerd().await?,
        "acties_dit_uur": gedaan,
        "acties_dit_uur_nog": (aimod::MAX_ACTIES_PER_UUR - gedaan).max(0),
    }))
}
