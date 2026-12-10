//! Integratietests voor bots: een laadpaal brengt een bot mee, die groet
//! wie binnenkomt en antwoordt op zijn naam; wie mag bouwen geeft hem een
//! naam en zinnen; met de flag uit is er geen bot en kun je niets
//! bewaren.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    AvatarId, BotAls, BotAntwoord, BotDoe, BotInstellingen, BotRegel, BotVraag, ChatMode,
    ClientMsg, ErrorCode, Flag, FlagStand, GestureKind, ItemId, ItemState, RoomSummary, ServerMsg,
    TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    server_met_state().await.0
}

async fn server_met_state() -> (String, AppState) {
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
    tokio::spawn(axum::serve(listener, app_with_state(state.clone())).into_future());
    (addr.to_string(), state)
}

async fn player(addr: &str, name: &str, path: &str) -> Result<Bot, BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, path, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("ingelogd");
    Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await
}

async fn create(bot: &mut Bot, name: &str) -> Result<RoomSummary, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: "kamertje".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

/// Koopt `def` op de Markt en zet het neer, gedraaid `rot`.
async fn place(bot: &mut Bot, def: &str, pos: TilePos, rot: u8) -> Result<ItemState, BotError> {
    static KEYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let key = KEYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    bot.send(&ClientMsg::Buy {
        def: def.to_owned(),
        key,
    })
    .await?;
    let id = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Bought { key: k, item } if *k == key => Some(item.id),
            _ => None,
        })
        .await?;
    bot.send(&ClientMsg::PlaceOwned { id, pos, rot }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.id == id => Some(item.clone()),
        _ => None,
    })
    .await
}

/// Wacht tot de bot bij laadpaal `item` binnenkomt; zijn avatar en naam.
async fn bot_komt(bot: &mut Bot, item: ItemId) -> Result<(AvatarId, String), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarJoined { avatar } if avatar.bot == Some(item.0) => {
            Some((avatar.id, avatar.name.clone()))
        }
        _ => None,
    })
    .await
}

/// Wacht tot `van` iets zegt.
async fn zegt(bot: &mut Bot, van: AvatarId) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ChatMessage { from, text, .. } if *from == van => Some(text.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn een_bot_groet_antwoordt_en_krijgt_een_eigen_naam() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Botbaas", REGISTER_PATH).await?;
    let room = create(&mut owner, "Botkamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "pleinbot#2", TilePos::new(3, 3), 0).await?;
    let (bot, naam) = bot_komt(&mut owner, paal.id).await?;
    assert_eq!(naam, "Pleinbot (bot)", "een bot heet altijd (bot)");

    // Dubbelklik op de laadpaal: de instellingen.
    owner.send(&ClientMsg::UseItem { id: paal.id }).await?;
    let nu = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::BotInstellingen { item, instellingen } if *item == paal.id.0 => {
                Some(instellingen.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(nu.naam, "Pleinbot");
    assert!(!nu.zinnen.is_empty());

    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "  Bram ".into(),
                zinnen: vec!["Hallo daar".into(), "   ".into()],
                rondlopen: false,
                groeten: true,
                antwoorden: Vec::new(),
                ober: false,
                vragen: Vec::new(),
                regels: Vec::new(),
            },
        })
        .await?;
    let (_, naam) = bot_komt(&mut owner, paal.id).await?;
    assert_eq!(naam, "Bram (bot)", "de nieuwe naam ziet iedereen meteen");

    // Wie binnenkomt, wordt gegroet en ziet de bot.
    let mut gast = player(&addr, "Gastje", REGISTER_PATH).await?;
    let binnen = gast.join(room.id).await?;
    assert!(
        binnen
            .avatars
            .iter()
            .any(|a| a.id == bot && a.bot == Some(paal.id.0)),
        "de bot staat in de plek"
    );
    assert_eq!(zegt(&mut gast, bot).await?, "Hoi Gastje, welkom!");

    // Zijn naam noemen: hij antwoordt met een van zijn zinnen.
    gast.send(&ClientMsg::Chat {
        text: "hoi bram, hoe gaat het?".into(),
        mode: ChatMode::Say,
    })
    .await?;
    assert_eq!(zegt(&mut gast, bot).await?, "Hallo daar");

    // Een gast mag de bot niet instellen.
    gast.send(&ClientMsg::UseItem { id: paal.id }).await?;
    let nee = gast
        .expect(WAIT, |msg| match msg {
            ServerMsg::BotInstellingen { .. } => Some(()),
            _ => None,
        })
        .await;
    assert!(
        matches!(
            nee,
            Err(BotError::Server {
                code: ErrorCode::NoRights,
                ..
            })
        ),
        "{nee:?}"
    );

    // Oppakken: de bot gaat mee.
    owner.send(&ClientMsg::PickupItem { id: paal.id }).await?;
    gast.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarLeft { id } if *id == bot => Some(()),
        _ => None,
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_geen_bot() -> TestResult {
    let (addr, state) = server_met_state().await;
    let mut owner = player(&addr, "Botloos", REGISTER_PATH).await?;
    let room = create(&mut owner, "Lege hal").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(3, 3), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;

    state
        .flags
        .zet(&state.db, Flag::Bots, FlagStand::Uit, None)
        .await
        .expect("flag");
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarLeft { id } if *id == bot => Some(()),
            _ => None,
        })
        .await?;
    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "Jeeves".into(),
                ..BotInstellingen::default()
            },
        })
        .await?;
    let code = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Error { code, .. } => Some(*code),
            _ => None,
        })
        .await?;
    assert_eq!(code, ErrorCode::FeatureOff);
    Ok(())
}

