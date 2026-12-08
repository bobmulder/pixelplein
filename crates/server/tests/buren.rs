//! Integration tests for Buren and private messages (M11): a request, the
//! answer, online status and where a Buur is, following them, messages
//! that arrive at once or wait until the Buur logs in, and what is
//! refused.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    Buur, BuurPlace, BuurRequest, ClientMsg, ErrorCode, PLEIN_ID, PROEFPLEK_ID, PrivateMessage,
    RoomId, ServerMsg, UserId,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            idle_timeout: Duration::from_millis(300),
            ..RoomTiming::default()
        },
        ..ServerConfig::default()
    };
    let state = AppState::new(config, Db::memory().await.expect("database"));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

/// A player with an account, logged in, with their id and the Buren list
/// that came with the welcome.
struct Player {
    bot: Bot,
    id: UserId,
    buren: Vec<Buur>,
    requests: Vec<BuurRequest>,
}

async fn player(addr: &str, name: &str, path: &str) -> Result<Player, BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, path, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    let (buren, requests) = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Buren { buren, requests } => Some((buren.clone(), requests.clone())),
            _ => None,
        })
        .await?;
    Ok(Player {
        bot,
        id,
        buren,
        requests,
    })
}

async fn changed(bot: &mut Bot, user: UserId) -> Result<Buur, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::BuurChanged { buur } if buur.user == user => Some(buur.clone()),
        _ => None,
    })
    .await
}

/// Waits until Buur `user` is reported in `place` (or in none).
async fn changed_to(
    bot: &mut Bot,
    user: UserId,
    online: bool,
    place: Option<RoomId>,
) -> Result<Buur, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::BuurChanged { buur }
            if buur.user == user
                && buur.online == online
                && buur.place.as_ref().map(|p| p.id) == place =>
        {
            Some(buur.clone())
        }
        _ => None,
    })
    .await
}

async fn private(bot: &mut Bot) -> Result<PrivateMessage, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::PrivateMsg { msg } => Some(msg.clone()),
        _ => None,
    })
    .await
}

async fn ask(bot: &mut Bot, name: &str) -> TestResult {
    bot.send(&ClientMsg::AskBuur {
        name: name.to_owned(),
    })
    .await
}

async fn say(bot: &mut Bot, to: UserId, text: &str) -> TestResult {
    bot.send(&ClientMsg::SendPrivate {
        to,
        text: text.to_owned(),
    })
    .await
}

/// Makes two players Buren: `a` asks, `b` says yes.
async fn make_buren(a: &mut Player, b: &mut Player, b_name: &str) -> TestResult {
    ask(&mut a.bot, b_name).await?;
    let asked = a
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurAsked { name } => Some(name.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(asked, b_name);
    let request = b
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurRequested { request } => Some(request.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(request.user, a.id);
    b.bot
        .send(&ClientMsg::AnswerBuur {
            user: a.id,
            accept: true,
        })
        .await?;
    let seen_by_b = changed(&mut b.bot, a.id).await?;
    assert!(seen_by_b.online);
    let seen_by_a = changed(&mut a.bot, b.id).await?;
    assert!(seen_by_a.online);
    assert_eq!(seen_by_a.name, b_name);
    Ok(())
}

#[tokio::test]
async fn request_accept_status_and_message() -> TestResult {
    let addr = server().await;
    let mut mira = player(&addr, "Mira", REGISTER_PATH).await?;
    let mut noor = player(&addr, "Noor", REGISTER_PATH).await?;
    assert!(mira.buren.is_empty() && mira.requests.is_empty());
    make_buren(&mut mira, &mut noor, "Noor").await?;

    // Noor sees where Mira goes.
    mira.bot.join(PLEIN_ID).await?;
    let buur = changed_to(&mut noor.bot, mira.id, true, Some(PLEIN_ID)).await?;
    assert_eq!(
        buur.place,
        Some(BuurPlace {
            id: PLEIN_ID,
            name: "Het Plein".to_owned()
        })
    );
    mira.bot.join(PROEFPLEK_ID).await?;
    changed_to(&mut noor.bot, mira.id, true, Some(PROEFPLEK_ID)).await?;

    // Noor follows Mira into the Proefplek.
    noor.bot
        .send(&ClientMsg::FollowBuur { user: mira.id })
        .await?;
    let room = noor
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomSnapshot { room, .. } => Some(room.id),
            _ => None,
        })
        .await?;
    assert_eq!(room, PROEFPLEK_ID);
    changed_to(&mut mira.bot, noor.id, true, Some(PROEFPLEK_ID)).await?;

    // A private message reaches Mira at once and comes back to Noor.
    say(&mut noor.bot, mira.id, "  Leuk hier!  ").await?;
    let got = private(&mut mira.bot).await?;
    assert_eq!((got.from, got.to), (noor.id, mira.id));
    assert_eq!(got.text, "Leuk hier!");
    assert_eq!(private(&mut noor.bot).await?, got);

    // Noor leaves: Mira sees her go offline.
    noor.bot.close().await;
    changed_to(&mut mira.bot, noor.id, false, None).await?;
    Ok(())
}

