//! Integration tests for moderation and safety (M15), one or more per
//! measure: the word filter, muting, sending away and banning by the
//! owner, reports, beheerders with a global ban, and the tighter limits.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    AvatarId, ChatMode, ClientMsg, ErrorCode, ModAction, PLEIN_ID, PROEFPLEK_ID, Report,
    ReportReason, RoomId, ServerMsg, UserId,
};
use pixelplein_server::filter::WordFilter;
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

fn config() -> ServerConfig {
    ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            idle_timeout: Duration::from_millis(300),
            ..RoomTiming::default()
        },
        ..ServerConfig::default()
    }
}

async fn start(state: AppState) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

/// A server and its database, for making beheerders.
async fn server() -> (String, Db) {
    let db = Db::memory().await.expect("database");
    let addr = start(AppState::new(config(), db.clone())).await;
    (addr, db)
}

fn ws(addr: &str) -> String {
    format!("ws://{addr}/ws")
}

fn creds(name: &str) -> Registration {
    Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    }
}

/// Registers an account and returns its session token.
async fn register(addr: &str, name: &str) -> Result<String, BotError> {
    let (status, body) = post_json(addr, REGISTER_PATH, &creds(name)).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    Ok(session.token)
}

/// Registers an account and connects a bot with its token.
async fn player(addr: &str, name: &str) -> Result<Bot, BotError> {
    let token = register(addr, name).await?;
    Bot::login_token(&ws(addr), &token).await
}

async fn create_room(bot: &mut Bot, name: &str) -> Result<RoomId, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: "woonkamer".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.id),
        _ => None,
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

async fn say(bot: &mut Bot, text: &str) -> TestResult {
    bot.send(&ClientMsg::Chat {
        text: text.to_owned(),
        mode: ChatMode::Say,
    })
    .await
}

/// Waits for a chat line and returns its text.
async fn heard(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ChatMessage { text, .. } => Some(text.clone()),
        _ => None,
    })
    .await
}

async fn moderate(bot: &mut Bot, avatar: AvatarId, action: ModAction) -> TestResult {
    bot.send(&ClientMsg::Moderate { avatar, action }).await
}

async fn bans(bot: &mut Bot) -> Result<Vec<String>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomBans { names } => Some(names.clone()),
        _ => None,
    })
    .await
}

async fn reports(bot: &mut Bot) -> Result<Vec<Report>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Reports { reports } => Some(reports.clone()),
        _ => None,
    })
    .await
}

/// Waits until the server closes the connection, and returns the error
/// it sent last.
async fn closed(bot: &mut Bot) -> Option<ErrorCode> {
    let mut last = None;
    loop {
        match bot.recv_timeout(WAIT).await {
            Ok(Some(ServerMsg::Error { code, .. })) => last = Some(code),
            Ok(Some(_)) => {}
            Ok(None) => panic!("the connection stayed open"),
            Err(_) => return last,
        }
    }
}

fn avatar_of(room: &pixelplein_bot::JoinedRoom, name: &str) -> AvatarId {
    room.avatars
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.id)
        .expect("avatar in the plek")
}

#[tokio::test]
async fn chat_is_filtered_with_the_configured_list() -> TestResult {
    let (addr, _) = server().await;
    let mut a = Bot::login(&ws(&addr), "Anna").await?;
    let mut b = Bot::login(&ws(&addr), "Bram").await?;
    a.join(PLEIN_ID).await?;
    b.join(PLEIN_ID).await?;
    say(&mut a, "wat een kut spel, KANKER zeg").await?;
    assert_eq!(heard(&mut b).await?, "wat een *** spel, ****** zeg");
    say(&mut a, "hoera, ik heb een stoel").await?;
    assert_eq!(heard(&mut b).await?, "hoera, ik heb een stoel");

    // Another list, as PIXELPLEIN_WOORDFILTER would give.
    let state = AppState::new(config(), Db::memory().await.expect("database"))
        .with_filter(WordFilter::parse("# eigen lijst\ntegel*\n"));
    let addr = start(state).await;
    let mut a = Bot::login(&ws(&addr), "Anna").await?;
    let mut b = Bot::login(&ws(&addr), "Bram").await?;
    a.join(PLEIN_ID).await?;
    b.join(PLEIN_ID).await?;
    say(&mut a, "mooie tegels, kut").await?;
    assert_eq!(heard(&mut b).await?, "mooie ******, kut");
    Ok(())
}