/// Wie gedempt is, laat ook zijn bot niets nieuws zeggen: anders praat je
/// via de bot gewoon door.
#[tokio::test]
async fn gedempt_geen_nieuwe_zinnen_voor_je_bot() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Botdemper", REGISTER_PATH).await?;
    let room = create(&mut owner, "Stille kamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "pleinbot#2", TilePos::new(3, 3), 0).await?;
    bot_komt(&mut owner, paal.id).await?;
    // Drie keer schelden: automatisch gedempt.
    for line in ["kut", "echt kut", "zo kut dit"] {
        owner
            .send(&ClientMsg::Chat {
                text: line.into(),
                mode: ChatMode::Say,
            })
            .await?;
    }
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } if text.contains("automatisch gedempt") => Some(()),
            _ => None,
        })
        .await?;
    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "Prater".into(),
                zinnen: vec!["Ik zeg het wel voor hem".into()],
                rondlopen: false,
                groeten: true,
                antwoorden: Vec::new(),
                ober: false,
                vragen: Vec::new(),
                regels: Vec::new(),
            },
        })
        .await?;
    let antwoord = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::BotInstellingen { item, .. } if *item == paal.id.0 => Some(()),
            _ => None,
        })
        .await;
    assert!(
        matches!(
            antwoord,
            Err(BotError::Server {
                code: ErrorCode::Muted,
                ..
            })
        ),
        "{antwoord:?}"
    );
    Ok(())
}

/// Een bot melden: de melding gaat over wie zijn zinnen gaf, met de zinnen
/// erbij, en drie meldingen dempen die speler, zoals bij een gewone speler.
#[tokio::test]
async fn een_bot_melden_komt_bij_wie_de_zinnen_gaf() -> TestResult {
    let (addr, state) = server_met_state().await;
    let mut owner = player(&addr, "Botgever", REGISTER_PATH).await?;
    let room = create(&mut owner, "Meldkamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "pleinbot#2", TilePos::new(3, 3), 0).await?;
    bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "Brutaal".into(),
                zinnen: vec!["Iets lelijks".into()],
                rondlopen: false,
                groeten: false,
                antwoorden: Vec::new(),
                ober: false,
                vragen: Vec::new(),
                regels: Vec::new(),
            },
        })
        .await?;
    let (eigen, _) = bot_komt(&mut owner, paal.id).await?;

    for (n, naam) in ["Melder", "Melder_2", "Melder_3"].iter().enumerate() {
        let mut melder = player(&addr, naam, REGISTER_PATH).await?;
        let binnen = melder.join(room.id).await?;
        let bot = binnen
            .avatars
            .iter()
            .find(|a| a.bot == Some(paal.id.0))
            .expect("de bot staat in de plek")
            .id;
        melder
            .send(&ClientMsg::Report {
                avatar: bot,
                reason: pixelplein_protocol::ReportReason::Language,
            })
            .await?;
        let bedankt = melder
            .expect(WAIT, |msg| match msg {
                ServerMsg::Notice { text } if text.contains("Bedankt") => Some(text.clone()),
                _ => None,
            })
            .await?;
        assert!(bedankt.contains("Botgever"), "{bedankt}");
        if n == 0 {
            let meldingen = state.db.open_reports().await.expect("meldingen");
            assert_eq!(meldingen.len(), 1, "{meldingen:?}");
            assert_eq!(meldingen[0].target, "Botgever");
            assert!(
                meldingen[0]
                    .chat
                    .iter()
                    .any(|r| r.contains("Brutaal") && r.contains("Iets lelijks")),
                "de zinnen van de bot staan erbij: {:?}",
                meldingen[0].chat
            );
        }
    }
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } if text.contains("Meerdere spelers hebben je gemeld") => {
                Some(())
            }
            _ => None,
        })
        .await?;

    // De eigenaar kan zijn eigen bot niet melden.
    owner
        .send(&ClientMsg::Report {
            avatar: eigen,
            reason: pixelplein_protocol::ReportReason::Spam,
        })
        .await?;
    let fout = owner.expect(WAIT, |_: &ServerMsg| None::<()>).await;
    assert!(
        matches!(
            fout,
            Err(BotError::Server {
                code: ErrorCode::BadTarget,
                ..
            })
        ),
        "{fout:?}"
    );
    Ok(())
}

