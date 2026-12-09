//! Integratietests voor feature flags: de client hoort wat aan staat, de
//! server weigert wat uit staat, en beheerders zetten flags met `/flag`
//! en via de API van het beheerpaneel.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{
    AuthError, AuthErrorCode, Credentials, LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration,
};
use pixelplein_protocol::flags::{FLAGS_PATH, FLAGS_ZET_PATH, FlagsLijst, FlagsQuery, ZetFlag};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{
    ClientMsg, ErrorCode, Flag, FlagStand, RoomSettings, RoomTab, ServerMsg,
};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);
const PASSWORD: &str = "geheimpje";

async fn server() -> (String, Db) {
    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    (addr.to_string(), db)
}

fn ws(addr: &str) -> String {
    format!("ws://{addr}/ws")
}

fn registration(name: &str) -> Registration {
    Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name.to_lowercase()),
        password: PASSWORD.to_owned(),
        age_confirmed: true,
    }
}

async fn register(addr: &str, name: &str) -> String {
    let (status, body) = post_json(addr, REGISTER_PATH, &registration(name))
        .await
        .expect("request");
    assert_eq!(status, 200, "{body}");
    serde_json::from_str::<LoggedIn>(&body)
        .expect("logged in")
        .token
}

/// Een beheerder: de rol telt vanaf een nieuwe login.
async fn beheerder(addr: &str, db: &Db) -> String {
    register(addr, "Beheer").await;
    db.set_admin("Beheer", true).await.expect("beheerder");
    let creds = Credentials {
        login: "Beheer".to_owned(),
        password: PASSWORD.to_owned(),
    };
    let (_, body) = post_json(addr, LOGIN_PATH, &creds).await.expect("login");
    serde_json::from_str::<LoggedIn>(&body)
        .expect("logged in")
        .token
}

