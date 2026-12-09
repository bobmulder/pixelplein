//! Integratietests voor huisdieren: kopen met Knopen, meenemen naar het
//! plein, het dier loopt mee, anderen aaien het, voeren, een commando in de
//! chat, thuislaten, en na opnieuw inloggen komt het vanzelf weer mee.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, JoinedRoom, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::markt::START_KNOPEN;
use pixelplein_protocol::{
    ChatMode, ClientMsg, DierActie, DierLook, DierState, ErrorCode, Huisdier, PLEIN_ID, ServerMsg,
    Soort, Voer, Voerbak,
};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use pixelplein_tekst::Tekst;
use pixelplein_world::TilePos;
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

/// Een nieuw account, ingelogd, met zijn token om later opnieuw in te loggen.
async fn player(addr: &str, name: &str) -> Result<(Bot, String), BotError> {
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
    Ok((bot, session.token))
}

async fn koop(bot: &mut Bot, soort: Soort, naam: &str, key: u32) -> Result<Huisdier, BotError> {
    bot.send(&ClientMsg::BuyDier {
        look: DierLook {
            soort,
            kleur: 3,
            ras: 0,
        },
        naam: naam.to_owned(),
        key,
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::DierBought { key: k, dier } if *k == key => Some(dier.clone()),
        _ => None,
    })
    .await
}

async fn wallet(bot: &mut Bot) -> Result<u32, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Wallet { knopen, .. } => Some(*knopen),
        _ => None,
    })
    .await
}

async fn komt(bot: &mut Bot) -> Result<DierState, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::DierJoined { dier } => Some(dier.clone()),
        _ => None,
    })
    .await
}

/// Een vrije tegel een paar stappen van `van`, op dezelfde hoogte.
fn verderop(room: &JoinedRoom, van: TilePos) -> Vec<TilePos> {
    let hoogte = room.layout.height(van);
    let mut tegels: Vec<TilePos> = room
        .layout
        .tiles()
        .map(|(pos, _)| pos)
        .filter(|&pos| {
            let afstand = (pos.x - van.x).abs() + (pos.y - van.y).abs();
            (3..=6).contains(&afstand)
                && room.layout.height(pos) == hoogte
                && !room.layout.is_water(pos)
                && !room.items.iter().any(|item| item.pos == pos)
                && !room.avatars.iter().any(|a| a.pos == pos)
        })
        .collect();
    tegels.sort_by_key(|pos| (pos.x - van.x).abs() + (pos.y - van.y).abs());
    tegels
}