/// Zet de flag `bot_trefwoorden` op `stand`.
async fn trefwoorden(state: &AppState, stand: FlagStand) {
    state
        .flags
        .zet(&state.db, Flag::BotTrefwoorden, stand, None)
        .await
        .expect("flag");
}

/// Een bot met trefwoorden antwoordt op het woord, met de naam van wie het
/// vroeg erin; een trefwoord dat het filter tegenhoudt, bewaart hij niet.
#[tokio::test]
async fn een_bot_antwoordt_op_een_trefwoord() -> TestResult {
    let (addr, state) = server_met_state().await;
    trefwoorden(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Woordbaas", REGISTER_PATH).await?;
    let room = create(&mut owner, "Woordkamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(3, 3), 0).await?;
    bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "Jeeves".into(),
                zinnen: vec!["Tot uw dienst.".into()],
                rondlopen: false,
                groeten: false,
                antwoorden: vec![
                    BotAntwoord {
                        woord: "wc".into(),
                        antwoord: "Achter het podium, {naam}. Welkom in {plek}!".into(),
                    },
                    BotAntwoord {
                        woord: "kut".into(),
                        antwoord: "Dit mag niet blijven".into(),
                    },
                ],
                ober: false,
                vragen: Vec::new(),
                regels: Vec::new(),
            },
        })
        .await?;
    let bewaard = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::BotInstellingen { item, instellingen } if *item == paal.id.0 => {
                Some(instellingen.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(
        bewaard.antwoorden.len(),
        1,
        "het scheldwoord valt weg: {:?}",
        bewaard.antwoorden
    );

    let mut gast = player(&addr, "Vrager", REGISTER_PATH).await?;
    let binnen = gast.join(room.id).await?;
    let bot = binnen
        .avatars
        .iter()
        .find(|a| a.bot == Some(paal.id.0))
        .expect("de bot staat er")
        .id;
    // Roepen hoort hij overal in de plek.
    gast.send(&ClientMsg::Chat {
        text: "Waar is de WC?".into(),
        mode: ChatMode::Shout,
    })
    .await?;
    assert_eq!(
        zegt(&mut gast, bot).await?,
        "Achter het podium, Vrager. Welkom in Woordkamer!"
    );
    Ok(())
}

/// Met de flag uit antwoordt een bot niet op trefwoorden, alleen op zijn
/// naam, en bewaar je geen nieuwe trefwoorden.
#[tokio::test]
async fn met_de_flag_uit_geen_trefwoorden() -> TestResult {
    let (addr, state) = server_met_state().await;
    trefwoorden(&state, FlagStand::Uit).await;
    let mut owner = player(&addr, "Woordloos", REGISTER_PATH).await?;
    let room = create(&mut owner, "Stille woorden").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(3, 3), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "Jeeves".into(),
                zinnen: vec!["Tot uw dienst.".into()],
                rondlopen: false,
                groeten: false,
                antwoorden: vec![BotAntwoord {
                    woord: "wc".into(),
                    antwoord: "Achter het podium.".into(),
                }],
                ober: false,
                vragen: Vec::new(),
                regels: Vec::new(),
            },
        })
        .await?;
    let bewaard = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::BotInstellingen { item, instellingen } if *item == paal.id.0 => {
                Some(instellingen.clone())
            }
            _ => None,
        })
        .await?;
    assert!(bewaard.antwoorden.is_empty(), "{:?}", bewaard.antwoorden);

    // Ook met zijn naam erbij: een gewone zin, geen antwoord op "wc".
    owner
        .send(&ClientMsg::Chat {
            text: "Jeeves, waar is de wc?".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    assert_eq!(zegt(&mut owner, bot).await?, "Tot uw dienst.");
    Ok(())
}

/// Wacht op het eerste wat bot `id` doet: een gebaar (`Ok(Some(..))`) of
/// iets zeggen (`Ok(None)`).
async fn gebaar_of_zin(
    bot: &mut Bot,
    id: AvatarId,
) -> Result<Option<Option<GestureKind>>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarGesture { id: wie, kind } if *wie == id => Some(Some(*kind)),
        ServerMsg::ChatMessage { from, .. } if *from == id => Some(None),
        _ => None,
    })
    .await
}