#[tokio::test]
async fn requests_and_messages_wait_for_offline_players() -> TestResult {
    let addr = server().await;
    let mut mira = player(&addr, "Mira", REGISTER_PATH).await?;
    let noor = player(&addr, "Noor", REGISTER_PATH).await?;
    let noor_id = noor.id;
    noor.bot.close().await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    // A request to someone offline waits for them.
    ask(&mut mira.bot, "noor").await?;
    mira.bot
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::BuurAsked { .. }).then_some(())
        })
        .await?;
    let mut noor = player(&addr, "Noor", LOGIN_PATH).await?;
    assert_eq!(
        noor.requests,
        vec![BuurRequest {
            user: mira.id,
            name: "Mira".to_owned()
        }]
    );
    noor.bot
        .send(&ClientMsg::AnswerBuur {
            user: mira.id,
            accept: true,
        })
        .await?;
    changed(&mut noor.bot, mira.id).await?;
    changed(&mut mira.bot, noor_id).await?;
    noor.bot.close().await;
    changed_to(&mut mira.bot, noor_id, false, None).await?;

    // Messages to an offline Buur wait for them, in order.
    say(&mut mira.bot, noor_id, "Ben je er?").await?;
    say(&mut mira.bot, noor_id, "Ik ben op het Plein.").await?;
    private(&mut mira.bot).await?;
    private(&mut mira.bot).await?;
    let mut noor = player(&addr, "Noor", LOGIN_PATH).await?;
    assert_eq!(noor.buren.len(), 1);
    assert_eq!(noor.buren[0].name, "Mira");
    assert!(noor.buren[0].online, "Mira is online");
    let first = private(&mut noor.bot).await?;
    let second = private(&mut noor.bot).await?;
    assert_eq!(first.text, "Ben je er?");
    assert_eq!(second.text, "Ik ben op het Plein.");
    assert_eq!(first.from, mira.id);
    // Mira sees Noor come online again.
    changed_to(&mut mira.bot, noor_id, true, None).await?;
    noor.bot.close().await;

    // Delivered once: the next login brings no old messages.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut noor = player(&addr, "Noor", LOGIN_PATH).await?;
    let more = noor.bot.recv_timeout(Duration::from_millis(300)).await?;
    assert!(
        !matches!(more, Some(ServerMsg::PrivateMsg { .. })),
        "{more:?}"
    );
    Ok(())
}

#[tokio::test]
async fn what_is_refused() -> TestResult {
    let addr = server().await;
    let mut mira = player(&addr, "Mira", REGISTER_PATH).await?;
    let mut noor = player(&addr, "Noor", REGISTER_PATH).await?;
    ask(&mut mira.bot, "Niemand").await?;
    mira.bot.expect_error(ErrorCode::UnknownPlayer).await?;
    ask(&mut mira.bot, "mira").await?;
    mira.bot.expect_error(ErrorCode::NotBuren).await?;

    // Not Buren yet: no messages, no following.
    say(&mut mira.bot, noor.id, "hoi").await?;
    mira.bot.expect_error(ErrorCode::NotBuren).await?;
    mira.bot
        .send(&ClientMsg::FollowBuur { user: noor.id })
        .await?;
    mira.bot.expect_error(ErrorCode::NotBuren).await?;
    noor.bot
        .send(&ClientMsg::AnswerBuur {
            user: mira.id,
            accept: true,
        })
        .await?;
    noor.bot.expect_error(ErrorCode::NotBuren).await?;

    // Saying no.
    ask(&mut mira.bot, "Noor").await?;
    noor.bot
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::BuurRequested { .. }).then_some(())
        })
        .await?;
    noor.bot
        .send(&ClientMsg::AnswerBuur {
            user: mira.id,
            accept: false,
        })
        .await?;
    say(&mut noor.bot, mira.id, "hoi").await?;
    noor.bot.expect_error(ErrorCode::NotBuren).await?;

    // Buren after all; an empty message and following someone in no Plek
    // are refused.
    make_buren(&mut mira, &mut noor, "Noor").await?;
    say(&mut mira.bot, noor.id, "   ").await?;
    mira.bot.expect_error(ErrorCode::BadChat).await?;
    mira.bot
        .send(&ClientMsg::FollowBuur { user: noor.id })
        .await?;
    mira.bot.expect_error(ErrorCode::BuurAway).await?;

    // Removing ends it on both sides.
    noor.bot
        .send(&ClientMsg::RemoveBuur { user: mira.id })
        .await?;
    noor.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurRemoved { user } if *user == mira.id => Some(()),
            _ => None,
        })
        .await?;
    mira.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurRemoved { user } if *user == noor.id => Some(()),
            _ => None,
        })
        .await?;
    say(&mut mira.bot, noor.id, "hoi").await?;
    mira.bot.expect_error(ErrorCode::NotBuren).await?;
    Ok(())
}

