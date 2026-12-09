//! Integratietests voor het gastenboek: een bezoeker schrijft, de eigenaar
//! hoort het en leest; het woordfilter doet mee; melden en wissen; en wie
//! de eigenaar blokkeerde, schrijft wel maar komt er niet in.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    ClientMsg, ErrorCode, GastenboekEntry, PLEIN_ID, ReportReason, RoomId, ServerMsg, UserId,
};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let state = AppState::new(
        ServerConfig::default(),
        Db::memory().await.expect("database"),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

async fn player(addr: &str, name: &str) -> Result<(Bot, UserId), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{name}@example.nl").to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    Ok((bot, id))
}

async fn enter(bot: &mut Bot, room_id: RoomId) -> TestResult {
    bot.send(&ClientMsg::JoinRoom {
        room_id,
        password: None,
    })
    .await?;
    bot.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::RoomSnapshot { room, .. } if room.id == room_id).then_some(())
    })
    .await
}

async fn boek(bot: &mut Bot) -> Result<Vec<GastenboekEntry>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Gastenboek { entries, .. } => Some(entries.clone()),
        _ => None,
    })
    .await
}

async fn read(bot: &mut Bot) -> Result<Vec<GastenboekEntry>, BotError> {
    bot.send(&ClientMsg::Gastenboek).await?;
    boek(bot).await
}

async fn write(bot: &mut Bot, text: &str) -> TestResult {
    bot.send(&ClientMsg::WriteGastenboek {
        text: text.to_owned(),
    })
    .await
}

async fn notice(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Notice { text } => Some(text.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn schrijven_lezen_melden_wissen_en_blokkeren() -> TestResult {
    let addr = server().await;
    let (mut mira, _) = player(&addr, "Mira").await?;
    let (mut sem, sem_id) = player(&addr, "Sem").await?;
    let (mut lot, lot_id) = player(&addr, "Lot").await?;

    // De plekken van Pixelplein zelf hebben geen gastenboek.
    enter(&mut sem, PLEIN_ID).await?;
    sem.send(&ClientMsg::Gastenboek).await?;
    sem.expect_error(ErrorCode::CannotUse).await?;

    mira.send(&ClientMsg::CreateRoom {
        name: "Zolder van Mira".to_owned(),
        layout: "kamertje".to_owned(),
    })
    .await?;
    let zolder = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomCreated { room } => Some(room.id),
            _ => None,
        })
        .await?;
    enter(&mut mira, zolder).await?;
    enter(&mut sem, zolder).await?;
    enter(&mut lot, zolder).await?;
    assert!(read(&mut sem).await?.is_empty());

    // Sem schrijft; Mira hoort het meteen.
    write(&mut sem, "  Wat een gezellige zolder!  ").await?;
    let entries = boek(&mut sem).await?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, "Wat een gezellige zolder!");
    assert_eq!(entries[0].user, sem_id);
    let heard = notice(&mut mira).await?;
    assert!(heard.contains("Sem"), "{heard}");
    let sem_entry = entries[0].id;

    // Het woordfilter doet mee; leeg en te lang mag niet.
    write(&mut sem, "Wat een kanker dag").await?;
    let entries = boek(&mut sem).await?;
    assert!(!entries[0].text.contains("kanker"), "{}", entries[0].text);
    let filtered = entries[0].id;
    write(&mut sem, "   ").await?;
    sem.expect_error(ErrorCode::BadChat).await?;

    // Mira schrijft niet in haar eigen gastenboek, maar leest alles.
    write(&mut mira, "Hallo").await?;
    mira.expect_error(ErrorCode::BadTarget).await?;
    assert_eq!(read(&mut mira).await?.len(), 2);

    // Lot wist niet wat Sem schreef, maar meldt het wel.
    lot.send(&ClientMsg::WipeGastenboek { id: sem_entry })
        .await?;
    lot.expect_error(ErrorCode::NoRights).await?;
    lot.send(&ClientMsg::ReportGastenboek {
        id: filtered,
        reason: ReportReason::Language,
    })
    .await?;
    let thanks = notice(&mut lot).await?;
    assert!(thanks.contains("Sem"), "{thanks}");
    // Je eigen boodschap meld je niet.
    sem.send(&ClientMsg::ReportGastenboek {
        id: filtered,
        reason: ReportReason::Spam,
    })
    .await?;
    sem.expect_error(ErrorCode::BadTarget).await?;

    // Sem wist de eigen boodschap; Mira wist de andere.
    sem.send(&ClientMsg::WipeGastenboek { id: filtered })
        .await?;
    assert_eq!(boek(&mut sem).await?.len(), 1);
    mira.send(&ClientMsg::WipeGastenboek { id: sem_entry })
        .await?;
    assert!(boek(&mut mira).await?.is_empty());
    mira.send(&ClientMsg::WipeGastenboek { id: sem_entry })
        .await?;
    mira.expect_error(ErrorCode::BadTarget).await?;

    // Lot schrijft; Mira blokkeert Lot. Dan ziet niemand meer wat Lot schreef,
    // en wat Lot daarna schrijft, ziet alleen Lot.
    write(&mut lot, "Hoi Mira").await?;
    assert_eq!(boek(&mut lot).await?.len(), 1);
    mira.send(&ClientMsg::Block { user: lot_id }).await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BlockList { .. }).then_some(())
    })
    .await?;
    assert!(read(&mut sem).await?.is_empty());
    write(&mut lot, "Groetjes van Lot").await?;
    let entries = boek(&mut lot).await?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].user, lot_id);
    assert!(read(&mut mira).await?.is_empty());
    assert!(read(&mut sem).await?.is_empty());
    Ok(())
}
