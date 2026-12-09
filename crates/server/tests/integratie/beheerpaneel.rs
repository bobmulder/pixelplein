//! Integratietests voor het beheerpaneel (stap 2): wie erin mag, en dat de
//! routes geven wat de pagina's laten zien.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{ChatMode, ClientMsg, ErrorCode, PLEIN_ID, PrivateMessage, ServerMsg};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> (String, Db) {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            idle_timeout: Duration::from_millis(300),
            ..RoomTiming::default()
        },
        ..ServerConfig::default()
    };
    let db = Db::memory().await.expect("database");
    let state = AppState::new(config, db.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    (addr.to_string(), db)
}

async fn register(addr: &str, name: &str) -> String {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await.expect("post");
    assert_eq!(status, 200, "{body}");
    serde_json::from_str::<LoggedIn>(&body)
        .expect("ingelogd")
        .token
}

async fn vraag(addr: &str, pad: &str, body: Value) -> (u16, Value) {
    let (status, text) = post_json(addr, &format!("/api/beheer/{pad}"), &body)
        .await
        .expect("post");
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn get(addr: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut out = String::new();
    stream.read_to_string(&mut out).await.expect("read");
    out
}

#[tokio::test]
async fn only_beheerders_come_in() -> TestResult {
    let (addr, db) = server().await;
    let speler = register(&addr, "Speler").await;
    let bob = register(&addr, "Bob").await;
    db.set_admin("Bob", true).await.expect("rol");

    let (status, _) = vraag(&addr, "overzicht", json!({ "token": "onzin" })).await;
    assert_eq!(status, 401);
    let (status, body) = vraag(&addr, "overzicht", json!({ "token": speler })).await;
    assert_eq!(status, 403, "{body}");
    let (status, body) = vraag(&addr, "ik", json!({ "token": bob })).await;
    assert_eq!(status, 200);
    assert_eq!(body["naam"], "Bob");
    let (status, body) = vraag(&addr, "overzicht", json!({ "token": bob, "tz": -60 })).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["accounts"], 2);
    assert_eq!(body["nieuweAccounts"], 2);

    // De pagina zelf is er voor iedereen, maar zonder inline script.
    let page = get(&addr, "/beheer").await;
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("content-security-policy: default-src 'none'; script-src 'self'"));
    assert!(page.contains("<script src=\"/beheer/beheer.js\" defer></script>"));
    assert!(
        get(&addr, "/beheer/beheer.js")
            .await
            .contains("textContent")
    );
    Ok(())
}