/// Een levendige bot zwaait terug en danst zolang de jukebox speelt.
#[tokio::test]
async fn een_levendige_bot_zwaait_terug_en_danst() -> TestResult {
    let (addr, state) = server_met_state().await;
    state
        .flags
        .zet(&state.db, Flag::BotGedrag, FlagStand::Aan, None)
        .await
        .expect("flag");
    let mut owner = player(&addr, "Zwaaier", REGISTER_PATH).await?;
    let room = create(&mut owner, "Danszaal").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(2, 2), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;

    owner
        .send(&ClientMsg::Gesture {
            kind: GestureKind::Wave,
        })
        .await?;
    assert_eq!(
        gebaar_of_zin(&mut owner, bot).await?,
        Some(Some(GestureKind::Wave)),
        "hij zwaait terug"
    );

    let jukebox = place(&mut owner, "jukebox", TilePos::new(4, 4), 0).await?;
    owner.send(&ClientMsg::UseItem { id: jukebox.id }).await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemChanged { id, state } if *id == jukebox.id && *state > 0 => Some(()),
            _ => None,
        })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarGesture {
                id,
                kind: Some(GestureKind::Dance),
            } if *id == bot => Some(()),
            _ => None,
        })
        .await?;
    Ok(())
}

/// Met de flag uit zwaait een bot niet terug.
#[tokio::test]
async fn met_de_flag_uit_zwaait_een_bot_niet() -> TestResult {
    let (addr, state) = server_met_state().await;
    state
        .flags
        .zet(&state.db, Flag::BotGedrag, FlagStand::Uit, None)
        .await
        .expect("flag");
    let mut owner = player(&addr, "Stijfje", REGISTER_PATH).await?;
    let room = create(&mut owner, "Stijve zaal").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(2, 2), 0).await?;
    let (bot, naam) = bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::Gesture {
            kind: GestureKind::Wave,
        })
        .await?;
    // Daarna zijn naam noemen: het eerste wat hij doet, is praten.
    let naam = naam.trim_end_matches(" (bot)").to_owned();
    owner
        .send(&ClientMsg::Chat {
            text: format!("hoi {naam}"),
            mode: ChatMode::Shout,
        })
        .await?;
    assert_eq!(gebaar_of_zin(&mut owner, bot).await?, None);
    Ok(())
}

/// Zet de flag `bot_ober` op `stand`.
async fn ober(state: &AppState, stand: FlagStand) {
    state
        .flags
        .zet(&state.db, Flag::BotOber, stand, None)
        .await
        .expect("flag");
}

