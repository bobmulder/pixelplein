//! Integratietests voor wat de server bewaart voor de beheerders
//! (beheerpaneel, stap 1): chat van de plekken, gebeurtenissen en metingen.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{ChatMode, ClientMsg, PLEIN_ID, ServerMsg};
use pixelplein_server::inzicht::{EVENT_BEZOEK, EVENT_REGISTREREN};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

/// Wie, hoe, wat, wat er getypt werd en tegen wie.
type Samenvatting<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>);

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> (String, Db, AppState) {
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
    tokio::spawn(axum::serve(listener, app_with_state(state.clone())).into_future());
    (addr.to_string(), db, state)
}

fn ws(addr: &str) -> String {
    format!("ws://{addr}/ws")
}

async fn player(addr: &str, name: &str) -> Result<(Bot, String), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let bot = Bot::login_token(&ws(addr), &session.token).await?;
    Ok((bot, session.token))
}

async fn chat(bot: &mut Bot, text: &str, mode: ChatMode) -> TestResult {
    bot.send(&ClientMsg::Chat {
        text: text.to_owned(),
        mode,
    })
    .await
}

async fn heard(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ChatMessage { text, .. } => Some(text.clone()),
        _ => None,
    })
    .await
}

/// Wacht tot er `n` regels in de chat van het Plein staan.
async fn plein_chat(db: &Db, n: usize) -> Vec<pixelplein_server::inzicht::ChatLine> {
    for _ in 0..100 {
        let lines = db.room_chat(PLEIN_ID, None, 50).await.expect("chat lezen");
        if lines.len() >= n {
            return lines;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("geen {n} chatregels bewaard");
}

#[tokio::test]
async fn chat_in_a_plek_is_kept_with_what_the_filter_took_out() -> TestResult {
    let (addr, db, _) = server().await;
    let (mut anna, _) = player(&addr, "Anna").await?;
    let (mut bram, _) = player(&addr, "Bram").await?;
    anna.join(PLEIN_ID).await?;
    let joined = bram.join(PLEIN_ID).await?;
    let anna_avatar = joined
        .avatars
        .iter()
        .find(|a| a.name == "Anna")
        .map(|a| a.id)
        .expect("Anna in het Plein");

    chat(&mut anna, "hoi allemaal", ChatMode::Say).await?;
    assert_eq!(heard(&mut bram).await?, "hoi allemaal");
    chat(&mut anna, "wat een kut spel", ChatMode::Shout).await?;
    assert_eq!(heard(&mut bram).await?, "wat een *** spel");
    chat(
        &mut bram,
        "psst",
        ChatMode::Whisper {
            target: anna_avatar,
        },
    )
    .await?;
    assert_eq!(heard(&mut anna).await?, "hoi allemaal");

    let lines = plein_chat(&db, 3).await;
    let summary: Vec<Samenvatting> = lines
        .iter()
        .map(|l| {
            (
                l.user_name.as_str(),
                l.mode.as_str(),
                l.text.as_str(),
                l.raw.as_deref(),
                l.target_name.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("Anna", "zeg", "hoi allemaal", None, None),
            (
                "Anna",
                "roep",
                "wat een *** spel",
                Some("wat een kut spel"),
                None
            ),
            ("Bram", "fluister", "psst", None, Some("Anna")),
        ]
    );
    assert!(lines.iter().all(|l| !l.room_name.is_empty()));

    // Per speler: wat Anna zei en wat tegen haar gefluisterd werd.
    let anna_id = anna.user().expect("Anna").id;
    assert_eq!(db.user_chat(anna_id, 10).await.expect("lezen").len(), 3);
    // Terugbladeren vanaf de laatste regel geeft de twee ervoor.
    let before = db
        .room_chat(PLEIN_ID, Some(lines[2].id), 50)
        .await
        .expect("lezen");
    assert_eq!(before.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_deleted_account_takes_its_chat_along() -> TestResult {
    let (addr, db, _) = server().await;
    let (mut anna, token) = player(&addr, "Anna").await?;
    let (mut bram, _) = player(&addr, "Bram").await?;
    anna.join(PLEIN_ID).await?;
    bram.join(PLEIN_ID).await?;
    chat(&mut anna, "doei", ChatMode::Say).await?;
    chat(&mut bram, "jammer", ChatMode::Say).await?;
    plein_chat(&db, 2).await;
    db.delete_account(&token, "geheimpje")
        .await
        .expect("verwijderen");
    let left = db.room_chat(PLEIN_ID, None, 50).await.expect("lezen");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].user_name, "Bram");
    Ok(())
}

#[tokio::test]
async fn registering_and_visiting_are_counted() -> TestResult {
    let (addr, db, state) = server().await;
    let (mut anna, _) = player(&addr, "Anna").await?;
    anna.join(PLEIN_ID).await?;
    assert_eq!(db.count_events(EVENT_REGISTREREN, 0).await.expect("tel"), 1);
    let mut visits = 0;
    for _ in 0..100 {
        visits = db.count_events(EVENT_BEZOEK, 0).await.expect("tel");
        if visits > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(visits, 1);
    assert_eq!(state.online(), 1);
    Ok(())
}