#[tokio::test]
async fn chat_private_chats_and_a_ban() -> TestResult {
    let (addr, db) = server().await;
    let bob = register(&addr, "Bob").await;
    db.set_admin("Bob", true).await.expect("rol");
    let anna_token = register(&addr, "Anna").await;
    let mut anna = Bot::login_token(&format!("ws://{addr}/ws"), &anna_token).await?;
    anna.join(PLEIN_ID).await?;
    anna.send(&ClientMsg::Chat {
        text: "hallo plein".into(),
        mode: ChatMode::Say,
    })
    .await?;
    anna.expect(WAIT, |m| {
        matches!(m, ServerMsg::ChatMessage { .. }).then_some(())
    })
    .await?;

    let mut regels = Value::Null;
    for _ in 0..100 {
        let (status, body) =
            vraag(&addr, "chat", json!({ "token": bob, "plek": PLEIN_ID.0 })).await;
        assert_eq!(status, 200, "{body}");
        if body["regels"].as_array().is_some_and(|r| !r.is_empty()) {
            regels = body["regels"].clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(regels[0]["van"], "Anna");
    assert_eq!(regels[0]["tekst"], "hallo plein");
    let (_, gevonden) = vraag(&addr, "chat", json!({ "token": bob, "zoek": "plein" })).await;
    assert_eq!(gevonden["regels"].as_array().map(Vec::len), Some(1));

    // Een privégesprek lezen komt in het logboek.
    let anna_id = anna.user().expect("Anna").id;
    let bob_id = db
        .account_for_token(&bob)
        .await
        .expect("db")
        .expect("Bob")
        .id;
    db.store_private(
        &PrivateMessage {
            from: anna_id,
            to: bob_id,
            text: "geheimpje".into(),
            sent_at: 1,
            id: 0,
        },
        true,
    )
    .await
    .expect("bewaren");
    let (_, gesprekken) = vraag(
        &addr,
        "gesprekken",
        json!({ "token": bob, "speler": "Anna" }),
    )
    .await;
    assert_eq!(gesprekken["gesprekken"][0]["met"], "Bob");
    let (status, body) = vraag(
        &addr,
        "prive",
        json!({ "token": bob, "a": "Anna", "b": "Bob" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["berichten"][0]["tekst"], "geheimpje");
    assert_eq!(body["berichten"][0]["van"], "Anna");
    let (_, gevonden) = vraag(&addr, "chat", json!({ "token": bob, "zoek": "geheim" })).await;
    assert_eq!(gevonden["prive"][0]["aan"], "Bob");
    let (_, log) = vraag(&addr, "logboek", json!({ "token": bob })).await;
    assert_eq!(log["regels"][0]["wat"], "inzage_prive");
    assert_eq!(log["regels"][0]["door"], "Bob");

    // Bannen haalt Anna uit het spel; opheffen kan ook.
    let (status, body) = vraag(
        &addr,
        "ban",
        json!({ "token": bob, "naam": "anna", "dagen": 7 }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    anna.expect_error(ErrorCode::BannedEverywhere).await?;
    let (_, speler) = vraag(&addr, "speler", json!({ "token": bob, "naam": "Anna" })).await;
    assert!(speler["geband"].as_i64().is_some(), "{speler}");
    let (status, _) = vraag(
        &addr,
        "ban",
        json!({ "token": bob, "naam": "Anna", "dagen": 0 }),
    )
    .await;
    assert_eq!(status, 200);
    let (_, speler) = vraag(&addr, "speler", json!({ "token": bob, "naam": "Anna" })).await;
    assert!(speler["geband"].is_null());
    // Jezelf bannen niet, en geen gekke duur.
    let (status, _) = vraag(
        &addr,
        "ban",
        json!({ "token": bob, "naam": "Bob", "dagen": 1 }),
    )
    .await;
    assert_eq!(status, 400);
    let (status, _) = vraag(
        &addr,
        "ban",
        json!({ "token": bob, "naam": "Anna", "dagen": 9999 }),
    )
    .await;
    assert_eq!(status, 400);
    Ok(())
}

#[tokio::test]
async fn knopen_statistics_and_players_answer() {
    let (addr, db) = server().await;
    let bob = register(&addr, "Bob").await;
    db.set_admin("Bob", true).await.expect("rol");
    for pad in ["knopen", "statistieken", "spelers", "plekken", "meldingen"] {
        let (status, body) = vraag(&addr, pad, json!({ "token": bob, "dagen": 7 })).await;
        assert_eq!(status, 200, "{pad}: {body}");
    }
    let (_, knopen) = vraag(&addr, "knopen", json!({ "token": bob })).await;
    // Het welkomstgeld van Bob staat erin.
    assert_eq!(knopen["perSoort"][0]["soort"], "welkom");
    let (_, spelers) = vraag(&addr, "spelers", json!({ "token": bob, "zoek": "bo" })).await;
    assert_eq!(spelers["spelers"][0]["naam"], "Bob");
    let (status, _) = vraag(&addr, "speler", json!({ "token": bob, "naam": "Niemand" })).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn het_woordfilter_aanpassen_zonder_uitrol() {
    let (addr, db) = server().await;
    let bob = register(&addr, "Bob").await;
    db.set_admin("Bob", true).await.expect("rol");

    let test = |tekst: &'static str| {
        let addr = addr.clone();
        let bob = bob.clone();
        async move {
            let (status, v) = vraag(
                &addr,
                "woordfilter/test",
                json!({ "token": bob, "tekst": tekst }),
            )
            .await;
            assert_eq!(status, 200, "{v}");
            v["gefilterd"].as_str().unwrap_or_default().to_owned()
        }
    };
    assert_eq!(test("wat een sukkel").await, "wat een sukkel");

    let zet = |regel: &'static str, doe: &'static str| {
        let addr = addr.clone();
        let bob = bob.clone();
        async move {
            vraag(
                &addr,
                "woordfilter/zet",
                json!({ "token": bob, "regel": regel, "doe": doe }),
            )
            .await
            .0
        }
    };
    assert_eq!(zet("Sukkel", "erbij").await, 200);
    assert_eq!(test("wat een sukkel").await, "wat een ******");
    assert_eq!(
        zet("tering*", "erbij").await,
        409,
        "staat al in de vaste lijst"
    );
    assert_eq!(zet("tering*", "uit").await, 200);
    assert_eq!(test("tering").await, "tering");
    assert_eq!(zet("sukkel", "uit").await, 404, "niet in de vaste lijst");
    assert_eq!(zet("sukkel", "raar").await, 400);

    let (_, lijst) = vraag(&addr, "woordfilter", json!({ "token": bob })).await;
    assert_eq!(lijst["erbij"][0]["regel"], "sukkel");
    assert_eq!(lijst["erbij"][0]["door"], "Bob");
    assert!(
        lijst["vast"]
            .as_array()
            .expect("vaste lijst")
            .iter()
            .any(|r| r["regel"] == "tering*" && r["aan"] == false)
    );

    assert_eq!(zet("tering*", "aan").await, 200);
    assert_eq!(zet("sukkel", "weg").await, 200);
    assert_eq!(zet("sukkel", "weg").await, 404);
    assert_eq!(test("sukkel tering").await, "sukkel ******");

    let (_, log) = vraag(&addr, "logboek", json!({ "token": bob })).await;
    assert!(log.to_string().contains("filter_erbij"), "{log}");

    // Wie geen beheerder is, past niets aan.
    let kiki = register(&addr, "Kiki").await;
    let (status, _) = vraag(
        &addr,
        "woordfilter/zet",
        json!({ "token": kiki, "regel": "hoi", "doe": "erbij" }),
    )
    .await;
    assert_eq!(status, 403);
}
