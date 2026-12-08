//! Integration test for Kleurvlak (M14): four bots play a whole game.
//! Each walks its own lane, so the result is fixed: Oranje (the first and
//! third to come in) colours two long lanes, Blauw two short ones.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::kleurvlak::REWARD;
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::{
    AvatarId, ClientMsg, ErrorCode, KLEURVLAK_ID, KleurvlakPhase, KleurvlakState, PLEIN_ID,
    ServerMsg, TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(10);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(20),
            idle_timeout: Duration::from_millis(500),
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
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    bot.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::Buren { .. }).then_some(())
    })
    .await?;
    Ok(bot)
}

async fn game(bot: &mut Bot, phase: KleurvlakPhase) -> Result<KleurvlakState, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Kleurvlak { game } if game.phase == phase => Some(game.clone()),
        _ => None,
    })
    .await
}

/// Walks to `to` and waits until there.
async fn walk(bot: &mut Bot, to: TilePos) -> TestResult {
    let me = bot.avatar().expect("in a plek");
    bot.send(&ClientMsg::WalkTo { pos: to }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarMoves { moves } => moves
            .iter()
            .any(|s| s.id == me && s.pos == to)
            .then_some(()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn four_bots_play_a_whole_game() -> TestResult {
    let addr = server().await;
    let mut bots = Vec::new();
    for name in ["Anna", "Bram", "Cleo", "Daan"] {
        let mut bot = player(&addr, name).await?;
        bot.join(KLEURVLAK_ID).await?;
        let state = game(&mut bot, KleurvlakPhase::Waiting).await?;
        assert!(state.teams.is_empty());
        bots.push(bot);
    }
    let ids: Vec<AvatarId> = bots.iter().map(|b| b.avatar().expect("in")).collect();

    // Everyone to the start of their lane; that does not count yet.
    let lanes = [1, 3, 5, 7];
    for (bot, y) in bots.iter_mut().zip(lanes) {
        walk(bot, TilePos::new(1, y)).await?;
    }

    // Anna starts; after the countdown the teams are made in order of
    // arrival.
    bots[0].send(&ClientMsg::KleurvlakStart).await?;
    for bot in &mut bots {
        game(bot, KleurvlakPhase::Countdown).await?;
    }
    let mut playing = Vec::new();
    for bot in &mut bots {
        playing.push(game(bot, KleurvlakPhase::Playing).await?);
    }
    let state = &playing[0];
    assert_eq!(state.team_of(ids[0]), Some(0));
    assert_eq!(state.team_of(ids[1]), Some(1));
    assert_eq!(state.team_of(ids[2]), Some(0));
    assert_eq!(state.team_of(ids[3]), Some(1));

    // Oranje walks two lanes of ten tiles, Blauw lanes of four and three.
    let ends = [10, 4, 10, 3];
    for ((bot, y), x) in bots.iter_mut().zip(lanes).zip(ends) {
        bot.send(&ClientMsg::WalkTo {
            pos: TilePos::new(x, y),
        })
        .await?;
    }
    let mut results = Vec::new();
    for bot in &mut bots {
        results.push(game(bot, KleurvlakPhase::Result).await?);
    }
    let result = &results[0];
    assert!(
        results.iter().all(|r| r == result),
        "everyone sees the same"
    );
    let scores: Vec<u16> = result.teams.iter().map(|t| t.score).collect();
    assert_eq!(scores, [20, 7]);
    assert_eq!(result.winners, [0]);

    // The winners get Knopen; the others do not.
    let start = START_KNOPEN + DAY_BONUS;
    for (i, bot) in bots.iter_mut().enumerate() {
        if i % 2 == 0 {
            let knopen = bot
                .expect(WAIT, |msg| match msg {
                    ServerMsg::Wallet { knopen, .. } => Some(*knopen),
                    _ => None,
                })
                .await?;
            assert_eq!(knopen, start + REWARD);
        } else {
            while let Some(msg) = bot.recv_timeout(Duration::from_millis(200)).await? {
                assert!(
                    !matches!(msg, ServerMsg::Wallet { .. }),
                    "no reward for Blauw"
                );
                if matches!(&msg, ServerMsg::Kleurvlak { game } if game.phase == KleurvlakPhase::Waiting)
                {
                    break;
                }
            }
        }
    }

    // Then the next game can start.
    let waiting = game(&mut bots[0], KleurvlakPhase::Waiting).await?;
    assert!(waiting.teams.is_empty() && waiting.winners.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_game_needs_two_players_and_the_kleurvlak_plek() -> TestResult {
    let addr = server().await;
    let mut bot = Bot::login(&format!("ws://{addr}/ws"), "Alleen").await?;
    bot.join(PLEIN_ID).await?;
    bot.send(&ClientMsg::KleurvlakStart).await?;
    bot.expect_error(ErrorCode::CannotUse).await?;
    bot.join(KLEURVLAK_ID).await?;
    bot.send(&ClientMsg::KleurvlakStart).await?;
    let why = bot.expect_error(ErrorCode::CannotUse).await?;
    assert!(why.contains("twee"), "{why}");

    // A guest can play along; someone who comes in late sees the field.
    let mut other = Bot::login(&format!("ws://{addr}/ws"), "Ook").await?;
    other.join(KLEURVLAK_ID).await?;
    other.send(&ClientMsg::KleurvlakStart).await?;
    game(&mut bot, KleurvlakPhase::Playing).await?;
    walk(&mut bot, TilePos::new(5, 2)).await?;
    let mut late = Bot::login(&format!("ws://{addr}/ws"), "Laat").await?;
    late.join(KLEURVLAK_ID).await?;
    let state = game(&mut late, KleurvlakPhase::Playing).await?;
    assert_eq!(state.team_of(late.avatar().expect("in")), None, "watches");
    let tiles = late
        .expect(WAIT, |msg| match msg {
            ServerMsg::TilesColoured { tiles } => Some(tiles.clone()),
            _ => None,
        })
        .await?;
    assert!(tiles.iter().any(|t| t.pos == TilePos::new(5, 2)));
    Ok(())
}
