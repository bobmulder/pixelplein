//! Integratietests voor de AI-moderator: het MCP-endpoint, de grenzen die
//! de server bewaakt, en pauzeren en terugdraaien vanuit het paneel.

use std::net::SocketAddr;

use pixelplein_bot::post_json;
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{ReportReason, RoomId, UserId};
use pixelplein_server::moderatie::NewReport;
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn server() -> (String, Db) {
    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    (addr.to_string(), db)
}

async fn register(addr: &str, name: &str) -> (String, UserId) {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{name}@example.nl").to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await.expect("post");
    assert_eq!(status, 200, "{body}");
    let ingelogd: LoggedIn = serde_json::from_str(&body).expect("ingelogd");
    (ingelogd.token, ingelogd.user.id)
}

async fn paneel(addr: &str, pad: &str, body: Value) -> (u16, Value) {
    let (status, text) = post_json(addr, &format!("/api/beheer/{pad}"), &body)
        .await
        .expect("post");
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// Een JSON-RPC-vraag aan /mcp met een sleutel; status en antwoord.
async fn mcp(addr: &str, sleutel: &str, body: &Value) -> (u16, Value) {
    let body = body.to_string();
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {sleutel}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut out = String::new();
    stream.read_to_string(&mut out).await.expect("read");
    let status = out[9..12].parse().expect("status");
    let rest = out.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
    (status, serde_json::from_str(rest).unwrap_or(Value::Null))
}

/// Roept een tool aan; geeft de tekst en of het een fout was.
async fn tool(addr: &str, sleutel: &str, naam: &str, args: Value) -> (String, bool) {
    let (status, v) = mcp(
        addr,
        sleutel,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": naam, "arguments": args } }),
    )
    .await;
    assert_eq!(status, 200, "{v}");
    let tekst = v["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    (tekst, v["result"]["isError"] == true)
}

#[tokio::test]
async fn de_ai_modereert_binnen_de_grenzen() {
    let (addr, db) = server().await;
    let (bob, bob_id) = register(&addr, "Bob").await;
    db.set_admin("Bob", true).await.expect("rol");
    let (_, kiki) = register(&addr, "Kiki").await;
    let (_, noor) = register(&addr, "Noor").await;

    // Zonder sleutel, of met een verzonnen sleutel, kom je er niet in.
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } });
    assert_eq!(mcp(&addr, "", &init).await.0, 401);
    assert_eq!(mcp(&addr, "ppai_onzin", &init).await.0, 401);

    // Alleen een beheerder maakt een sleutel.
    let (_, sleutel) = paneel(&addr, "ai/sleutel", json!({ "token": bob })).await;
    let sleutel = sleutel["sleutel"].as_str().expect("sleutel").to_owned();
    assert!(sleutel.starts_with("ppai_"));

    let (status, v) = mcp(&addr, &sleutel, &init).await;
    assert_eq!(status, 200);
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
    assert!(
        v["result"]["instructions"]
            .as_str()
            .unwrap_or_default()
            .contains("Pixelplein")
    );
    let notificatie = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(mcp(&addr, &sleutel, &notificatie).await.0, 202);
    let (_, lijst) = mcp(
        &addr,
        &sleutel,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    )
    .await;
    let namen: Vec<&str> = lijst["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for naam in ["open_meldingen", "lees_melding", "demp", "ban", "naar_mens"] {
        assert!(namen.contains(&naam), "{naam} ontbreekt");
    }
    assert!(
        !namen
            .iter()
            .any(|n| n.contains("knopen") || n.contains("rol"))
    );

    // Een melding van Kiki over Noor.
    let melding = db
        .store_report(&NewReport {
            reporter: kiki,
            reporter_name: "Kiki".into(),
            target: noor,
            target_name: "Noor".into(),
            target_guest: false,
            room: RoomId(1),
            room_name: "Het Plein".into(),
            reason: ReportReason::Bullying,
            chat: vec!["Noor: niemand wil jou hier".into()],
        })
        .await
        .expect("melding");
    let (tekst, fout) = tool(&addr, &sleutel, "open_meldingen", json!({})).await;
    assert!(!fout && tekst.contains("Noor"), "{tekst}");
    let (tekst, fout) = tool(&addr, &sleutel, "lees_melding", json!({ "id": melding })).await;
    assert!(!fout && tekst.contains("niemand wil jou hier"), "{tekst}");

    // Grenzen: niet te lang, niet tegen beheerders, altijd met reden.
    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "demp",
        json!({ "naam": "Noor", "minuten": 2000, "reden": "pesten" }),
    )
    .await;
    assert!(fout, "{tekst}");
    let (_, fout) = tool(
        &addr,
        &sleutel,
        "demp",
        json!({ "naam": "Noor", "minuten": 60 }),
    )
    .await;
    assert!(fout, "zonder reden");
    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "ban",
        json!({ "naam": "Bob", "dagen": 1, "reden": "test" }),
    )
    .await;
    assert!(fout && tekst.contains("beheerder"), "{tekst}");
    let (_, fout) = tool(
        &addr,
        &sleutel,
        "ban",
        json!({ "naam": "Noor", "dagen": 8, "reden": "pesten" }),
    )
    .await;
    assert!(fout, "langer dan 7 dagen");

    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "demp",
        json!({ "naam": "Noor", "minuten": 60, "reden": "pesten", "melding": melding }),
    )
    .await;
    assert!(!fout, "{tekst}");
    let (tekst, _) = tool(&addr, &sleutel, "speler", json!({ "naam": "Noor" })).await;
    let speler: Value = serde_json::from_str(&tekst).expect("json");
    assert!(
        speler["gedempt_nog_seconden"].as_u64().unwrap_or(0) > 3000,
        "{speler}"
    );

    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "ban",
        json!({ "naam": "Noor", "dagen": 3, "reden": "bleef pesten" }),
    )
    .await;
    assert!(!fout, "{tekst}");
    assert!(db.banned_until(noor).await.expect("ban").is_some());
    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "melding_afhandelen",
        json!({ "id": melding, "uitkomst": "gedempt en verbannen" }),
    )
    .await;
    assert!(!fout, "{tekst}");
    assert!(db.open_reports().await.expect("open").is_empty());

    // Het paneel ziet alles, en draait terug.
    let (_, ai) = paneel(&addr, "ai", json!({ "token": bob })).await;
    let acties = ai["acties"].as_array().expect("acties").clone();
    assert_eq!(acties.len(), 3, "{ai}");
    let ban_id = acties.iter().find(|a| a["actie"] == "ban").expect("ban")["id"].clone();
    let (status, v) = paneel(
        &addr,
        "ai/terugdraaien",
        json!({ "token": bob, "id": ban_id }),
    )
    .await;
    assert_eq!(status, 200, "{v}");
    assert!(db.banned_until(noor).await.expect("ban").is_none());
    let (status, _) = paneel(
        &addr,
        "ai/terugdraaien",
        json!({ "token": bob, "id": ban_id }),
    )
    .await;
    assert_eq!(status, 409, "maar één keer");
    let melding_actie = acties
        .iter()
        .find(|a| a["actie"] == "melding_afgehandeld")
        .expect("melding")["id"]
        .clone();
    paneel(
        &addr,
        "ai/terugdraaien",
        json!({ "token": bob, "id": melding_actie }),
    )
    .await;
    assert_eq!(db.open_reports().await.expect("open").len(), 1, "weer open");

    // Op pauze doet de AI niets, maar naar een mens kan altijd.
    paneel(&addr, "ai/pauze", json!({ "token": bob, "pauze": true })).await;
    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "demp",
        json!({ "naam": "Noor", "minuten": 5, "reden": "pesten" }),
    )
    .await;
    assert!(fout && tekst.contains("pauze"), "{tekst}");
    let (tekst, fout) = tool(
        &addr,
        &sleutel,
        "naar_mens",
        json!({ "onderwerp": "Twijfel", "samenvatting": "Graag een mens", "melding": melding }),
    )
    .await;
    assert!(!fout, "{tekst}");
    let (_, ai) = paneel(&addr, "ai", json!({ "token": bob })).await;
    assert_eq!(ai["mens"][0]["onderwerp"], "Twijfel");
    paneel(&addr, "ai/pauze", json!({ "token": bob, "pauze": false })).await;

    // Hoogstens 30 acties per uur.
    let mut geweigerd = false;
    for n in 0..40 {
        let (tekst, fout) = tool(
            &addr,
            &sleutel,
            "stel_filterwoord_voor",
            json!({ "woord": format!("rarewoordnr{n}x"), "reden": "zie ik vaak" }),
        )
        .await;
        if fout {
            assert!(tekst.contains("uur"), "{tekst}");
            geweigerd = true;
            break;
        }
    }
    assert!(geweigerd, "na 30 acties per uur stopt het");

    // Een ingetrokken sleutel werkt niet meer; spelers kunnen er niet bij.
    let (_, ai) = paneel(&addr, "ai", json!({ "token": bob })).await;
    let id = ai["sleutels"][0]["id"].clone();
    paneel(
        &addr,
        "ai/sleutel/intrekken",
        json!({ "token": bob, "id": id }),
    )
    .await;
    assert_eq!(mcp(&addr, &sleutel, &init).await.0, 401);
    let _ = bob_id;
}