async fn flags(bot: &mut Bot) -> Result<Vec<String>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Flags { aan } => Some(aan.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn een_flag_uit_zetten_weigert_de_functie_en_vertelt_het_iedereen() -> TestResult {
    let (addr, db) = server().await;
    let token = register(&addr, "Mira").await;
    let mut mira = Bot::login_token(&ws(&addr), &token).await?;
    let aan = flags(&mut mira).await?;
    // Alles staat aan, behalve wat standaard alleen voor beheerders is.
    let voor_spelers = Flag::ALLE
        .into_iter()
        .filter(|f| f.standaard() == FlagStand::Aan)
        .count();
    assert_eq!(aan.len(), voor_spelers, "{aan:?}");
    assert!(!aan.contains(&"wat_is_nieuw".to_owned()), "{aan:?}");

    let mut beheer = Bot::login_token(&ws(&addr), &beheerder(&addr, &db).await).await?;
    let aan = flags(&mut beheer).await?;
    assert_eq!(
        aan.len(),
        Flag::ALLE.len(),
        "voor beheerders alles: {aan:?}"
    );

    // Een speler mag geen flags zetten.
    mira.send(&ClientMsg::Flag {
        flag: "gastenboek".into(),
        stand: Some(FlagStand::Uit),
    })
    .await?;
    mira.expect_error(ErrorCode::NoRights).await?;

    // Alleen voor beheerders: Mira ziet hem niet meer, de beheerder wel.
    beheer
        .send(&ClientMsg::Flag {
            flag: "gastenboek".into(),
            stand: Some(FlagStand::Beheerders),
        })
        .await?;
    beheer
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } if text.contains("Alleen beheerders") => Some(()),
            _ => None,
        })
        .await?;
    let aan = flags(&mut mira).await?;
    assert!(!aan.contains(&"gastenboek".to_owned()), "{aan:?}");
    mira.send(&ClientMsg::Gastenboek).await?;
    let melding = mira.expect_error(ErrorCode::FeatureOff).await?;
    assert!(melding.contains("staat even uit"), "{melding}");

    // De beheerder kan het nog: de weigering is niet FeatureOff.
    beheer.send(&ClientMsg::Gastenboek).await?;
    let fout = beheer
        .expect(WAIT, |msg| match msg {
            ServerMsg::Error { code, .. } => Some(*code),
            ServerMsg::Gastenboek { .. } => Some(ErrorCode::Internal),
            _ => None,
        })
        .await?;
    assert_ne!(fout, ErrorCode::FeatureOff);

    // Een lijst opvragen zet niets.
    beheer
        .send(&ClientMsg::Flag {
            flag: String::new(),
            stand: None,
        })
        .await?;
    let lijst = beheer
        .expect(WAIT, |msg| match msg {
            ServerMsg::FlagStanden { flags } => Some(flags.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(lijst.len(), Flag::ALLE.len());
    let gastenboek = lijst.iter().find(|f| f.flag == "gastenboek");
    assert_eq!(gastenboek.map(|f| f.stand), Some(FlagStand::Beheerders));
    assert_eq!(gastenboek.and_then(|f| f.door.as_deref()), Some("Beheer"));

    // Wie nu binnenkomt, hoort meteen dat hij uit staat; en de stand is
    // bewaard.
    let token = register(&addr, "Noor").await;
    let mut noor = Bot::login_token(&ws(&addr), &token).await?;
    let aan = flags(&mut noor).await?;
    assert!(!aan.contains(&"gastenboek".to_owned()));
    let opnieuw = pixelplein_server::flags::Flags::default();
    opnieuw.laad(&db).await.expect("laden");
    assert_eq!(opnieuw.stand(Flag::Gastenboek), FlagStand::Beheerders);
    Ok(())
}

#[tokio::test]
async fn het_beheerpaneel_zet_flags_via_de_api() -> TestResult {
    let (addr, db) = server().await;
    let speler = register(&addr, "Mira").await;
    let (status, _) = post_json(
        &addr,
        FLAGS_PATH,
        &FlagsQuery {
            token: speler.clone(),
        },
    )
    .await?;
    assert_eq!(status, 403, "alleen beheerders");
    let (status, _) = post_json(
        &addr,
        FLAGS_PATH,
        &FlagsQuery {
            token: "onzin".into(),
        },
    )
    .await?;
    assert_eq!(status, 401);

    let token = beheerder(&addr, &db).await;
    let (status, body) = post_json(
        &addr,
        FLAGS_PATH,
        &FlagsQuery {
            token: token.clone(),
        },
    )
    .await?;
    assert_eq!(status, 200, "{body}");
    let lijst: FlagsLijst = serde_json::from_str(&body).expect("lijst");
    assert_eq!(lijst.flags.len(), Flag::ALLE.len());
    assert!(lijst.flags.iter().all(|f| f.stand == f.standaard));

    let mut mira = Bot::login_token(&ws(&addr), &speler).await?;
    flags(&mut mira).await?;

    let (status, body) = post_json(
        &addr,
        FLAGS_ZET_PATH,
        &ZetFlag {
            token: token.clone(),
            flag: "registreren".into(),
            stand: FlagStand::Uit,
        },
    )
    .await?;
    assert_eq!(status, 200, "{body}");
    let lijst: FlagsLijst = serde_json::from_str(&body).expect("lijst");
    let registreren = lijst
        .flags
        .iter()
        .find(|f| f.flag == "registreren")
        .expect("registreren");
    assert_eq!(registreren.stand, FlagStand::Uit);
    assert_eq!(registreren.door.as_deref(), Some("Beheer"));

    // Mira hoort het, en een nieuw account maken lukt niet meer.
    let aan = flags(&mut mira).await?;
    assert!(!aan.contains(&"registreren".to_owned()));
    let (status, body) = post_json(&addr, REGISTER_PATH, &registration("Noor")).await?;
    assert_eq!(status, 403, "{body}");
    let fout: AuthError = serde_json::from_str(&body).expect("fout");
    assert_eq!(fout.code, AuthErrorCode::Closed);

    // Een onbekende flag.
    let (status, _) = post_json(
        &addr,
        FLAGS_ZET_PATH,
        &ZetFlag {
            token,
            flag: "bestaat_niet".into(),
            stand: FlagStand::Uit,
        },
    )
    .await?;
    assert_eq!(status, 404);

    // In het moderatielogboek.
    let log = db.moderation_log(10).await.expect("logboek");
    assert!(
        log.iter()
            .any(|l| l.action == "flag_uit" && l.target_name == "registreren")
    );
    Ok(())
}

#[tokio::test]
async fn een_markt_die_uit_staat_verkoopt_niets() -> TestResult {
    let (addr, db) = server().await;
    let token = register(&addr, "Mira").await;
    let mut mira = Bot::login_token(&ws(&addr), &token).await?;
    let mut beheer = Bot::login_token(&ws(&addr), &beheerder(&addr, &db).await).await?;
    flags(&mut beheer).await?;
    beheer
        .send(&ClientMsg::Flag {
            flag: "markt".into(),
            stand: Some(FlagStand::Uit),
        })
        .await?;
    // Ook de beheerder ziet hem nu niet.
    let aan = flags(&mut beheer).await?;
    assert!(!aan.contains(&"markt".to_owned()), "{aan:?}");
    mira.send(&ClientMsg::Buy {
        def: "stoel".into(),
        key: 1,
    })
    .await?;
    mira.expect_error(ErrorCode::FeatureOff).await?;
    Ok(())
}

/// De plekken onder Mijn plekken, op naam.
async fn mijn_plekken(bot: &mut Bot) -> Result<Vec<String>, BotError> {
    bot.send(&ClientMsg::ListRooms { tab: RoomTab::Mine })
        .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomList { rooms, .. } => Some(rooms.iter().map(|r| r.name.clone()).collect()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn met_de_startplek_uit_begint_een_nieuw_account_zonder_plek() -> TestResult {
    let (addr, db) = server().await;
    let token = register(&addr, "Mira").await;
    let mut mira = Bot::login_token(&ws(&addr), &token).await?;
    assert_eq!(mijn_plekken(&mut mira).await?, ["Plek van Mira"]);

    let beheer = beheerder(&addr, &db).await;
    let (status, body) = post_json(
        &addr,
        FLAGS_ZET_PATH,
        &ZetFlag {
            token: beheer,
            flag: "startplek".into(),
            stand: FlagStand::Uit,
        },
    )
    .await?;
    assert_eq!(status, 200, "{body}");

    let token = register(&addr, "Noor").await;
    let mut noor = Bot::login_token(&ws(&addr), &token).await?;
    assert!(mijn_plekken(&mut noor).await?.is_empty());
    // Wie er al een had, houdt hem.
    assert_eq!(mijn_plekken(&mut mira).await?, ["Plek van Mira"]);
    Ok(())
}

#[tokio::test]
async fn pluimen_die_uit_staan_worden_niet_gegeven() -> TestResult {
    let (addr, db) = server().await;
    let mut mira = Bot::login_token(&ws(&addr), &register(&addr, "Mira").await).await?;
    let mut beheer = Bot::login_token(&ws(&addr), &beheerder(&addr, &db).await).await?;
    let beheer_id = beheer.user().expect("welcome").id;
    let aan = flags(&mut beheer).await?;
    assert!(aan.contains(&"pluimen".to_owned()), "{aan:?}");
    beheer
        .send(&ClientMsg::Flag {
            flag: "pluimen".into(),
            stand: Some(FlagStand::Uit),
        })
        .await?;
    let aan = flags(&mut beheer).await?;
    assert!(!aan.contains(&"pluimen".to_owned()), "{aan:?}");
    mira.send(&ClientMsg::GeefPluim { user: beheer_id }).await?;
    mira.expect_error(ErrorCode::FeatureOff).await?;
    Ok(())
}

#[tokio::test]
async fn met_patronen_uit_koop_en_wissel_je_niets() -> TestResult {
    let (addr, db) = server().await;
    let mut mira = Bot::login_token(&ws(&addr), &register(&addr, "Mira").await).await?;
    let mut beheer = Bot::login_token(&ws(&addr), &beheerder(&addr, &db).await).await?;
    let aan = flags(&mut beheer).await?;
    assert!(aan.contains(&"patronen".to_owned()), "{aan:?}");

    // Mira koopt een uitzicht zolang het nog kan, en maakt een plek.
    mira.send(&ClientMsg::KoopPatroon {
        patroon: "uitzicht:zee".into(),
        key: 1,
    })
    .await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::PatroonGekocht { key: 1, .. }).then_some(())
    })
    .await?;
    mira.send(&ClientMsg::CreateRoom {
        name: "Zeezicht".into(),
        layout: "kamertje".into(),
    })
    .await?;
    let room = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomCreated { room } => Some(room.clone()),
            _ => None,
        })
        .await?;
    mira.join(room.id).await?;

    beheer
        .send(&ClientMsg::Flag {
            flag: "patronen".into(),
            stand: Some(FlagStand::Uit),
        })
        .await?;
    let aan = flags(&mut beheer).await?;
    assert!(!aan.contains(&"patronen".to_owned()), "{aan:?}");

    // Kopen kan niet meer.
    mira.send(&ClientMsg::KoopPatroon {
        patroon: "behang:strepen".into(),
        key: 2,
    })
    .await?;
    mira.expect_error(ErrorCode::FeatureOff).await?;
    // Het gekochte uitzicht kiezen ook niet.
    let settings = |view| RoomSettings {
        name: "Zeezicht".to_owned(),
        max_users: DEFAULT_ROOM_USERS,
        view,
        ..RoomSettings::default()
    };
    mira.send(&ClientMsg::UpdateRoom {
        settings: settings(2),
    })
    .await?;
    mira.expect_error(ErrorCode::FeatureOff).await?;
    // De rest van de instellingen bewaren gaat gewoon.
    mira.send(&ClientMsg::UpdateRoom {
        settings: settings(0),
    })
    .await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::RoomUpdated { .. }).then_some(())
    })
    .await?;
    Ok(())
}