/// Een butler brengt je een cola als er een koelkast staat, en zegt sorry
/// als er niets is om het uit te pakken.
#[tokio::test]
async fn een_ober_bot_brengt_een_cola() -> TestResult {
    let (addr, state) = server_met_state().await;
    ober(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Dorstig", REGISTER_PATH).await?;
    let room = create(&mut owner, "Barretje").await?;
    owner.join(room.id).await?;
    let ik = owner.avatar().expect("binnen");
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;

    // Nog geen koelkast: sorry.
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, een cola graag".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    let sorry = zegt(&mut owner, bot).await?;
    assert!(sorry.starts_with("Sorry Dorstig"), "{sorry}");

    place(&mut owner, "koelkast", TilePos::new(5, 1), 0).await?;
    tokio::time::sleep(Duration::from_millis(600)).await;
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, een cola graag".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    assert_eq!(zegt(&mut owner, bot).await?, "Komt eraan, Dorstig!");
    let snack = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarHolds { id, snack } if *id == ik => Some(*snack),
            _ => None,
        })
        .await?;
    assert_eq!(snack, Some(pixelplein_protocol::Snack::Cola));
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "Alsjeblieft, een cola. Smakelijk!"
    );
    Ok(())
}

/// Met de flag uit brengt een bot niets: hij antwoordt op zijn naam.
#[tokio::test]
async fn met_de_flag_uit_brengt_een_bot_niets() -> TestResult {
    let (addr, state) = server_met_state().await;
    ober(&state, FlagStand::Uit).await;
    let mut owner = player(&addr, "Dorstig2", REGISTER_PATH).await?;
    let room = create(&mut owner, "Dichte bar").await?;
    owner.join(room.id).await?;
    place(&mut owner, "koelkast", TilePos::new(5, 1), 0).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, een cola graag".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    let zin = zegt(&mut owner, bot).await?;
    assert!(!zin.starts_with("Komt eraan"), "{zin}");
    Ok(())
}

/// Zet de flag `bot_portier` op `stand`.
async fn portier(state: &AppState, stand: FlagStand) {
    state
        .flags
        .zet(&state.db, Flag::BotPortier, stand, None)
        .await
        .expect("flag");
}

fn sinds_1970() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("tijd")
        .as_secs() as i64
}

/// Een portier herkent een vaste gast, begroet een nieuwe anders en
/// fluistert wie mag bouwen wie er langskwam.
#[tokio::test]
async fn een_portier_kent_vaste_gasten() -> TestResult {
    let (addr, state) = server_met_state().await;
    portier(&state, FlagStand::Aan).await;
    let mut gast = player(&addr, "Vaste", REGISTER_PATH).await?;
    let gast_id = gast.user().expect("ingelogd").id;
    let mut owner = player(&addr, "Portiersbaas", REGISTER_PATH).await?;
    let room = create(&mut owner, "Clubhuis").await?;
    // Vaste was hier twee uur geleden ook.
    state
        .db
        .bewaar_bot_bezoek(room.id, gast_id, sinds_1970() - 7200)
        .await
        .expect("bezoek");
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;

    let binnen = gast.join(room.id).await?;
    assert!(binnen.avatars.iter().any(|a| a.id == bot));
    // (De groet voor de eigenaar kan hier nog net binnenkomen.)
    let groet = gast
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { from, text, .. } if *from == bot && text.contains("Vaste") => {
                Some(text.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(groet, "Welkom terug, Vaste!");

    let mut nieuw = player(&addr, "Nieuwkomer", REGISTER_PATH).await?;
    nieuw.join(room.id).await?;
    assert_eq!(
        zegt(&mut nieuw, bot).await?,
        "Hoi Nieuwkomer, voor het eerst hier? Welkom!"
    );

    // Wie mag bouwen, hoort fluisterend wie er was.
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, wie was er?".into(),
            mode: ChatMode::Say,
        })
        .await?;
    let (tekst, mode) = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { from, text, mode }
                if *from == bot && text.starts_with("Sinds gisteren") =>
            {
                Some((text.clone(), *mode))
            }
            _ => None,
        })
        .await?;
    // Allebei in dezelfde seconde: de volgorde ligt niet vast.
    assert!(
        tekst == "Sinds gisteren: Nieuwkomer, Vaste."
            || tekst == "Sinds gisteren: Vaste, Nieuwkomer.",
        "{tekst}"
    );
    assert!(matches!(mode, ChatMode::Whisper { .. }), "{mode:?}");
    Ok(())
}