#[tokio::test]
async fn names_with_filtered_words_are_refused() -> TestResult {
    let (addr, _) = server().await;
    let (status, body) = post_json(&addr, REGISTER_PATH, &creds("DeKankerKoning")).await?;
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("bad_name"), "{body}");

    let mut owner = player(&addr, "Eva").await?;
    owner
        .send(&ClientMsg::CreateRoom {
            name: "Fuck deze plek".into(),
            layout: "woonkamer".into(),
        })
        .await?;
    owner.expect_error(ErrorCode::BadSettings).await?;
    Ok(())
}

#[tokio::test]
async fn the_owner_mutes_sends_away_and_bans() -> TestResult {
    let (addr, _) = server().await;
    let mut owner = player(&addr, "Eva").await?;
    let room = create_room(&mut owner, "Eva's kamer").await?;
    owner.join(room).await?;
    let mut pim = player(&addr, "Pim").await?;
    let joined = pim.join(room).await?;
    let pim_avatar = pim.avatar().expect("avatar");
    let eva_avatar = avatar_of(&joined, "Eva");

    // A visitor may not moderate.
    moderate(&mut pim, eva_avatar, ModAction::Mute).await?;
    pim.expect_error(ErrorCode::NotModerator).await?;

    // Muted: no chat until unmuted.
    moderate(&mut owner, pim_avatar, ModAction::Mute).await?;
    assert!(notice(&mut pim).await?.contains("gedempt"));
    assert!(notice(&mut owner).await?.contains("Pim is gedempt"));
    say(&mut pim, "hallo?").await?;
    pim.expect_error(ErrorCode::Muted).await?;
    moderate(&mut owner, pim_avatar, ModAction::Unmute).await?;
    notice(&mut pim).await?;
    say(&mut pim, "dank je").await?;
    assert_eq!(heard(&mut owner).await?, "dank je");

    // Sent away: to Het Plein, and back in is fine.
    moderate(&mut owner, pim_avatar, ModAction::Kick).await?;
    assert!(notice(&mut pim).await?.contains("weggestuurd"));
    assert_eq!(pim.arrival().await?.id, PLEIN_ID);
    let joined = pim.join(room).await?;
    assert_eq!(joined.id, room);

    // Banned: to Het Plein, and kept out until the owner lifts the ban.
    let pim_avatar = pim.avatar().expect("avatar");
    moderate(&mut owner, pim_avatar, ModAction::Ban).await?;
    assert!(notice(&mut pim).await?.contains("verbannen"));
    assert_eq!(pim.arrival().await?.id, PLEIN_ID);
    assert_eq!(bans(&mut owner).await?, vec!["Pim".to_owned()]);
    pim.send(&ClientMsg::JoinRoom {
        room_id: room,
        password: None,
    })
    .await?;
    pim.expect_error(ErrorCode::Banned).await?;

    owner
        .send(&ClientMsg::LiftBan { name: "pim".into() })
        .await?;
    assert!(bans(&mut owner).await?.is_empty());
    assert_eq!(pim.join(room).await?.id, room);

    // The owner cannot be touched, and in Pixelplein's own Plekken only
    // beheerders moderate.
    moderate(&mut owner, eva_avatar, ModAction::Kick).await?;
    owner.expect_error(ErrorCode::BadTarget).await?;
    owner.join(PROEFPLEK_ID).await?;
    pim.join(PROEFPLEK_ID).await?;
    let pim_avatar = pim.avatar().expect("avatar");
    moderate(&mut owner, pim_avatar, ModAction::Mute).await?;
    owner.expect_error(ErrorCode::NotModerator).await?;
    Ok(())
}