async fn chats(bot: &mut Bot) -> Result<Vec<pixelplein_protocol::ChatSummary>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Chats { chats } => Some(chats.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn conversations_are_kept_read_and_reported() -> TestResult {
    let addr = server().await;
    let mut mira = player(&addr, "Mira", REGISTER_PATH).await?;
    let mut noor = player(&addr, "Noor", REGISTER_PATH).await?;
    let noor_id = noor.id;
    make_buren(&mut mira, &mut noor, "Noor").await?;
    say(&mut mira.bot, noor_id, "hoi Noor").await?;
    let sent = private(&mut mira.bot).await?;
    assert_ne!(sent.id, 0, "kept messages carry their number");
    let got = private(&mut noor.bot).await?;
    assert_eq!(got.id, sent.id);
    say(&mut noor.bot, mira.id, "hoi Mira!").await?;
    let answer = private(&mut noor.bot).await?;
    private(&mut mira.bot).await?;
    mira.bot.close().await;

    // After logging in again the conversation is there, with Noor's
    // message unread, and the whole conversation can be read back.
    let mut mira = player(&addr, "Mira", LOGIN_PATH).await?;
    let list = chats(&mut mira.bot).await?;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].with, noor_id);
    assert_eq!(list[0].name, "Noor");
    assert_eq!(list[0].last.text, "hoi Mira!");
    assert_eq!(list[0].unread, 1);
    mira.bot
        .send(&ClientMsg::ChatHistory {
            with: noor_id,
            before: None,
        })
        .await?;
    let (with, messages, more) = mira
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatHistory {
                with,
                messages,
                more,
            } => Some((*with, messages.clone(), *more)),
            _ => None,
        })
        .await?;
    assert_eq!(with, noor_id);
    assert!(!more);
    let texts: Vec<&str> = messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["hoi Noor", "hoi Mira!"]);
    mira.bot
        .send(&ClientMsg::ChatRead {
            with: noor_id,
            upto: answer.id,
        })
        .await?;
    // Reporting the conversation is thanked for.
    mira.bot
        .send(&ClientMsg::ReportChat {
            with: noor_id,
            reason: pixelplein_protocol::ReportReason::Other,
        })
        .await?;
    mira.bot
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::Notice { .. }).then_some(())
        })
        .await?;
    mira.bot.close().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut mira = player(&addr, "Mira", LOGIN_PATH).await?;
    assert_eq!(chats(&mut mira.bot).await?[0].unread, 0, "read stays read");
    Ok(())
}

/// Reports about private chats count towards the automatic mute too: three
/// players who report their conversation with the same player mute them.
#[tokio::test]
async fn chat_reports_by_three_players_mute_automatically() -> TestResult {
    let addr = server().await;
    let mut pestkop = player(&addr, "Pestkop", REGISTER_PATH).await?;
    let pestkop_id = pestkop.id;
    let mut others = Vec::new();
    for name in ["Een", "Twee", "Drie"] {
        let mut other = player(&addr, name, REGISTER_PATH).await?;
        make_buren(&mut other, &mut pestkop, "Pestkop").await?;
        say(
            &mut pestkop.bot,
            other.id,
            &format!("jij bent stom, {name}"),
        )
        .await?;
        private(&mut pestkop.bot).await?;
        private(&mut other.bot).await?;
        other
            .bot
            .send(&ClientMsg::ReportChat {
                with: pestkop_id,
                reason: pixelplein_protocol::ReportReason::Bullying,
            })
            .await?;
        other
            .bot
            .expect(WAIT, |msg| {
                matches!(msg, ServerMsg::Notice { .. }).then_some(())
            })
            .await?;
        others.push(other);
    }
    let text = pestkop
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } if text.contains("automatisch gedempt") => {
                Some(text.clone())
            }
            _ => None,
        })
        .await?;
    assert!(text.contains("gemeld"), "{text}");
    say(&mut pestkop.bot, others[0].id, "nog eentje").await?;
    let refused = pestkop.bot.expect_error(ErrorCode::Muted).await?;
    assert!(refused.contains("automatisch gedempt"), "{refused}");
    Ok(())
}
