//! Integratietest voor de spaarpaden: de stand komt bij het inloggen, wat
//! een speler doet telt op elk open pad, een niveau zegt wat de volgende
//! stap van de rondleiding is, en genoeg punten geven vanzelf een
//! beloning.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::spaarpad::{aantal, open_paden};
use pixelplein_protocol::{
    ChatMode, ClientMsg, ErrorCode, Flag, FlagStand, GestureKind, Pad, PadStand, RoomSummary,
    ServerMsg, Teller, UserId,
};
use pixelplein_server::knopen::today;
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server(spaarpad: bool) -> String {
    server_met_state(spaarpad).await.0
}

async fn server_met_state(spaarpad: bool) -> (String, AppState) {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            ..RoomTiming::default()
        },
        spaarpad,
        ..ServerConfig::default()
    };
    let state = AppState::new(config, Db::memory().await.expect("database"));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state.clone())).into_future());
    (addr.to_string(), state)
}

async fn speler(addr: &str, name: &str) -> Result<(Bot, UserId), BotError> {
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

async fn stand(bot: &mut Bot) -> Result<Vec<PadStand>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Spaarpad { paden } => Some(paden.clone()),
        _ => None,
    })
    .await
}

async fn create(bot: &mut Bot, name: &str) -> Result<RoomSummary, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: "woonkamer".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

/// Alles wat binnenkomt tot het even stil is.
async fn drain(bot: &mut Bot) -> Result<Vec<ServerMsg>, BotError> {
    let mut msgs = Vec::new();
    while let Some(msg) = bot.recv_timeout(Duration::from_millis(400)).await? {
        msgs.push(msg);
    }
    Ok(msgs)
}

fn notices(msgs: &[ServerMsg]) -> Vec<&str> {
    msgs.iter()
        .filter_map(|m| match m {
            ServerMsg::Notice { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn tellers(paden: &[PadStand], pad: Pad) -> &[pixelplein_protocol::TellerStand] {
    paden
        .iter()
        .find(|p| p.pad == pad.key())
        .map_or(&[], |p| p.tellers.as_slice())
}

#[tokio::test]
async fn stappen_niveaus_en_een_beloning() -> TestResult {
    let addr = server(true).await;
    let (mut ada, _) = speler(&addr, "Ada").await?;
    let paden = stand(&mut ada).await?;
    let open = open_paden(today());
    assert_eq!(paden.len(), open.len());
    assert!(
        paden.iter().all(|p| p.tellers.is_empty()),
        "nog niets gedaan"
    );
    let (mut bas, bas_id) = speler(&addr, "Bas").await?;

    // Ada bezoekt de plek van Bas, en Bas komt erbij.
    let plek = create(&mut bas, "Basplek").await?;
    ada.join(plek.id).await?;
    bas.join(plek.id).await?;
    ada.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarJoined { avatar } if avatar.user == bas_id => Some(()),
        _ => None,
    })
    .await?;
    drain(&mut ada).await?;

    // Iets zeggen: niveau 1, en de rondleiding wijst naar zwaaien.
    ada.send(&ClientMsg::Chat {
        text: "Hoi Bas!".into(),
        mode: ChatMode::Say,
    })
    .await?;
    let msgs = drain(&mut ada).await?;
    let teksten = notices(&msgs);
    assert!(
        teksten.iter().any(|t| t.starts_with("Spaarpad: Zeg iets")),
        "{teksten:?}"
    );
    assert!(
        teksten.contains(&"Volgende stap op het Spaarpad: Zwaai naar iemand."),
        "{teksten:?}"
    );

    // Zwaaien en een kaartje bekijken: samen 30 punten, de eerste
    // beloning van 50 Knopen komt vanzelf.
    ada.send(&ClientMsg::Gesture {
        kind: GestureKind::Wave,
    })
    .await?;
    ada.send(&ClientMsg::Kaartje { user: bas_id }).await?;
    let msgs = drain(&mut ada).await?;
    let teksten = notices(&msgs);
    assert!(
        teksten.contains(&"Beloning op het Spaarpad: 50 Knopen!"),
        "{teksten:?}"
    );
    let saldo = msgs.iter().rev().find_map(|m| match m {
        ServerMsg::Wallet { knopen, .. } => Some(*knopen),
        _ => None,
    });
    assert_eq!(saldo, Some(START_KNOPEN + DAY_BONUS + 50));

    // De stand klopt, op elk open pad.
    ada.send(&ClientMsg::ListSpaarpad).await?;
    let paden = stand(&mut ada).await?;
    let start = tellers(&paden, Pad::Start);
    for teller in [
        Teller::Praat,
        Teller::Zwaai,
        Teller::Kaartje,
        Teller::BezoekPlek,
    ] {
        assert_eq!(aantal(start, teller), 1, "{teller:?}: {start:?}");
    }
    assert_eq!(Pad::Start.punten(start), 40);
    if let Some(winter) = open.iter().find(|p| p.seizoen()) {
        // Op het Winterpad telt bezoeken en praten ook; kaartjes niet.
        let w = tellers(&paden, *winter);
        assert_eq!(aantal(w, Teller::Praat), 1, "{w:?}");
        assert_eq!(aantal(w, Teller::Kaartje), 0, "{w:?}");
    }
    Ok(())
}

#[tokio::test]
async fn zonder_spaarpad_geen_stand() -> TestResult {
    let addr = server(false).await;
    let (mut cor, _) = speler(&addr, "Cor").await?;
    cor.send(&ClientMsg::ListSpaarpad).await?;
    assert!(stand(&mut cor).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_geen_stand_en_geen_stappen() -> TestResult {
    let (addr, state) = server_met_state(true).await;
    state
        .flags
        .zet(&state.db, Flag::Spaarpad, FlagStand::Uit, None)
        .await
        .expect("flag");
    let (mut dirk, _) = speler(&addr, "Dirk").await?;
    dirk.send(&ClientMsg::ListSpaarpad).await?;
    dirk.expect_error(ErrorCode::FeatureOff).await?;
    // Wat hij doet, telt niet: kopen staat op het Spaarpad, maar komt
    // niet in de database.
    dirk.send(&ClientMsg::Buy {
        def: "stoel".into(),
        key: 1,
    })
    .await?;
    let msgs = drain(&mut dirk).await?;
    assert!(
        !msgs.iter().any(|m| matches!(m, ServerMsg::Spaarpad { .. })),
        "{msgs:?}"
    );
    let id = dirk.user().expect("welcome").id;
    assert!(
        state
            .db
            .spaarpad(id, Pad::Start)
            .await
            .expect("pad")
            .is_empty()
    );
    Ok(())
}