#[tokio::test]
async fn een_hond_kopen_meenemen_aaien_en_commandos_geven() -> TestResult {
    let addr = server().await;
    let (mut anna, token) = player(&addr, "Anna").await?;
    let (mut bram, _) = player(&addr, "Bram").await?;

    // Kopen kost Knopen; een rare naam mag niet.
    bram.send(&ClientMsg::BuyDier {
        look: DierLook {
            soort: Soort::Kat,
            kleur: 0,
            ras: 0,
        },
        naam: "   ".to_owned(),
        key: 9,
    })
    .await?;
    bram.expect_error(ErrorCode::BadChat).await?;
    let bello = koop(&mut anna, Soort::Hond, "Bello", 1).await?;
    assert_eq!(bello.naam, "Bello");
    assert_eq!(bello.look.soort, Soort::Hond);
    assert!(!bello.mee);
    let knopen = wallet(&mut anna).await?;
    assert!(knopen < START_KNOPEN, "{knopen}");

    // Dezelfde sleutel nog eens koopt niet nog een hond, en kost niets.
    koop(&mut anna, Soort::Hond, "Bello", 1).await?;
    assert_eq!(wallet(&mut anna).await?, knopen);
    // Een kat erbij kost wel weer.
    koop(&mut anna, Soort::Kat, "Minou", 2).await?;
    assert_eq!(wallet(&mut anna).await?, knopen - Soort::Kat.prijs());
    anna.send(&ClientMsg::ListDieren).await?;
    let dieren = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::Dieren { dieren } => Some(dieren.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(dieren.len(), 2);

    // Mee naar het plein: Bram ziet de hond komen.
    let plein = anna.join(PLEIN_ID).await?;
    bram.join(PLEIN_ID).await?;
    anna.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    let dier = komt(&mut bram).await?;
    assert_eq!(dier.id, bello.id);
    assert_eq!(dier.naam, "Bello");
    assert_eq!(dier.baas_naam, "Anna");

    // Bram mag de hond niet meenemen of commando's geven.
    bram.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    bram.expect_error(ErrorCode::CannotUse).await?;

    // Anna loopt weg; de hond loopt mee.
    let me = anna.avatar().expect("in het plein");
    let start = plein
        .avatars
        .iter()
        .find(|a| a.id == me)
        .map(|a| a.pos)
        .expect("Anna staat er");
    let doel = *verderop(&plein, start).first().expect("een vrije tegel");
    anna.send(&ClientMsg::WalkTo { pos: doel }).await?;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierMoves { stappen } => stappen.iter().any(|s| s.id == bello.id).then_some(()),
        _ => None,
    })
    .await?;

    // Aaien mag iedereen; de hond wordt blij.
    bram.send(&ClientMsg::StrokeDier { id: bello.id }).await?;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierDoes {
            id,
            actie: Some(DierActie::Blij),
        } if *id == bello.id => Some(()),
        _ => None,
    })
    .await?;

    // Een nieuwe hond heeft nog geen honger.
    anna.send(&ClientMsg::FeedDier {
        id: bello.id,
        voer: Voer::Brokjes,
    })
    .await?;
    let text = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert!(text.contains("Bello"), "{text}");

    // "Bello zit" in de chat: hij zit, of hij snapt het nog niet.
    anna.send(&ClientMsg::Chat {
        text: "Bello zit".to_owned(),
        mode: ChatMode::Say,
    })
    .await?;
    let actie = bram
        .expect(WAIT, |msg| match msg {
            ServerMsg::DierDoes { id, actie }
                if *id == bello.id && *actie != Some(DierActie::Blij) =>
            {
                Some(*actie)
            }
            _ => None,
        })
        .await?;
    assert!(
        matches!(actie, Some(DierActie::Zit | DierActie::Nee)),
        "{actie:?}"
    );

    // Na opnieuw inloggen komt Bello vanzelf weer mee.
    anna.close().await;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierLeft { id } if *id == bello.id => Some(()),
        _ => None,
    })
    .await?;
    let mut anna = Bot::login_token(&format!("ws://{addr}/ws"), &token).await?;
    anna.join(PLEIN_ID).await?;
    assert_eq!(komt(&mut bram).await?.id, bello.id);

    // Thuislaten: de hond gaat weg.
    anna.send(&ClientMsg::TakeDier { id: None }).await?;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierLeft { id } if *id == bello.id => Some(()),
        _ => None,
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_komen_er_geen_dieren() -> TestResult {
    use pixelplein_protocol::{Flag, FlagStand};

    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db.clone());
    let flags = state.flags.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr").to_string();
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());

    let (mut anna, _) = player(&addr, "Anna").await?;
    let (mut bram, _) = player(&addr, "Bram").await?;
    let bello = koop(&mut anna, Soort::Hond, "Bello", 1).await?;
    bram.join(PLEIN_ID).await?;
    anna.join(PLEIN_ID).await?;
    anna.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    assert_eq!(komt(&mut bram).await?.id, bello.id);

    flags
        .zet(&db, Flag::Huisdieren, FlagStand::Uit, None)
        .await
        .expect("flag uit");

    // Kopen, aaien en meenemen staan uit; thuislaten kan wel.
    bram.send(&ClientMsg::BuyDier {
        look: DierLook {
            soort: Soort::Kat,
            kleur: 0,
            ras: 0,
        },
        naam: "Minou".to_owned(),
        key: 2,
    })
    .await?;
    bram.expect_error(ErrorCode::FeatureOff).await?;
    bram.send(&ClientMsg::StrokeDier { id: bello.id }).await?;
    bram.expect_error(ErrorCode::FeatureOff).await?;

    // In een andere plek komt Bello niet meer mee.
    anna.join(pixelplein_protocol::PROEFPLEK_ID).await?;
    bram.join(pixelplein_protocol::PROEFPLEK_ID).await?;
    let gezien = bram
        .expect(Duration::from_secs(1), |msg| match msg {
            ServerMsg::DierJoined { dier } => Some(dier.id),
            _ => None,
        })
        .await;
    assert!(matches!(gezien, Err(BotError::Timeout)), "{gezien:?}");

    anna.send(&ClientMsg::TakeDier { id: None }).await?;
    let dieren = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::Dieren { dieren } => Some(dieren.clone()),
            _ => None,
        })
        .await?;
    assert!(dieren.iter().all(|d| !d.mee));
    Ok(())
}

