//! Sfeer en regels van een plek (Plek aanpassen, tabbladen Sfeer en
//! Regels): wie ze ziet, stilte, eigen filterwoorden, bouwers die
//! modereren, ruilen uit en door elkaar heen lopen.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    AvatarId, ChatMode, ClientMsg, ErrorCode, FloorEdge, ModAction, RoomId, RoomInfo, RoomOptions,
    RoomSettings, ServerMsg, TilePos,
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

async fn player(addr: &str, name: &str) -> Result<Bot, BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await
}

async fn create_room(bot: &mut Bot) -> Result<RoomId, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: "Eva's kamer".to_owned(),
        layout: "woonkamer".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.id),
        _ => None,
    })
    .await
}

fn settings(options: RoomOptions) -> RoomSettings {
    RoomSettings {
        name: "Eva's kamer".to_owned(),
        max_users: 10,
        options,
        ..RoomSettings::default()
    }
}

async fn updated(bot: &mut Bot) -> Result<RoomInfo, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomUpdated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

/// The owner saves `options`; returns the plek as the owner and as the
/// visitor see it.
async fn save(
    owner: &mut Bot,
    visitor: &mut Bot,
    options: RoomOptions,
) -> Result<(RoomInfo, RoomInfo), BotError> {
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: settings(options),
        })
        .await?;
    Ok((updated(owner).await?, updated(visitor).await?))
}