#[tokio::test]
async fn a_ban_from_a_plek_survives_a_restart() -> TestResult {
    let db = Db::memory().await.expect("database");
    let addr = start(AppState::new(config(), db.clone())).await;
    let mut owner = player(&addr, "Eva").await?;
    let room = create_room(&mut owner, "Eva's kamer").await?;
    owner.join(room).await?;
    let pim_token = register(&addr, "Pim").await?;
    let mut pim = Bot::login_token(&ws(&addr), &pim_token).await?;
    pim.join(room).await?;
    let pim_avatar = pim.avatar().expect("avatar");
    moderate(&mut owner, pim_avatar, ModAction::Ban).await?;
    bans(&mut owner).await?;
    owner.close().await;
    pim.close().await;

    let addr = start(AppState::new(config(), db)).await;
    let mut pim = Bot::login_token(&ws(&addr), &pim_token).await?;
    pim.send(&ClientMsg::JoinRoom {
        room_id: room,
        password: None,
    })
    .await?;
    pim.expect_error(ErrorCode::Banned).await?;
    Ok(())
}

#[tokio::test]
async fn reports_are_kept_with_the_chat_for_beheerders() -> TestResult {
    let (addr, db) = server().await;
    let mut mira = player(&addr, "Mira").await?;
    let mut gast = Bot::login(&ws(&addr), "Gast777").await?;
    mira.join(PLEIN_ID).await?;
    let joined = gast.join(PLEIN_ID).await?;
    let mira_avatar = avatar_of(&joined, "Mira");
    let gast_avatar = gast.avatar().expect("avatar");

    say(&mut gast, "ga weg jij").await?;
    heard(&mut mira).await?;
    mira.send(&ClientMsg::Report {
        avatar: gast_avatar,
        reason: ReportReason::Bullying,
    })
    .await?;
    assert!(notice(&mut mira).await?.contains("Gast777"));
    // Nobody reports themselves, and nobody floods the beheerders.
    mira.send(&ClientMsg::Report {
        avatar: mira_avatar,
        reason: ReportReason::Other,
    })
    .await?;
    mira.expect_error(ErrorCode::BadTarget).await?;
    mira.send(&ClientMsg::Report {
        avatar: gast_avatar,
        reason: ReportReason::Spam,
    })
    .await?;
    notice(&mut mira).await?;
    mira.send(&ClientMsg::Report {
        avatar: gast_avatar,
        reason: ReportReason::Spam,
    })
    .await?;
    mira.expect_error(ErrorCode::RateLimited).await?;

    // Players cannot read reports.
    mira.send(&ClientMsg::ListReports).await?;
    mira.expect_error(ErrorCode::NotModerator).await?;

    register(&addr, "Beheer").await?;
    db.set_admin("Beheer", true).await.expect("beheerder");
    let (_, body) = post_json(&addr, LOGIN_PATH, &creds("Beheer")).await?;
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut admin = Bot::connect(&ws(&addr)).await?;
    admin
        .send(&ClientMsg::Hello {
            version: pixelplein_bot::protocol_version(),
            token: Some(session.token),
        })
        .await?;
    let is_admin = admin
        .expect(WAIT, |msg| match msg {
            ServerMsg::Welcome { admin, .. } => Some(*admin),
            _ => None,
        })
        .await?;
    assert!(is_admin);
    admin.send(&ClientMsg::ListReports).await?;
    let open = reports(&mut admin).await?;
    assert_eq!(open.len(), 2);
    let first = open.last().expect("first report");
    assert_eq!(first.reporter, "Mira");
    assert_eq!(first.target, "Gast777");
    assert!(!first.target_guest, "there are no guests");
    assert_eq!(first.room, "Het Plein");
    assert_eq!(first.reason, ReportReason::Bullying);
    assert_eq!(first.chat, vec!["Gast777: ga weg jij".to_owned()]);

    admin
        .send(&ClientMsg::HandleReport { id: first.id })
        .await?;
    assert_eq!(reports(&mut admin).await?.len(), 1);
    Ok(())
}