#[tokio::test]
async fn een_dier_woont_in_je_eigen_plek() -> TestResult {
    let addr = server().await;
    let (mut anna, _) = player(&addr, "Anna").await?;
    let (mut bram, _) = player(&addr, "Bram").await?;
    let bello = koop(&mut anna, Soort::Hond, "Bello", 1).await?;

    // Alleen in een eigen plek.
    anna.join(PLEIN_ID).await?;
    anna.send(&ClientMsg::ZetDier { id: bello.id }).await?;
    anna.expect_error(ErrorCode::NoRights).await?;

    anna.send(&ClientMsg::CreateRoom {
        name: "Hondenhok".to_owned(),
        layout: "tekenvel".to_owned(),
    })
    .await?;
    let hok = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomCreated { room } => Some(room.id),
            _ => None,
        })
        .await?;
    anna.join(hok).await?;
    anna.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    komt(&mut anna).await?;
    anna.send(&ClientMsg::ZetDier { id: bello.id }).await?;
    let dieren = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::Dieren { dieren } => Some(dieren.clone()),
            _ => None,
        })
        .await?;
    let woont = dieren.iter().find(|d| d.id == bello.id).expect("Bello");
    assert_eq!(woont.plek, Some(hok));
    assert_eq!(woont.plek_naam.as_deref(), Some("Hondenhok"));
    assert!(!woont.mee);

    // Anna gaat weg; Bello blijft, en Bram ziet hem als hij langskomt.
    anna.join(PLEIN_ID).await?;
    let mee = anna
        .expect(Duration::from_secs(1), |msg| match msg {
            ServerMsg::DierJoined { dier } => Some(dier.id),
            _ => None,
        })
        .await;
    assert!(matches!(mee, Err(BotError::Timeout)), "{mee:?}");
    bram.join(hok).await?;
    let dier = komt(&mut bram).await?;
    assert_eq!(dier.id, bello.id);
    assert_eq!(dier.baas_naam, "Anna");
    bram.send(&ClientMsg::StrokeDier { id: bello.id }).await?;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierDoes {
            id,
            actie: Some(DierActie::Blij),
        } if *id == bello.id => Some(()),
        _ => None,
    })
    .await?;
    // Commando's geeft alleen de baas.
    bram.send(&ClientMsg::CommandDier {
        id: bello.id,
        commando: pixelplein_protocol::Commando::Zit,
    })
    .await?;
    bram.expect_error(ErrorCode::CannotUse).await?;

    // Anna haalt hem op vanaf het plein: weg uit het hok, mee met Anna.
    anna.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierLeft { id } if *id == bello.id => Some(()),
        _ => None,
    })
    .await?;
    assert_eq!(komt(&mut anna).await?.id, bello.id);
    Ok(())
}