async fn say(bot: &mut Bot, text: &str) -> TestResult {
    bot.send(&ClientMsg::Chat {
        text: text.to_owned(),
        mode: ChatMode::Say,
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

fn avatar_of(room: &pixelplein_bot::JoinedRoom, name: &str) -> AvatarId {
    room.avatars
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.id)
        .expect("avatar in the plek")
}

/// Eva makes a plek and Pim comes in.
async fn eva_and_pim(addr: &str) -> Result<(Bot, Bot, RoomId), BotError> {
    let mut eva = player(addr, "Eva").await?;
    let room = create_room(&mut eva).await?;
    eva.join(room).await?;
    let mut pim = player(addr, "Pim").await?;
    pim.join(room).await?;
    Ok((eva, pim, room))
}

#[tokio::test]
async fn options_reach_everyone_but_only_the_owner_sees_the_filter_words() -> TestResult {
    let addr = server().await;
    let (mut eva, mut pim, room) = eva_and_pim(&addr).await?;
    let options = RoomOptions {
        light: 4,
        hide_walls: true,
        edge: FloorEdge::Thick,
        filter_words: vec!["taart".to_owned()],
        ..RoomOptions::default()
    };
    let (for_eva, for_pim) = save(&mut eva, &mut pim, options.clone()).await?;
    assert_eq!(for_eva.options, options);
    assert!(for_eva.may_moderate);
    assert_eq!(for_pim.options.light, 4);
    assert!(for_pim.options.hide_walls);
    assert_eq!(for_pim.options.edge, FloorEdge::Thick);
    assert!(for_pim.options.filter_words.is_empty());
    assert!(!for_pim.may_moderate);

    // Someone who comes in later sees them as well.
    let mut noor = player(&addr, "Noor").await?;
    let joined = noor.join(room).await?;
    assert_eq!(joined.info.options.light, 4);
    assert!(joined.info.options.filter_words.is_empty());

    // A word that is no word is refused.
    eva.send(&ClientMsg::UpdateRoom {
        settings: settings(RoomOptions {
            filter_words: vec!["t".to_owned()],
            ..RoomOptions::default()
        }),
    })
    .await?;
    eva.expect_error(ErrorCode::BadSettings).await?;
    Ok(())
}

#[tokio::test]
async fn quiet_and_own_filter_words_hold_for_the_chat() -> TestResult {
    let addr = server().await;
    let (mut eva, mut pim, _) = eva_and_pim(&addr).await?;
    save(
        &mut eva,
        &mut pim,
        RoomOptions {
            filter_words: vec!["taart".to_owned(), "koek*".to_owned()],
            ..RoomOptions::default()
        },
    )
    .await?;
    say(&mut pim, "Taart en koekjes!").await?;
    assert_eq!(heard(&mut eva).await?, "***** en *******!");

    save(
        &mut eva,
        &mut pim,
        RoomOptions {
            quiet: true,
            ..RoomOptions::default()
        },
    )
    .await?;
    say(&mut pim, "mag ik iets zeggen?").await?;
    pim.expect_error(ErrorCode::Muted).await?;
    say(&mut eva, "stilte graag").await?;
    assert_eq!(heard(&mut pim).await?, "stilte graag");
    Ok(())
}

#[tokio::test]
async fn builders_moderate_when_the_owner_allows_it() -> TestResult {
    let addr = server().await;
    let mut eva = player(&addr, "Eva").await?;
    let room = create_room(&mut eva).await?;
    eva.join(room).await?;
    let mut bas = player(&addr, "Bas").await?;
    let mut tim = player(&addr, "Tim").await?;
    for name in ["Bas", "Tim"] {
        eva.send(&ClientMsg::GiveRights { name: name.into() })
            .await?;
    }
    bas.join(room).await?;
    tim.join(room).await?;
    let mut pim = player(&addr, "Pim").await?;
    let joined = pim.join(room).await?;
    let pim_avatar = pim.avatar().expect("avatar");
    let tim_avatar = avatar_of(&joined, "Tim");

    // Not yet allowed.
    bas.send(&ClientMsg::Moderate {
        avatar: pim_avatar,
        action: ModAction::Mute,
    })
    .await?;
    bas.expect_error(ErrorCode::NotModerator).await?;

    save(
        &mut eva,
        &mut pim,
        RoomOptions {
            builders_moderate: true,
            ..RoomOptions::default()
        },
    )
    .await?;
    let for_bas = updated(&mut bas).await?;
    assert!(for_bas.may_moderate);

    bas.send(&ClientMsg::Moderate {
        avatar: pim_avatar,
        action: ModAction::Mute,
    })
    .await?;
    say(&mut pim, "hallo?").await?;
    pim.expect_error(ErrorCode::Muted).await?;

    // Another builder is left alone.
    bas.send(&ClientMsg::Moderate {
        avatar: tim_avatar,
        action: ModAction::Kick,
    })
    .await?;
    bas.expect_error(ErrorCode::BadTarget).await?;
    Ok(())
}

#[tokio::test]
async fn ruilen_can_be_turned_off() -> TestResult {
    let addr = server().await;
    let (mut eva, mut pim, _) = eva_and_pim(&addr).await?;
    save(
        &mut eva,
        &mut pim,
        RoomOptions {
            no_trade: true,
            ..RoomOptions::default()
        },
    )
    .await?;
    let eva_id = eva.user().expect("account").id;
    pim.send(&ClientMsg::RuilAsk { user: eva_id }).await?;
    let why = pim.expect_error(ErrorCode::NoRuil).await?;
    assert!(why.contains("geruild"), "{why}");
    Ok(())
}

#[tokio::test]
async fn players_walk_through_each_other_when_allowed() -> TestResult {
    let addr = server().await;
    let (mut eva, mut pim, _) = eva_and_pim(&addr).await?;
    save(
        &mut eva,
        &mut pim,
        RoomOptions {
            walk_through: true,
            ..RoomOptions::default()
        },
    )
    .await?;
    // Both walk to the same tile, and both end up on it.
    let spot = TilePos::new(5, 5);
    for bot in [&mut eva, &mut pim] {
        bot.send(&ClientMsg::WalkTo { pos: spot }).await?;
    }
    let pim_avatar = pim.avatar().expect("avatar");
    let eva_avatar = eva.avatar().expect("avatar");
    let mut arrived = std::collections::BTreeSet::new();
    while arrived.len() < 2 {
        let moves = eva
            .expect(WAIT, |msg| match msg {
                ServerMsg::AvatarMoves { moves } => Some(moves.clone()),
                _ => None,
            })
            .await?;
        for step in moves {
            if step.pos == spot && (step.id == pim_avatar || step.id == eva_avatar) {
                arrived.insert(step.id);
            }
        }
    }
    Ok(())
}