/// Met de flag uit groet een bot een vaste gast zoals ieder ander.
#[tokio::test]
async fn met_de_flag_uit_geen_portier() -> TestResult {
    let (addr, state) = server_met_state().await;
    portier(&state, FlagStand::Uit).await;
    let mut gast = player(&addr, "Vaste2", REGISTER_PATH).await?;
    let gast_id = gast.user().expect("ingelogd").id;
    let mut owner = player(&addr, "Portierloos", REGISTER_PATH).await?;
    let room = create(&mut owner, "Open huis").await?;
    state
        .db
        .bewaar_bot_bezoek(room.id, gast_id, sinds_1970() - 7200)
        .await
        .expect("bezoek");
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    gast.join(room.id).await?;
    let groet = gast
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { from, text, .. }
                if *from == bot && text.contains("Vaste2") =>
            {
                Some(text.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(groet, "Hoi Vaste2, welkom!");
    Ok(())
}

/// Zet de flag `bot_gids` op `stand`.
async fn gids(state: &AppState, stand: FlagStand) {
    state
        .flags
        .zet(&state.db, Flag::BotGids, stand, None)
        .await
        .expect("flag");
}

/// Een gids loopt mee naar de deurmat die naar de gevraagde plek gaat, en
/// verwijst naar de Plattegrond als er hier geen mat heen gaat.
#[tokio::test]
async fn een_gids_wijst_de_weg() -> TestResult {
    let (addr, state) = server_met_state().await;
    gids(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Wegwijzer", REGISTER_PATH).await?;
    let room = create(&mut owner, "Hal").await?;
    owner.join(room.id).await?;
    let mat = place(&mut owner, "deurmat", TilePos::new(5, 5), 0).await?;
    owner
        .send(&ClientMsg::SetItemTarget {
            id: mat.id,
            room_id: pixelplein_protocol::QUIZ_ID,
        })
        .await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;

    owner
        .send(&ClientMsg::Chat {
            text: "Waar is de quiz?".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "De Quiz? Loop maar mee, het is deze mat!"
    );
    // Hij loopt naar een tegel naast de mat.
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarMoves { moves } => moves
                .iter()
                .find(|m| {
                    m.id == bot && (m.pos.x - mat.pos.x).abs().max((m.pos.y - mat.pos.y).abs()) <= 1
                })
                .map(|_| ()),
            _ => None,
        })
        .await?;

    tokio::time::sleep(Duration::from_millis(500)).await;
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, hoe kom ik bij het zwembad?".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "Buitenbad De Plons vind je op de Plattegrond, onder Het Plein."
    );
    Ok(())
}

/// Met de flag uit weet een bot de weg niet.
#[tokio::test]
async fn met_de_flag_uit_geen_gids() -> TestResult {
    let (addr, state) = server_met_state().await;
    gids(&state, FlagStand::Uit).await;
    let mut owner = player(&addr, "Verdwaald", REGISTER_PATH).await?;
    let room = create(&mut owner, "Doolhof").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, waar is de quiz?".into(),
            mode: ChatMode::Shout,
        })
        .await?;
    let zin = zegt(&mut owner, bot).await?;
    assert!(!zin.contains("Quiz"), "{zin}");
    Ok(())
}

/// Zet de flag `bot_spelleider` op `stand`.
async fn spelleider(state: &AppState, stand: FlagStand) {
    state
        .flags
        .zet(&state.db, Flag::BotSpelleider, stand, None)
        .await
        .expect("flag");
}

/// Zegt `text` hardop.
async fn zeg(bot: &mut Bot, text: &str) -> Result<(), BotError> {
    bot.send(&ClientMsg::Chat {
        text: text.into(),
        mode: ChatMode::Shout,
    })
    .await
}