#[tokio::test]
async fn een_konijn_en_een_ras_kopen() -> TestResult {
    let addr = server().await;
    let (mut anna, token) = player(&addr, "Anna").await?;
    let start = wallet(&mut anna).await?;

    // Een ras dat de soort niet heeft, is niet te koop.
    anna.send(&ClientMsg::BuyDier {
        look: DierLook {
            soort: Soort::Konijn,
            kleur: 1,
            ras: Soort::Konijn.rassen(),
        },
        naam: "Flap".to_owned(),
        key: 1,
    })
    .await?;
    anna.expect_error(ErrorCode::NotForSale).await?;

    let hangoor = DierLook {
        soort: Soort::Konijn,
        kleur: 1,
        ras: 1,
    };
    anna.send(&ClientMsg::BuyDier {
        look: hangoor,
        naam: "Flap".to_owned(),
        key: 2,
    })
    .await?;
    let flap = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::DierBought { key: 2, dier } => Some(dier.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(flap.look, hangoor);
    assert_eq!(wallet(&mut anna).await?, start - Soort::Konijn.prijs());

    // Een poedel: het ras blijft bewaard, ook na opnieuw inloggen.
    let poedel = DierLook {
        soort: Soort::Hond,
        kleur: 4,
        ras: 3,
    };
    anna.send(&ClientMsg::BuyDier {
        look: poedel,
        naam: "Krul".to_owned(),
        key: 3,
    })
    .await?;
    anna.expect(WAIT, |msg| match msg {
        ServerMsg::DierBought { key: 3, .. } => Some(()),
        _ => None,
    })
    .await?;
    drop(anna);
    let mut anna = Bot::login_token(&format!("ws://{addr}/ws"), &token).await?;
    anna.send(&ClientMsg::ListDieren).await?;
    let dieren = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::Dieren { dieren } => Some(dieren.clone()),
            _ => None,
        })
        .await?;
    let looks: Vec<DierLook> = dieren.iter().map(|d| d.look).collect();
    assert_eq!(looks, vec![hangoor, poedel]);
    Ok(())
}

async fn voerbak(bot: &mut Bot) -> Result<Voerbak, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Voerbak { voerbak } => Some(*voerbak),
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