/// Logs a beheerder in, in Het Plein.
async fn beheerder(addr: &str, db: &Db) -> Result<Bot, BotError> {
    let token = register(addr, "Beheer").await?;
    db.set_admin("Beheer", true).await.expect("beheerder");
    // The role is read on login: a new session.
    let _ = token;
    let (_, body) = post_json(addr, LOGIN_PATH, &creds("Beheer")).await?;
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut admin = Bot::login_token(&ws(addr), &session.token).await?;
    admin.join(PLEIN_ID).await?;
    Ok(admin)
}

#[tokio::test]
async fn a_beheerder_bans_from_all_of_pixelplein() -> TestResult {
    let (addr, db) = server().await;
    let mut admin = beheerder(&addr, &db).await?;
    let pim_token = register(&addr, "Pim").await?;
    let mut pim = Bot::login_token(&ws(&addr), &pim_token).await?;
    pim.join(PROEFPLEK_ID).await?;
    let pim_id = pim.user().expect("welcome").id;

    // Players cannot.
    pim.send(&ClientMsg::GlobalBan {
        user: UserId(1),
        days: 7,
    })
    .await?;
    pim.expect_error(ErrorCode::NotModerator).await?;

    // An account elsewhere: the connection closes, logging in is refused
    // and the old session is gone.
    admin
        .send(&ClientMsg::GlobalBan {
            user: pim_id,
            days: 7,
        })
        .await?;
    assert!(notice(&mut admin).await?.contains("Pim is verbannen"));
    assert_eq!(closed(&mut pim).await, Some(ErrorCode::BannedEverywhere));
    let (status, body) = post_json(&addr, LOGIN_PATH, &creds("Pim")).await?;
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("banned"), "{body}");
    let mut again = Bot::connect(&ws(&addr)).await?;
    again
        .send(&ClientMsg::Hello {
            version: pixelplein_bot::protocol_version(),
            token: Some(pim_token),
        })
        .await?;
    again.expect_error(ErrorCode::BadToken).await?;

    // Someone in the same Plek is sent away, and cannot log in again.
    let mut gast = Bot::login(&ws(&addr), "Gast99").await?;
    gast.join(PLEIN_ID).await?;
    let gast_id = gast.user().expect("welcome").id;
    admin
        .send(&ClientMsg::GlobalBan {
            user: gast_id,
            days: 1,
        })
        .await?;
    notice(&mut admin).await?;
    assert_eq!(closed(&mut gast).await, Some(ErrorCode::BannedEverywhere));
    let refused = pixelplein_bot::account_token(&ws(&addr), "Gast99").await;
    assert!(
        matches!(&refused, Err(BotError::Http(why)) if why.contains("403")),
        "{refused:?}"
    );

    // Lifted: Pim can log in again.
    admin
        .send(&ClientMsg::GlobalBan {
            user: pim_id,
            days: 0,
        })
        .await?;
    assert!(notice(&mut admin).await?.contains("opgeheven"));
    let (status, _) = post_json(&addr, LOGIN_PATH, &creds("Pim")).await?;
    assert_eq!(status, 200);
    Ok(())
}