/// Raad het getal: met hoger en lager vind je het altijd.
#[tokio::test]
async fn een_spelleider_laat_je_een_getal_raden() -> TestResult {
    let (addr, state) = server_met_state().await;
    spelleider(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Rader", REGISTER_PATH).await?;
    let room = create(&mut owner, "Raadkamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;

    zeg(&mut owner, "Butlerbot, raad het getal!").await?;
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "Ik denk aan een getal van 1 tot 100. Raad maar!"
    );
    let (mut van, mut tot) = (1u8, 100u8);
    for _ in 0..8 {
        let gok = van + (tot - van) / 2;
        // Niet sneller dan de chat toelaat (vijf per vijf seconden).
        tokio::time::sleep(Duration::from_millis(1000)).await;
        zeg(&mut owner, &gok.to_string()).await?;
        let antwoord = zegt(&mut owner, bot).await?;
        match antwoord.as_str() {
            "Hoger!" => van = gok + 1,
            "Lager!" => tot = gok - 1,
            goed => {
                assert!(
                    goed.starts_with(&format!("Goed, Rader! Het was {gok}.")),
                    "{goed}"
                );
                return Ok(());
            }
        }
    }
    panic!("in acht keer is elk getal tot 100 te raden");
}

/// Een quiz met de vragen van de eigenaar: wie het antwoord zegt, wint.
#[tokio::test]
async fn een_spelleider_houdt_een_quiz() -> TestResult {
    let (addr, state) = server_met_state().await;
    spelleider(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Quizbaas", REGISTER_PATH).await?;
    let room = create(&mut owner, "Quizkamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::BotBewaar {
            item: paal.id.0,
            instellingen: BotInstellingen {
                naam: "Quizzy".into(),
                zinnen: vec!["Hallo!".into()],
                rondlopen: false,
                groeten: false,
                antwoorden: Vec::new(),
                ober: false,
                vragen: vec![BotVraag {
                    vraag: "Hoeveel poten heeft een spin?".into(),
                    antwoord: "acht".into(),
                }],
                regels: Vec::new(),
            },
        })
        .await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    zeg(&mut owner, "Quizzy, quiz!").await?;
    assert!(zegt(&mut owner, bot).await?.starts_with("Quiz! 1 vragen"));
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "Vraag 1: Hoeveel poten heeft een spin?"
    );
    zeg(&mut owner, "zes").await?;
    zeg(&mut owner, "Acht!").await?;
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "Goed, Quizbaas! Het was acht."
    );
    assert_eq!(
        zegt(&mut owner, bot).await?,
        "Klaar! Quizbaas wint met 1 goed."
    );
    Ok(())
}

/// Met de flag uit begint een bot geen spelletje.
#[tokio::test]
async fn met_de_flag_uit_geen_spelletje() -> TestResult {
    let (addr, state) = server_met_state().await;
    spelleider(&state, FlagStand::Uit).await;
    let mut owner = player(&addr, "Spelloos", REGISTER_PATH).await?;
    let room = create(&mut owner, "Saaie kamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    zeg(&mut owner, "Butlerbot, raad het getal!").await?;
    let zin = zegt(&mut owner, bot).await?;
    assert!(!zin.contains("getal"), "{zin}");
    Ok(())
}

/// Zet de flag `bot_blokjes` op `stand`.
async fn blokjes(state: &AppState, stand: FlagStand) {
    state
        .flags
        .zet(&state.db, Flag::BotBlokjes, stand, None)
        .await
        .expect("flag");
}

/// Regels voor de tests: een woord, een tegel en binnenkomen.
fn regels() -> Vec<BotRegel> {
    vec![
        BotRegel {
            als: BotAls::Woord {
                woord: "taart".into(),
            },
            dan: vec![
                BotDoe::Zeg {
                    zin: "Taart voor {naam}!".into(),
                },
                BotDoe::Gebaar {
                    gebaar: GestureKind::Clap,
                },
            ],
        },
        BotRegel {
            als: BotAls::Tegel {
                tegel: TilePos::new(5, 5),
            },
            dan: vec![
                BotDoe::Zeg {
                    zin: "Daar staat de mat.".into(),
                },
                BotDoe::KomBij,
            ],
        },
        BotRegel {
            als: BotAls::Binnen,
            dan: vec![BotDoe::Zeg {
                zin: "Hoi {naam}, pak een stoel.".into(),
            }],
        },
    ]
}

/// Bewaart Regelbot met de regels van [`regels`]; wat de server terugstuurt.
async fn bewaar_regels(bot: &mut Bot, item: ItemId) -> Result<BotInstellingen, BotError> {
    bot.send(&ClientMsg::BotBewaar {
        item: item.0,
        instellingen: BotInstellingen {
            naam: "Regelbot".into(),
            zinnen: vec!["Ik ben Regelbot.".into()],
            rondlopen: false,
            groeten: false,
            regels: regels(),
            ..BotInstellingen::default()
        },
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::BotInstellingen {
            item: i,
            instellingen,
        } if *i == item.0 => Some(instellingen.clone()),
        _ => None,
    })
    .await
}

/// Een bot volgt de regels van zijn eigenaar: op een woord, een tegel en
/// wie binnenkomt.
#[tokio::test]
async fn een_bot_volgt_zijn_regels() -> TestResult {
    let (addr, state) = server_met_state().await;
    blokjes(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Regelaar", REGISTER_PATH).await?;
    let room = create(&mut owner, "Regelkamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    // Met een nieuwe naam komt hij opnieuw binnen, als dezelfde avatar.
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    let inst = bewaar_regels(&mut owner, paal.id).await?;
    assert_eq!(inst.regels, regels(), "bewaard zoals gegeven");

    zeg(&mut owner, "Wie wil er taart?").await?;
    assert_eq!(zegt(&mut owner, bot).await?, "Taart voor Regelaar!");
    assert_eq!(
        gebaar_of_zin(&mut owner, bot).await?,
        Some(Some(GestureKind::Clap))
    );

    // Op de tegel: hij zegt het en komt naar je toe.
    tokio::time::sleep(Duration::from_millis(600)).await;
    owner
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(5, 5),
        })
        .await?;
    assert_eq!(zegt(&mut owner, bot).await?, "Daar staat de mat.");
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarMoves { moves } => moves
                .iter()
                .find(|m| m.id == bot && (m.pos.x - 5).abs().max((m.pos.y - 5).abs()) <= 1)
                .map(|_| ()),
            _ => None,
        })
        .await?;

    // Wie binnenkomt, krijgt de zin van de regel (de bot groet zelf niet).
    tokio::time::sleep(Duration::from_millis(600)).await;
    let mut gast = player(&addr, "Gastje", REGISTER_PATH).await?;
    gast.join(room.id).await?;
    assert_eq!(zegt(&mut gast, bot).await?, "Hoi Gastje, pak een stoel.");
    Ok(())
}