#[tokio::test]
async fn voer_kopen_en_voeren_uit_de_voerbak() -> TestResult {
    use pixelplein_protocol::dier::{START_VOER, VOER_PER_KEER};
    use pixelplein_protocol::{Flag, FlagStand};
    use pixelplein_server::dier::{HONGER_PER, Toestand};

    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db.clone());
    let flags = state.flags.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr").to_string();
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());

    let (mut anna, _) = player(&addr, "Anna").await?;
    let bello = koop(&mut anna, Soort::Hond, "Bello", 1).await?;
    // Bij een nieuw dier zitten er al brokjes in de voerbak.
    anna.send(&ClientMsg::ListDieren).await?;
    let bak = voerbak(&mut anna).await?;
    assert_eq!(
        bak,
        Voerbak {
            brokjes: START_VOER,
            lekkernij: 0
        }
    );

    // Bello heeft half honger (voor hij de plek in komt).
    let nu = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("tijd")
        .as_secs();
    let nu = i64::try_from(nu).expect("tijd");
    let honger = Toestand {
        ervaring: 0,
        gevoerd: nu - HONGER_PER * 50,
        energie: 100,
        energie_at: nu,
    };
    db.bewaar_dier(bello.id, &honger).await.expect("honger");
    anna.join(PLEIN_ID).await?;
    anna.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    komt(&mut anna).await?;

    // Zonder lekkernijen gaat het niet.
    anna.send(&ClientMsg::FeedDier {
        id: bello.id,
        voer: Voer::Lekkernij,
    })
    .await?;
    assert_eq!(notice(&mut anna).await?, Tekst::GeenLekkernij.tekst());

    anna.send(&ClientMsg::BuyVoer {
        voer: Voer::Lekkernij,
        key: 10,
    })
    .await?;
    assert_eq!(voerbak(&mut anna).await?.lekkernij, VOER_PER_KEER);
    // Het saldo komt mee (de dagopdracht Markt kan er net iets bij doen).
    assert!(wallet(&mut anna).await? < START_KNOPEN);

    // Een lekkernij vult een beetje, brokjes maken hem vol.
    anna.send(&ClientMsg::FeedDier {
        id: bello.id,
        voer: Voer::Lekkernij,
    })
    .await?;
    assert_eq!(voerbak(&mut anna).await?.lekkernij, VOER_PER_KEER - 1);
    let dier = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::DierUpdated { dier } => Some(dier.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(dier.vol, 75);
    assert_eq!(dier.ervaring, Voer::Lekkernij.ervaring());
    anna.send(&ClientMsg::FeedDier {
        id: bello.id,
        voer: Voer::Brokjes,
    })
    .await?;
    assert_eq!(voerbak(&mut anna).await?.brokjes, START_VOER - 1);
    let dier = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::DierUpdated { dier } => Some(dier.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(dier.vol, 100);

    // Met de flag uit is voer niet te koop.
    flags
        .zet(&db, Flag::Dierenvoer, FlagStand::Uit, None)
        .await
        .expect("flag uit");
    anna.send(&ClientMsg::BuyVoer {
        voer: Voer::Brokjes,
        key: 11,
    })
    .await?;
    anna.expect_error(ErrorCode::FeatureOff).await?;
    Ok(())
}

#[tokio::test]
async fn op_een_paard_rijden() -> TestResult {
    use pixelplein_protocol::{Flag, FlagStand};

    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db.clone());
    let flags = state.flags.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr").to_string();
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());

    let (mut anna, _) = player(&addr, "Anna").await?;
    let (mut bram, _) = player(&addr, "Bram").await?;
    db.grant_knopen("Anna", 500).await.expect("knopen");
    let paard = DierLook {
        soort: Soort::Paard,
        kleur: 2,
        ras: 1,
    };
    let koop_paard = |key| ClientMsg::BuyDier {
        look: paard,
        naam: "Storm".to_owned(),
        key,
    };

    // Paarden staan eerst alleen aan voor beheerders.
    anna.send(&koop_paard(1)).await?;
    anna.expect_error(ErrorCode::FeatureOff).await?;
    flags
        .zet(&db, Flag::Paarden, FlagStand::Aan, None)
        .await
        .expect("flag aan");
    anna.send(&koop_paard(2)).await?;
    let storm = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::DierBought { key: 2, dier } => Some(dier.clone()),
            _ => None,
        })
        .await?;
    let bello = koop(&mut anna, Soort::Hond, "Bello", 3).await?;

    bram.join(PLEIN_ID).await?;
    anna.join(PLEIN_ID).await?;
    let me = anna.avatar().expect("avatar");
    anna.send(&ClientMsg::TakeDier { id: Some(bello.id) })
        .await?;
    komt(&mut anna).await?;
    // Op een hond rijd je niet.
    anna.send(&ClientMsg::RijDier { id: Some(bello.id) })
        .await?;
    anna.expect_error(ErrorCode::CannotUse).await?;

    anna.send(&ClientMsg::TakeDier { id: Some(storm.id) })
        .await?;
    bram.expect(WAIT, |msg| match msg {
        ServerMsg::DierJoined { dier } if dier.id == storm.id => Some(()),
        _ => None,
    })
    .await?;
    anna.send(&ClientMsg::RijDier { id: Some(storm.id) })
        .await?;
    let rijder = |id: u64| {
        move |msg: &ServerMsg| match msg {
            ServerMsg::DierRijder { id: d, rijder } if *d == id => Some(*rijder),
            _ => None,
        }
    };
    assert_eq!(bram.expect(WAIT, rijder(storm.id)).await?, Some(me));

    // Wie later binnenkomt, ziet meteen wie erop zit.
    let (mut cas, _) = player(&addr, "Cas").await?;
    cas.join(PLEIN_ID).await?;
    let gezien = cas
        .expect(WAIT, |msg| match msg {
            ServerMsg::DierJoined { dier } if dier.id == storm.id => Some(dier.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(gezien.rijder, Some(me));

    // Afstappen.
    anna.send(&ClientMsg::RijDier { id: None }).await?;
    assert_eq!(bram.expect(WAIT, rijder(storm.id)).await?, None);

    // Met de flag uit stap je niet meer op.
    flags
        .zet(&db, Flag::Paarden, FlagStand::Uit, None)
        .await
        .expect("flag uit");
    anna.send(&ClientMsg::RijDier { id: Some(storm.id) })
        .await?;
    anna.expect_error(ErrorCode::FeatureOff).await?;
    Ok(())
}