#[tokio::test]
async fn a_beheerder_moderates_in_every_plek() -> TestResult {
    let (addr, db) = server().await;
    let mut admin = beheerder(&addr, &db).await?;
    let mut gast = Bot::login(&ws(&addr), "Roeper").await?;
    gast.join(PLEIN_ID).await?;
    let gast_avatar = gast.avatar().expect("avatar");

    moderate(&mut admin, gast_avatar, ModAction::Mute).await?;
    notice(&mut gast).await?;
    say(&mut gast, "hallo").await?;
    gast.expect_error(ErrorCode::Muted).await?;
    // Het Plein has no other place to send someone to.
    moderate(&mut admin, gast_avatar, ModAction::Kick).await?;
    admin.expect_error(ErrorCode::CannotUse).await?;

    // In a player's Plek too.
    let mut owner = player(&addr, "Eva").await?;
    let room = create_room(&mut owner, "Eva's kamer").await?;
    owner.join(room).await?;
    gast.join(room).await?;
    admin.join(room).await?;
    let gast_avatar = gast.avatar().expect("avatar");
    moderate(&mut admin, gast_avatar, ModAction::Kick).await?;
    notice(&mut gast).await?;
    assert_eq!(gast.arrival().await?.id, PLEIN_ID);
    Ok(())
}

#[tokio::test]
async fn saying_the_same_thing_again_and_again_is_refused() -> TestResult {
    let (addr, _) = server().await;
    let mut a = Bot::login(&ws(&addr), "Spammer").await?;
    a.join(PLEIN_ID).await?;
    say(&mut a, "koop nu!").await?;
    heard(&mut a).await?;
    say(&mut a, "Koop nu!").await?;
    heard(&mut a).await?;
    say(&mut a, "KOOP NU!").await?;
    a.expect_error(ErrorCode::RateLimited).await?;
    say(&mut a, "sorry").await?;
    assert_eq!(heard(&mut a).await?, "sorry");
    Ok(())
}

#[tokio::test]
async fn a_connection_must_say_hello_in_time() -> TestResult {
    let state = AppState::new(
        ServerConfig {
            hello_timeout: Duration::from_millis(200),
            ..config()
        },
        Db::memory().await.expect("database"),
    );
    let addr = start(state).await;
    let mut silent = Bot::connect(&ws(&addr)).await?;
    assert_eq!(closed(&mut silent).await, Some(ErrorCode::NotLoggedIn));
    // Saying hello in time keeps the connection.
    let mut polite = Bot::login(&ws(&addr), "Beleefd").await?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    polite.join(PLEIN_ID).await?;
    Ok(())
}

#[tokio::test]
async fn new_accounts_are_limited() -> TestResult {
    let state = AppState::new(
        ServerConfig {
            new_accounts: 2,
            ..config()
        },
        Db::memory().await.expect("database"),
    );
    let addr = start(state).await;

    let mut first = player(&addr, "Eerste").await?;
    first.join(PLEIN_ID).await?;
    register(&addr, "Tweede").await?;
    let (status, body) = post_json(&addr, REGISTER_PATH, &creds("Derde")).await?;
    assert_eq!(status, 429, "{body}");
    Ok(())
}

/// Waits for an automatic mute notice and returns it; refusals on the
/// way there are what led to it.
async fn auto_muted(bot: &mut Bot) -> Result<String, BotError> {
    loop {
        match bot.recv_timeout(WAIT).await? {
            Some(ServerMsg::Notice { text }) if text.contains("automatisch gedempt") => {
                return Ok(text);
            }
            Some(_) => {}
            None => return Err(BotError::Timeout),
        }
    }
}

/// After an automatic mute, chat is refused.
async fn expect_muted(bot: &mut Bot) -> TestResult {
    say(bot, "mag ik weer?").await?;
    let text = bot.expect_error(ErrorCode::Muted).await?;
    assert!(text.contains("automatisch gedempt"), "{text}");
    Ok(())
}

