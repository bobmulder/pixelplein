//! Behang, vloerpatronen en uitzichten: kopen op de Markt, kiezen in de
//! instellingen van je plek, en wie binnen is ziet het.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, account_token};
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::patroon::{PRIJS_BEHANG, PRIJS_UITZICHT};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{ClientMsg, ErrorCode, RoomInfo, RoomSettings, ServerMsg};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

/// Logt in en geeft de bot met de patronen die na het inloggen kwamen.
async fn player(addr: &str, name: &str) -> Result<(Bot, Vec<String>), BotError> {
    let url = format!("ws://{addr}/ws");
    let token = account_token(&url, name).await?;
    let mut bot = Bot::login_token(&url, &token).await?;
    let patronen = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Patronen { patronen } => Some(patronen.clone()),
            _ => None,
        })
        .await?;
    Ok((bot, patronen))
}

/// Koopt `patroon`: het saldo meteen na de aankoop, en na een eventuele
/// beloning voor de dagopdracht.
async fn koop(bot: &mut Bot, patroon: &str, key: u32) -> Result<(u32, u32), BotError> {
    bot.send(&ClientMsg::KoopPatroon {
        patroon: patroon.to_owned(),
        key,
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::PatroonGekocht { key: k, patroon: p } if *k == key => {
            assert_eq!(p, patroon);
            Some(())
        }
        _ => None,
    })
    .await?;
    let knopen = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Wallet { knopen, .. } => Some(*knopen),
            _ => None,
        })
        .await?;
    // Was kopen een dagopdracht, dan komt er nog een saldo met de beloning.
    let mut na = knopen;
    while let Some(msg) = bot.recv_timeout(Duration::from_millis(200)).await? {
        if let ServerMsg::Wallet { knopen, .. } = msg {
            na = knopen;
        }
    }
    Ok((knopen, na))
}

fn settings(wall_pattern: u8, floor_pattern: u8, view: u8) -> RoomSettings {
    RoomSettings {
        name: "Kamer met uitzicht".to_owned(),
        max_users: DEFAULT_ROOM_USERS,
        wall_pattern,
        floor_pattern,
        view,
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

#[tokio::test]
async fn patronen_kopen_kiezen_en_zien() -> TestResult {
    let addr = server().await;
    let (mut owner, patronen) = player(&addr, "Behanger").await?;
    assert!(patronen.is_empty(), "een nieuw account heeft nog niets");

    owner
        .send(&ClientMsg::CreateRoom {
            name: "Kamer met uitzicht".into(),
            layout: "kamertje".into(),
        })
        .await?;
    let room = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomCreated { room } => Some(room.clone()),
            _ => None,
        })
        .await?;
    owner.join(room.id).await?;

    // Niet gekocht: niet te kiezen.
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: settings(1, 0, 0),
        })
        .await?;
    let fout = owner.expect_error(ErrorCode::BadSettings).await?;
    assert!(fout.contains("Markt"), "{fout}");
    // Een nummer dat niet bestaat ook niet.
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: settings(0, 0, 200),
        })
        .await?;
    owner.expect_error(ErrorCode::BadSettings).await?;

    // Kopen. Gratis patronen en onzin staan niet op de Markt.
    for onzin in ["behang:effen", "behang:goud", "strepen"] {
        owner
            .send(&ClientMsg::KoopPatroon {
                patroon: onzin.into(),
                key: 1,
            })
            .await?;
        owner.expect_error(ErrorCode::NotForSale).await?;
    }
    let (knopen, na) = koop(&mut owner, "behang:strepen", 2).await?;
    assert_eq!(knopen, START_KNOPEN + DAY_BONUS - PRIJS_BEHANG);
    let (knopen, _) = koop(&mut owner, "uitzicht:zee", 3).await?;
    assert_eq!(knopen, na - PRIJS_UITZICHT);
    // Een tweede keer kopen hoeft niet.
    owner
        .send(&ClientMsg::KoopPatroon {
            patroon: "behang:strepen".into(),
            key: 4,
        })
        .await?;
    owner.expect_error(ErrorCode::NotForSale).await?;

    // Een bezoeker kijkt mee.
    let (mut visitor, _) = player(&addr, "Kijker").await?;
    visitor.join(room.id).await?;

    // Het vloerpatroon is nog niet gekocht: alles of niets.
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: settings(1, 1, 2),
        })
        .await?;
    owner.expect_error(ErrorCode::BadSettings).await?;
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: settings(1, 0, 2),
        })
        .await?;
    let info = updated(&mut owner).await?;
    assert_eq!(
        (info.wall_pattern, info.floor_pattern, info.view),
        (1, 0, 2)
    );
    let seen = updated(&mut visitor).await?;
    assert_eq!((seen.wall_pattern, seen.view), (1, 2));

    // De bezoeker mag het niet veranderen, ook niet met eigen patronen.
    visitor
        .send(&ClientMsg::UpdateRoom {
            settings: settings(0, 0, 0),
        })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;

    // Opnieuw inloggen: de patronen en de plek zijn bewaard.
    owner.close().await;
    let (mut owner, patronen) = player(&addr, "Behanger").await?;
    assert_eq!(patronen, ["behang:strepen", "uitzicht:zee"]);
    let joined = owner.join(room.id).await?;
    assert_eq!(
        (joined.info.wall_pattern, joined.info.view),
        (1, 2),
        "de plek onthoudt het"
    );
    Ok(())
}