/// Met de flag uit bewaart een bot geen regels en volgt hij ze niet.
#[tokio::test]
async fn met_de_flag_uit_geen_regels() -> TestResult {
    let (addr, state) = server_met_state().await;
    blokjes(&state, FlagStand::Uit).await;
    let mut owner = player(&addr, "Regelloos", REGISTER_PATH).await?;
    let room = create(&mut owner, "Vrije kamer").await?;
    owner.join(room.id).await?;
    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    let inst = bewaar_regels(&mut owner, paal.id).await?;
    assert!(inst.regels.is_empty(), "{:?}", inst.regels);
    zeg(&mut owner, "Regelbot, taart?").await?;
    assert_eq!(zegt(&mut owner, bot).await?, "Ik ben Regelbot.");
    Ok(())
}

/// Een portier onthoudt alleen wie er kwam terwijl hij er stond: een plek
/// zonder bot houdt niet bij wie er langskomt, en een bot die je later
/// neerzet, kan dus niet vertellen wie er vóór hem was.
#[tokio::test]
async fn zonder_bot_wordt_bezoek_niet_onthouden() -> TestResult {
    let (addr, state) = server_met_state().await;
    portier(&state, FlagStand::Aan).await;
    let mut owner = player(&addr, "Zonderbot", REGISTER_PATH).await?;
    let room = create(&mut owner, "Stil huis").await?;
    owner.join(room.id).await?;
    let mut gast = player(&addr, "Voorbijganger", REGISTER_PATH).await?;
    gast.join(room.id).await?;
    // Een paar ticks: een portier zou het nu bewaard hebben.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let bewaard = state.db.bot_bezoek(room.id, 0, 100).await.expect("bezoek");
    assert!(bewaard.is_empty(), "{bewaard:?}");

    let paal = place(&mut owner, "butlerbot", TilePos::new(1, 1), 0).await?;
    let (bot, _) = bot_komt(&mut owner, paal.id).await?;
    owner
        .send(&ClientMsg::Chat {
            text: "Butlerbot, wie was er?".into(),
            mode: ChatMode::Say,
        })
        .await?;
    let tekst = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { from, text, .. }
                if *from == bot && (text.starts_with("Sinds") || text.starts_with("Niemand")) =>
            {
                Some(text.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(tekst, "Niemand anders sinds gisteren.");
    Ok(())
}