#[tokio::test]
async fn swearing_again_and_again_mutes_automatically() -> TestResult {
    let (addr, db) = server().await;
    let mut anna = player(&addr, "Anna").await?;
    anna.join(PLEIN_ID).await?;
    for line in ["kut", "echt kut", "zo kut dit"] {
        say(&mut anna, line).await?;
    }
    let text = auto_muted(&mut anna).await?;
    assert!(text.contains("5 minuten"), "{text}");
    expect_muted(&mut anna).await?;

    let log = db.moderation_log(10).await.expect("log");
    let line = log.first().expect("a line in the log");
    assert_eq!(
        (
            line.action.as_str(),
            line.reason.as_str(),
            line.target_name.as_str()
        ),
        ("demp", "filter", "Anna")
    );
    assert_eq!(line.minutes, Some(5));
    assert_eq!(line.by_name, "", "the server did it by itself");

    // The beheerders find it with their reports, with the chat.
    let mut admin = beheerder(&addr, &db).await?;
    admin.send(&ClientMsg::ListReports).await?;
    let open = reports(&mut admin).await?;
    let report = open.first().expect("an automatic report");
    assert_eq!(report.reporter, "Pixelplein (automatisch)");
    assert_eq!(report.target, "Anna");
    assert_eq!(report.reason, ReportReason::Language);
    assert_eq!(report.chat.len(), 2, "{:?}", report.chat);

    // A beheerder can lift the automatic mute, in any Plek.
    let anna_avatar = anna.avatar().expect("avatar");
    moderate(&mut admin, anna_avatar, ModAction::Unmute).await?;
    notice(&mut anna).await?;
    say(&mut anna, "sorry").await?;
    assert_eq!(heard(&mut anna).await?, "sorry");
    Ok(())
}

#[tokio::test]
async fn spamming_mutes_automatically() -> TestResult {
    let (addr, db) = server().await;
    let mut spammer = player(&addr, "Spammer").await?;
    spammer.join(PLEIN_ID).await?;
    for i in 0..9 {
        say(&mut spammer, &format!("koop nu {i}")).await?;
    }
    auto_muted(&mut spammer).await?;
    expect_muted(&mut spammer).await?;
    let log = db.moderation_log(10).await.expect("log");
    assert_eq!(log.first().map(|l| l.reason.as_str()), Some("spam"));
    Ok(())
}

#[tokio::test]
async fn reports_by_three_players_mute_automatically() -> TestResult {
    let (addr, db) = server().await;
    let mut pestkop = player(&addr, "Pestkop").await?;
    pestkop.join(PLEIN_ID).await?;
    let target = pestkop.avatar().expect("avatar");
    for name in ["Een", "Twee", "Drie"] {
        let mut reporter = player(&addr, name).await?;
        reporter.join(PLEIN_ID).await?;
        reporter
            .send(&ClientMsg::Report {
                avatar: target,
                reason: ReportReason::Bullying,
            })
            .await?;
        notice(&mut reporter).await?;
    }
    let text = auto_muted(&mut pestkop).await?;
    assert!(text.contains("gemeld"), "{text}");
    expect_muted(&mut pestkop).await?;
    let log = db.moderation_log(10).await.expect("log");
    assert_eq!(log.first().map(|l| l.reason.as_str()), Some("meldingen"));
    Ok(())
}

#[tokio::test]
async fn only_a_beheerder_announces_and_everyone_may_think() -> TestResult {
    let (addr, db) = server().await;
    let mut admin = beheerder(&addr, &db).await?;
    let mut gast = player(&addr, "Denker").await?;
    gast.join(PLEIN_ID).await?;

    let announce = |text: &str| ClientMsg::Chat {
        text: text.to_owned(),
        mode: ChatMode::Announce,
    };
    gast.send(&announce("ik ben de baas")).await?;
    gast.expect_error(ErrorCode::NoRights).await?;

    admin.send(&announce("Het zwembad sluit zo")).await?;
    let heard = gast
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { text, mode, .. } => Some((text.clone(), *mode)),
            _ => None,
        })
        .await?;
    assert_eq!(
        heard,
        ("Het zwembad sluit zo".to_owned(), ChatMode::Announce)
    );

    gast.send(&ClientMsg::Chat {
        text: "zou er taart zijn?".to_owned(),
        mode: ChatMode::Think,
    })
    .await?;
    let thought = admin
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { text, mode, .. } if *mode == ChatMode::Think => {
                Some(text.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(thought, "zou er taart zijn?");
    Ok(())
}
