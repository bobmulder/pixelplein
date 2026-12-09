//! Integratietests voor blokkeren: wie blokkeert, ziet de chat, het
//! gefluister en de verzoeken van de ander niet meer; Vrienden zijn ze niet
//! meer; de blokkade blijft na opnieuw inloggen, en deblokkeren maakt het
//! weer gewoon.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    AvatarId, BlockedPlayer, ChatMode, ClientMsg, ErrorCode, PROEFPLEK_ID, ServerMsg, UserId,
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

/// Logt in (of maakt het account) en wacht op de lijst van geblokkeerden.
async fn player(
    addr: &str,
    name: &str,
    path: &str,
) -> Result<(Bot, UserId, Vec<BlockedPlayer>), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{name}@example.nl").to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, path, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    let blocked = block_list(&mut bot).await?;
    Ok((bot, id, blocked))
}

async fn block_list(bot: &mut Bot) -> Result<Vec<BlockedPlayer>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::BlockList { players } => Some(players.clone()),
        _ => None,
    })
    .await
}

/// De eerste chatregel die `bot` hoort: van welke avatar, en wat.
async fn heard(bot: &mut Bot) -> Result<(AvatarId, String), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ChatMessage { from, text, .. } => Some((*from, text.clone())),
        _ => None,
    })
    .await
}

async fn say(bot: &mut Bot, text: &str, mode: ChatMode) -> TestResult {
    bot.send(&ClientMsg::Chat {
        text: text.to_owned(),
        mode,
    })
    .await
}

/// `bot` zegt iets en wacht tot de plek het rondstuurde.
async fn say_and_wait(bot: &mut Bot, text: &str, mode: ChatMode) -> TestResult {
    say(bot, text, mode).await?;
    let (_, echo) = heard(bot).await?;
    assert_eq!(echo, text);
    Ok(())
}

#[tokio::test]
async fn blokkeren_en_deblokkeren() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_id, blocked) = player(&addr, "Mira", REGISTER_PATH).await?;
    assert!(blocked.is_empty());
    let (mut noor, noor_id, _) = player(&addr, "Noor", REGISTER_PATH).await?;
    let (mut pim, _, _) = player(&addr, "Pim", REGISTER_PATH).await?;

    // Eerst Vrienden.
    noor.send(&ClientMsg::AskBuur {
        name: "Mira".to_owned(),
    })
    .await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurRequested { request } if request.user == noor_id).then_some(())
    })
    .await?;
    mira.send(&ClientMsg::AnswerBuur {
        user: noor_id,
        accept: true,
    })
    .await?;
    noor.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurChanged { buur } if buur.user == mira_id).then_some(())
    })
    .await?;

    let mira_in = mira.join(PROEFPLEK_ID).await?;
    let noor_in = noor.join(PROEFPLEK_ID).await?;
    let noor_avatar = noor.avatar().expect("avatar");
    let pim_in = pim.join(PROEFPLEK_ID).await?;
    let pim_avatar = pim.avatar().expect("avatar");
    let mira_avatar = mira.avatar().expect("avatar");
    assert_eq!(mira_in.id, noor_in.id);
    assert_eq!(mira_in.id, pim_in.id);

    // Jezelf blokkeren kan niet.
    mira.send(&ClientMsg::Block { user: mira_id }).await?;
    mira.expect_error(ErrorCode::BadTarget).await?;

    // Mira blokkeert Noor: geen Vrienden meer, en Noor staat in de lijst.
    mira.send(&ClientMsg::Block { user: noor_id }).await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurRemoved { user } if *user == noor_id).then_some(())
    })
    .await?;
    let list = block_list(&mut mira).await?;
    assert_eq!(
        list,
        vec![BlockedPlayer {
            user: noor_id,
            name: "Noor".to_owned()
        }]
    );
    noor.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurRemoved { user } if *user == mira_id).then_some(())
    })
    .await?;

    // Noor praat en fluistert; Mira hoort pas Pim.
    say_and_wait(&mut noor, "hoi Mira", ChatMode::Say).await?;
    say_and_wait(
        &mut noor,
        "psst",
        ChatMode::Whisper {
            target: mira_avatar,
        },
    )
    .await?;
    say(&mut pim, "hallo allemaal", ChatMode::Say).await?;
    let (from, text) = heard(&mut mira).await?;
    assert_eq!((from, text.as_str()), (pim_avatar, "hallo allemaal"));

    // Noor vraagt om Vriend te worden en om te ruilen: Noor ziet niets
    // bijzonders, Mira krijgt niets.
    noor.send(&ClientMsg::AskBuur {
        name: "Mira".to_owned(),
    })
    .await?;
    noor.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurAsked { name } if name == "Mira").then_some(())
    })
    .await?;
    noor.send(&ClientMsg::RuilAsk { user: mira_id }).await?;
    // Mira vraagt Pim om te ruilen, zodat we weten dat Noors vraag al langs is.
    mira.send(&ClientMsg::RuilAsk { user: pim_id(&pim) })
        .await?;
    pim.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::RuilAsked { user, .. } if *user == mira_id).then_some(())
    })
    .await?;
    mira.send(&ClientMsg::Kaartje { user: noor_id }).await?;
    let seen = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurRequested { .. } | ServerMsg::RuilAsked { .. } => Some(false),
            ServerMsg::Kaartje { .. } => Some(true),
            _ => None,
        })
        .await?;
    assert!(seen, "Mira kreeg een verzoek van Noor");

    // Mira zelf kan Noor ook niets vragen zolang Noor geblokkeerd is.
    mira.send(&ClientMsg::AskBuur {
        name: "Noor".to_owned(),
    })
    .await?;
    mira.expect_error(ErrorCode::NotBuren).await?;

    // Na opnieuw inloggen is de blokkade er nog.
    mira.close().await;
    let (mut mira, _, blocked) = player(&addr, "Mira", LOGIN_PATH).await?;
    assert_eq!(blocked.len(), 1);
    mira.join(PROEFPLEK_ID).await?;
    say_and_wait(&mut noor, "nog steeds?", ChatMode::Say).await?;
    say(&mut pim, "ik ben er ook", ChatMode::Say).await?;
    let (from, _) = heard(&mut mira).await?;
    assert_eq!(from, pim_avatar);

    // Deblokkeren: Noor is weer te horen.
    mira.send(&ClientMsg::Unblock { user: noor_id }).await?;
    assert!(block_list(&mut mira).await?.is_empty());
    say(&mut noor, "daar ben ik weer", ChatMode::Say).await?;
    let (from, text) = heard(&mut mira).await?;
    assert_eq!((from, text.as_str()), (noor_avatar, "daar ben ik weer"));
    Ok(())
}

fn pim_id(pim: &Bot) -> UserId {
    pim.user().expect("welcome").id
}