#[tokio::test]
async fn spelers_maken_geen_sleutel() {
    let (addr, _db) = server().await;
    let (kiki, _) = register(&addr, "Kiki").await;
    let (status, _) = paneel(&addr, "ai/sleutel", json!({ "token": kiki })).await;
    assert_eq!(status, 403);
    let (status, _) = paneel(&addr, "ai/pauze", json!({ "token": kiki, "pauze": true })).await;
    assert_eq!(status, 403);
}

/// Een sleutel hoort bij de beheerder die hem maakte: is die geen beheerder
/// meer, of is het account weg, dan komt de AI er niet meer mee in.
#[tokio::test]
async fn een_sleutel_vervalt_met_de_beheerder_die_hem_maakte() {
    let (addr, db) = server().await;
    let (bob, _) = register(&addr, "Bob").await;
    db.set_admin("Bob", true).await.expect("rol");
    let (_, sleutel) = paneel(&addr, "ai/sleutel", json!({ "token": bob })).await;
    let sleutel = sleutel["sleutel"].as_str().expect("sleutel").to_owned();
    let lijst = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    assert_eq!(mcp(&addr, &sleutel, &lijst).await.0, 200);

    db.set_admin("Bob", false).await.expect("rol");
    assert_eq!(
        mcp(&addr, &sleutel, &lijst).await.0,
        401,
        "geen beheerder meer: de sleutel geldt niet meer"
    );
    db.set_admin("Bob", true).await.expect("rol");
    assert_eq!(mcp(&addr, &sleutel, &lijst).await.0, 200);
}
