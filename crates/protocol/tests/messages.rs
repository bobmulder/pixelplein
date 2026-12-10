//! Roundtrip and snapshot tests for every message.
//!
//! Each variant of `ClientMsg` and `ServerMsg` has a sample below. The
//! roundtrip tests check that encode → decode gives the same message; the
//! snapshot tests pin the exact JSON on the wire, so a change to the wire
//! format shows up in review (and should raise `PROTOCOL_VERSION`).

use pixelplein_protocol::kleding::{Gedragen, Stuk};
use pixelplein_protocol::verdiensten::{Bron, Mutatie, Verdienste};
use pixelplein_protocol::*;

fn avatar(id: u32, name: &str) -> AvatarState {
    AvatarState {
        id: AvatarId(id),
        user: UserId(1000 + u64::from(id)),
        name: name.to_owned(),
        pos: TilePos::new(3, 4),
        z: 2,
        dir: Direction::SouthEast,
        gesture: None,
        asleep: false,
        appearance: Appearance {
            skin: 2,
            body: 7,
            pattern: Pattern::Stripes,
            hat: Hat::Beanie,
            eyes: Eyes::Happy,
            swim: false,
            kleding: Gedragen::default(),
            haar: None,
        },
        bot: None,
    }
}

fn huisdier() -> Huisdier {
    Huisdier {
        id: 4,
        naam: "Bello".into(),
        look: DierLook {
            soort: Soort::Hond,
            kleur: 3,
            ras: 0,
        },
        ervaring: 7,
        vol: 80,
        energie: 95,
        mee: true,
        plek: None,
        plek_naam: None,
    }
}

/// One sample per client message, named after its tag.
fn client_samples() -> Vec<(&'static str, ClientMsg)> {
    vec![
        (
            "hello_token",
            ClientMsg::Hello {
                version: PROTOCOL_VERSION,
                token: Some("abc123".into()),
            },
        ),
        (
            "join_room",
            ClientMsg::JoinRoom {
                room_id: RoomId(1),
                password: None,
            },
        ),
        (
            "join_room_password",
            ClientMsg::JoinRoom {
                room_id: RoomId(42),
                password: Some("geheim".into()),
            },
        ),
        ("leave_room", ClientMsg::LeaveRoom),
        (
            "walk_to",
            ClientMsg::WalkTo {
                pos: TilePos::new(5, 7),
            },
        ),
        (
            "chat_say",
            ClientMsg::Chat {
                text: "Hoi allemaal!".into(),
                mode: ChatMode::Say,
            },
        ),
        (
            "chat_shout",
            ClientMsg::Chat {
                text: "HALLO".into(),
                mode: ChatMode::Shout,
            },
        ),
        (
            "chat_whisper",
            ClientMsg::Chat {
                text: "psst".into(),
                mode: ChatMode::Whisper {
                    target: AvatarId(7),
                },
            },
        ),
        (
            "chat_think",
            ClientMsg::Chat {
                text: "zou er taart zijn?".into(),
                mode: ChatMode::Think,
            },
        ),
        (
            "chat_announce",
            ClientMsg::Chat {
                text: "Het zwembad sluit zo".into(),
                mode: ChatMode::Announce,
            },
        ),
        (
            "gesture",
            ClientMsg::Gesture {
                kind: GestureKind::Wave,
            },
        ),
        ("ping", ClientMsg::Ping { nonce: 99 }),
        (
            "flag",
            ClientMsg::Flag {
                flag: "gastenboek".into(),
                stand: Some(FlagStand::Beheerders),
            },
        ),
        (
            "place_item",
            ClientMsg::PlaceItem {
                def: "stoel".into(),
                pos: TilePos::new(2, 3),
                rot: 4,
            },
        ),
        (
            "move_item",
            ClientMsg::MoveItem {
                id: ItemId(12),
                pos: TilePos::new(5, 1),
                rot: 2,
            },
        ),
        ("rotate_item", ClientMsg::RotateItem { id: ItemId(12) }),
        ("pickup_item", ClientMsg::PickupItem { id: ItemId(12) }),
        ("pickup_all", ClientMsg::PickupAll),
        ("use_item", ClientMsg::UseItem { id: ItemId(12) }),
        (
            "draw",
            ClientMsg::Draw {
                id: ItemId(12),
                dots: vec![(0, 1), (43, 6)],
            },
        ),
        ("wipe_drawing", ClientMsg::WipeDrawing { id: ItemId(12) }),
        (
            "report_drawing",
            ClientMsg::ReportDrawing { id: ItemId(12) },
        ),
        (
            "place_owned",
            ClientMsg::PlaceOwned {
                id: ItemId(31),
                pos: TilePos::new(2, 3),
                rot: 2,
            },
        ),
        (
            "buy",
            ClientMsg::Buy {
                def: "stoel".into(),
                key: 7,
            },
        ),
        (
            "koop_patroon",
            ClientMsg::KoopPatroon {
                patroon: "behang:strepen".into(),
                key: 8,
            },
        ),
        ("list_rugzak", ClientMsg::ListRugzak),
        ("aantrekken", ClientMsg::Aantrekken { item: ItemId(31) }),
        ("list_dagopdrachten", ClientMsg::ListDagopdrachten),
        ("list_verdiensten", ClientMsg::ListVerdiensten),
        ("list_spaarpad", ClientMsg::ListSpaarpad),
        (
            "set_item_target",
            ClientMsg::SetItemTarget {
                id: ItemId(12),
                room_id: RoomId(101),
            },
        ),
        (
            "list_rooms",
            ClientMsg::ListRooms {
                tab: RoomTab::Popular,
            },
        ),
        (
            "list_rooms_search",
            ClientMsg::ListRooms {
                tab: RoomTab::Search {
                    query: "kelder".into(),
                },
            },
        ),
        (
            "list_rooms_favorites",
            ClientMsg::ListRooms {
                tab: RoomTab::Favorites,
            },
        ),
        (
            "list_rooms_recent",
            ClientMsg::ListRooms {
                tab: RoomTab::Recent,
            },
        ),
        (
            "list_rooms_frequent",
            ClientMsg::ListRooms {
                tab: RoomTab::Frequent,
            },
        ),
        (
            "list_rooms_buren",
            ClientMsg::ListRooms {
                tab: RoomTab::Buren,
            },
        ),
        ("random_room", ClientMsg::RandomRoom),
        (
            "set_favorite",
            ClientMsg::SetFavorite {
                room_id: RoomId(101),
                favorite: true,
            },
        ),
        (
            "create_room",
            ClientMsg::CreateRoom {
                name: "Bobs hok".into(),
                layout: "kamertje".into(),
            },
        ),
        (
            "update_room",
            ClientMsg::UpdateRoom {
                settings: RoomSettings {
                    name: "Bobs hok".into(),
                    description: "Kom binnen!".into(),
                    door: DoorMode::Password,
                    password: Some("sesam".into()),
                    max_users: 12,
                    wall: 3,
                    floor: 1,
                    wall_pattern: 2,
                    floor_pattern: 1,
                    view: 4,
                    ..RoomSettings::default()
                },
            },
        ),
        (
            "save_layout",
            ClientMsg::SaveLayout {
                layout: "xxxx\nd000\nx011\n".into(),
            },
        ),
        (
            "give_rights",
            ClientMsg::GiveRights {
                name: "Tegelfan".into(),
            },
        ),
        (
            "take_rights",
            ClientMsg::TakeRights {
                name: "Tegelfan".into(),
            },
        ),
        (
            "add_guest",
            ClientMsg::AddGuest {
                name: "Noor".into(),
            },
        ),
        (
            "remove_guest",
            ClientMsg::RemoveGuest {
                name: "Noor".into(),
            },
        ),
        (
            "delete_room",
            ClientMsg::DeleteRoom {
                room_id: RoomId(101),
            },
        ),
        (
            "ring_bell",
            ClientMsg::RingBell {
                room_id: RoomId(101),
            },
        ),
        (
            "answer_bell",
            ClientMsg::AnswerBell {
                user: UserId(7),
                open: true,
            },
        ),
        (
            "set_appearance",
            ClientMsg::SetAppearance {
                appearance: Appearance {
                    skin: 5,
                    body: 9,
                    pattern: Pattern::Plain,
                    hat: Hat::Headphones,
                    eyes: Eyes::Sleepy,
                    swim: false,
                    kleding: Gedragen::default(),
                    haar: None,
                },
            },
        ),
        (
            "set_appearance_kleding",
            ClientMsg::SetAppearance {
                appearance: Appearance {
                    skin: 5,
                    body: 9,
                    pattern: Pattern::Plain,
                    hat: Hat::Headphones,
                    eyes: Eyes::Sleepy,
                    swim: false,
                    kleding: Gedragen {
                        hoofd: Some(Stuk { id: 20, kleur: 2 }),
                        schoenen: Some(Stuk { id: 140, kleur: 0 }),
                        ..Gedragen::default()
                    },
                    haar: Some(Haar { stijl: 4, kleur: 2 }),
                },
            },
        ),
        (
            "ask_buur",
            ClientMsg::AskBuur {
                name: "Mira".into(),
            },
        ),
        (
            "answer_buur",
            ClientMsg::AnswerBuur {
                user: UserId(7),
                accept: true,
            },
        ),
        ("remove_buur", ClientMsg::RemoveBuur { user: UserId(7) }),
        ("follow_buur", ClientMsg::FollowBuur { user: UserId(7) }),
        ("invite", ClientMsg::Invite { user: UserId(7) }),
        (
            "send_private",
            ClientMsg::SendPrivate {
                to: UserId(7),
                text: "Kom je naar mijn plek?".into(),
            },
        ),
        (
            "chat_history",
            ClientMsg::ChatHistory {
                with: UserId(7),
                before: Some(120),
            },
        ),
        (
            "chat_read",
            ClientMsg::ChatRead {
                with: UserId(7),
                upto: 121,
            },
        ),
        (
            "report_chat",
            ClientMsg::ReportChat {
                with: UserId(7),
                reason: ReportReason::Bullying,
            },
        ),
        ("block", ClientMsg::Block { user: UserId(7) }),
        ("unblock", ClientMsg::Unblock { user: UserId(7) }),
        ("ruil_ask", ClientMsg::RuilAsk { user: UserId(7) }),
        (
            "ruil_answer",
            ClientMsg::RuilAnswer {
                user: UserId(7),
                accept: true,
            },
        ),
        (
            "ruil_offer",
            ClientMsg::RuilOffer {
                items: vec![ItemId(40), ItemId(41)],
            },
        ),
        ("ruil_agree", ClientMsg::RuilAgree),
        ("ruil_stop", ClientMsg::RuilStop),
        ("kleurvlak_start", ClientMsg::KleurvlakStart),
        ("stoelendans_start", ClientMsg::StoelendansStart),
        ("quiz_start", ClientMsg::QuizStart),
        ("dive_queue", ClientMsg::DiveQueue { join: true }),
        (
            "dive",
            ClientMsg::Dive {
                moves: vec![DiveMove::Salto, DiveMove::Schroef],
            },
        ),
        ("dive_score", ClientMsg::DiveScore { score: 8 }),
        (
            "moderate",
            ClientMsg::Moderate {
                avatar: AvatarId(4),
                action: ModAction::Mute,
            },
        ),
        (
            "lift_ban",
            ClientMsg::LiftBan {
                name: "Pestkop".into(),
            },
        ),
        (
            "report",
            ClientMsg::Report {
                avatar: AvatarId(4),
                reason: ReportReason::Language,
            },
        ),
        (
            "global_ban",
            ClientMsg::GlobalBan {
                user: UserId(12),
                days: 7,
            },
        ),
        ("list_reports", ClientMsg::ListReports),
        ("handle_report", ClientMsg::HandleReport { id: 3 }),
        ("kaartje", ClientMsg::Kaartje { user: UserId(12) }),
        (
            "set_zin",
            ClientMsg::SetZin {
                zin: "Altijd in voor Kleurvlak".into(),
            },
        ),
        ("geef_pluim", ClientMsg::GeefPluim { user: UserId(12) }),
        (
            "bot_bewaar",
            ClientMsg::BotBewaar {
                item: 7,
                instellingen: pixelplein_protocol::BotInstellingen {
                    naam: "Bram".into(),
                    zinnen: vec!["Hoi!".into()],
                    rondlopen: true,
                    groeten: false,
                    antwoorden: Vec::new(),
                    ober: false,
                    vragen: Vec::new(),
                    regels: Vec::new(),
                },
            },
        ),
        (
            "graveer",
            ClientMsg::Graveer {
                item: 7,
                tekst: "Kampioen 2026".into(),
            },
        ),
        ("gastenboek", ClientMsg::Gastenboek),
        (
            "write_gastenboek",
            ClientMsg::WriteGastenboek {
                text: "Wat een gezellige plek!".into(),
            },
        ),
        ("wipe_gastenboek", ClientMsg::WipeGastenboek { id: 7 }),
        (
            "report_gastenboek",
            ClientMsg::ReportGastenboek {
                id: 7,
                reason: ReportReason::Language,
            },
        ),
        (
            "buy_dier",
            ClientMsg::BuyDier {
                look: DierLook {
                    soort: Soort::Konijn,
                    kleur: 3,
                    ras: 1,
                },
                naam: "Bello".into(),
                key: 12,
            },
        ),
        ("list_dieren", ClientMsg::ListDieren),
        ("take_dier", ClientMsg::TakeDier { id: Some(4) }),
        ("take_dier_none", ClientMsg::TakeDier { id: None }),
        (
            "command_dier",
            ClientMsg::CommandDier {
                id: 4,
                commando: Commando::Zit,
            },
        ),
        ("stroke_dier", ClientMsg::StrokeDier { id: 4 }),
        (
            "feed_dier",
            ClientMsg::FeedDier {
                id: 4,
                voer: Voer::Lekkernij,
            },
        ),
        ("rij_dier", ClientMsg::RijDier { id: Some(4) }),
        ("rij_dier_af", ClientMsg::RijDier { id: None }),
        (
            "buy_voer",
            ClientMsg::BuyVoer {
                voer: Voer::Brokjes,
                key: 13,
            },
        ),
        ("zet_dier", ClientMsg::ZetDier { id: 4 }),
    ]
}

/// One sample per server message, named after its tag.
fn server_samples() -> Vec<(&'static str, ServerMsg)> {
    let mut sitting = avatar(2, "Zitkussen");
    sitting.gesture = Some(GestureKind::Sit);
    vec![
        (
            "welcome",
            ServerMsg::Welcome {
                user: UserInfo {
                    id: UserId(1001),
                    name: "Tegelfan".into(),
                },
                protocol: PROTOCOL_VERSION,
                admin: false,
            },
        ),
        (
            "welcome_admin",
            ServerMsg::Welcome {
                user: UserInfo {
                    id: UserId(1),
                    name: "Beheer".into(),
                },
                protocol: PROTOCOL_VERSION,
                admin: true,
            },
        ),
        (
            "flags",
            ServerMsg::Flags {
                aan: vec!["markt".into(), "gastenboek".into()],
            },
        ),
        (
            "flag_standen",
            ServerMsg::FlagStanden {
                flags: vec![pixelplein_protocol::flags::FlagInfo {
                    flag: "markt".into(),
                    naam: "De Markt".into(),
                    omschrijving: "Kopen op de Markt.".into(),
                    stand: FlagStand::Uit,
                    standaard: FlagStand::Aan,
                    door: Some("Bob".into()),
                    op: Some(1_796_000_000),
                }],
            },
        ),
        (
            "room_snapshot",
            ServerMsg::RoomSnapshot {
                room: RoomInfo {
                    id: RoomId(1),
                    name: "Het Plein".into(),
                    description: "Iedereen is welkom.".into(),
                    max_users: 50,
                    may_build: true,
                    ..RoomInfo::default()
                },
                layout: "x000\nd000\nx011".into(),
                avatars: vec![avatar(1, "Tegelfan"), sitting],
                items: vec![
                    ItemState {
                        id: ItemId(9),
                        def: "kruk".into(),
                        pos: TilePos::new(2, 1),
                        z: 0,
                        rot: 2,
                        ..ItemState::default()
                    },
                    ItemState {
                        id: ItemId(10),
                        def: "lamp".into(),
                        pos: TilePos::new(1, 1),
                        z: 0,
                        rot: 0,
                        state: 1,
                        target: None,
                    },
                    ItemState {
                        id: ItemId(11),
                        def: "deurmat".into(),
                        pos: TilePos::new(1, 2),
                        z: 0,
                        rot: 0,
                        state: 0,
                        target: Some(RoomId(2)),
                    },
                ],
            },
        ),
        (
            "avatar_joined",
            ServerMsg::AvatarJoined {
                avatar: avatar(3, "Nieuwkomer"),
            },
        ),
        ("avatar_left", ServerMsg::AvatarLeft { id: AvatarId(3) }),
        (
            "avatar_moves",
            ServerMsg::AvatarMoves {
                moves: vec![
                    AvatarStep {
                        id: AvatarId(1),
                        pos: TilePos::new(4, 4),
                        z: 2,
                        dir: Direction::East,
                        rolled: false,
                    },
                    AvatarStep {
                        id: AvatarId(2),
                        pos: TilePos::new(-1, 0),
                        z: 0,
                        dir: Direction::NorthWest,
                        rolled: true,
                    },
                ],
            },
        ),
        (
            "avatar_gesture",
            ServerMsg::AvatarGesture {
                id: AvatarId(1),
                kind: Some(GestureKind::Dance),
            },
        ),
        (
            "avatar_holds",
            ServerMsg::AvatarHolds {
                id: AvatarId(1),
                snack: Some(Snack::Ijsje),
            },
        ),
        (
            "avatar_holds_nothing",
            ServerMsg::AvatarHolds {
                id: AvatarId(1),
                snack: None,
            },
        ),
        (
            "avatar_gesture_end",
            ServerMsg::AvatarGesture {
                id: AvatarId(1),
                kind: None,
            },
        ),
        (
            "chat_message",
            ServerMsg::ChatMessage {
                from: AvatarId(1),
                text: "Hoi allemaal!".into(),
                mode: ChatMode::Say,
            },
        ),
        (
            "chat_message_whisper",
            ServerMsg::ChatMessage {
                from: AvatarId(1),
                text: "psst".into(),
                mode: ChatMode::Whisper {
                    target: AvatarId(2),
                },
            },
        ),
        (
            "error",
            ServerMsg::Error {
                code: ErrorCode::RateLimited,
                message: "Rustig aan, je praat te snel.".into(),
            },
        ),
        (
            "avatar_appearance",
            ServerMsg::AvatarAppearance {
                id: AvatarId(7),
                appearance: Appearance {
                    skin: 0,
                    body: 3,
                    pattern: Pattern::Dots,
                    hat: Hat::Crown,
                    eyes: Eyes::Round,
                    swim: false,
                    kleding: Gedragen::default(),
                    haar: None,
                },
            },
        ),
        ("pong", ServerMsg::Pong { nonce: 99 }),
        (
            "item_placed",
            ServerMsg::ItemPlaced {
                item: ItemState {
                    id: ItemId(12),
                    def: "tafel".into(),
                    pos: TilePos::new(2, 3),
                    z: 0,
                    rot: 0,
                    ..ItemState::default()
                },
            },
        ),
        (
            "item_moved",
            ServerMsg::ItemMoved {
                item: ItemState {
                    id: ItemId(12),
                    def: "tafel".into(),
                    pos: TilePos::new(4, 3),
                    z: 2,
                    rot: 2,
                    ..ItemState::default()
                },
            },
        ),
        ("item_removed", ServerMsg::ItemRemoved { id: ItemId(12) }),
        (
            "wallet",
            ServerMsg::Wallet {
                knopen: 215,
                bonus: 25,
            },
        ),
        (
            "wallet_plain",
            ServerMsg::Wallet {
                knopen: 190,
                bonus: 0,
            },
        ),
        (
            "verdiensten",
            ServerMsg::Verdiensten {
                bronnen: vec![
                    Verdienste {
                        bron: Bron::Aanwezig,
                        vandaag: 10,
                        totaal: 120,
                    },
                    Verdienste {
                        bron: Bron::Pluimen,
                        vandaag: 0,
                        totaal: 3,
                    },
                ],
                uitgegeven: 40,
                recent: vec![
                    Mutatie {
                        delta: 5,
                        reden: "aanwezig".into(),
                        wanneer: 1_796_800_000,
                    },
                    Mutatie {
                        delta: -40,
                        reden: "markt:stoel".into(),
                        wanneer: 1_796_790_000,
                    },
                ],
            },
        ),
        (
            "dagopdrachten",
            ServerMsg::Dagopdrachten {
                opdrachten: vec![
                    Dagopdracht {
                        kind: OpdrachtKind::Zwaai,
                        done: true,
                    },
                    Dagopdracht {
                        kind: OpdrachtKind::BezoekPlek,
                        done: false,
                    },
                    Dagopdracht {
                        kind: OpdrachtKind::Kleurvlak,
                        done: false,
                    },
                ],
            },
        ),
        (
            "spaarpad",
            ServerMsg::Spaarpad {
                paden: vec![
                    PadStand {
                        pad: "start".into(),
                        tellers: vec![
                            TellerStand {
                                teller: Teller::Praat,
                                aantal: 12,
                            },
                            TellerStand {
                                teller: Teller::Dagopdracht,
                                aantal: 1,
                            },
                        ],
                    },
                    PadStand {
                        pad: "december-2026".into(),
                        tellers: Vec::new(),
                    },
                ],
            },
        ),
        (
            "patronen",
            ServerMsg::Patronen {
                patronen: vec!["behang:strepen".into(), "uitzicht:zee".into()],
            },
        ),
        (
            "patroon_gekocht",
            ServerMsg::PatroonGekocht {
                key: 8,
                patroon: "vloer:planken".into(),
            },
        ),
        (
            "bought",
            ServerMsg::Bought {
                key: 7,
                item: RugzakItem {
                    id: ItemId(31),
                    def: "stoel".into(),
                },
            },
        ),
        (
            "kledingkast",
            ServerMsg::Kledingkast {
                stukken: vec![Stuk { id: 20, kleur: 0 }, Stuk { id: 41, kleur: 3 }],
            },
        ),
        (
            "kleding_erbij",
            ServerMsg::KledingErbij {
                stuk: Stuk { id: 41, kleur: 3 },
                item: Some(ItemId(31)),
            },
        ),
        (
            "kleding_erbij_paspop",
            ServerMsg::KledingErbij {
                stuk: Stuk { id: 20, kleur: 0 },
                item: None,
            },
        ),
        (
            "rugzak",
            ServerMsg::Rugzak {
                items: vec![RugzakItem {
                    id: ItemId(31),
                    def: "stoel".into(),
                }],
            },
        ),
        (
            "rugzak_added",
            ServerMsg::RugzakAdded {
                item: RugzakItem {
                    id: ItemId(32),
                    def: "lamp".into(),
                },
            },
        ),
        (
            "drawing",
            ServerMsg::Drawing {
                id: ItemId(12),
                pixels: String::new(),
                by: Some("Noor".into()),
            },
        ),
        (
            "drawing_dots",
            ServerMsg::DrawingDots {
                id: ItemId(12),
                dots: vec![(43, 6)],
                by: "Noor".into(),
            },
        ),
        (
            "item_changed",
            ServerMsg::ItemChanged {
                id: ItemId(12),
                state: 4,
            },
        ),
        (
            "room_list",
            ServerMsg::RoomList {
                tab: RoomTab::Mine,
                rooms: vec![
                    RoomSummary {
                        id: RoomId(100),
                        name: "Bobs hok".into(),
                        owner: Some("Bob".into()),
                        users: 3,
                        max_users: 12,
                        door: DoorMode::Locked,
                        favorite: true,
                        buren: vec!["Noor".into(), "Sem".into()],
                    },
                    RoomSummary {
                        id: RoomId(1),
                        name: "Het Plein".into(),
                        owner: None,
                        users: 40,
                        max_users: 100,
                        door: DoorMode::Open,
                        favorite: false,
                        buren: Vec::new(),
                    },
                ],
            },
        ),
        (
            "room_created",
            ServerMsg::RoomCreated {
                room: RoomSummary {
                    id: RoomId(101),
                    name: "Zolderkamer".into(),
                    owner: Some("Bob".into()),
                    users: 0,
                    max_users: 25,
                    door: DoorMode::Open,
                    favorite: false,
                    buren: Vec::new(),
                },
            },
        ),
        (
            "favorite",
            ServerMsg::Favorite {
                room_id: RoomId(101),
                favorite: false,
            },
        ),
        (
            "room_updated",
            ServerMsg::RoomUpdated {
                room: RoomInfo {
                    id: RoomId(101),
                    name: "Zolderkamer".into(),
                    description: String::new(),
                    max_users: 25,
                    may_build: true,
                    owner: Some("Bob".into()),
                    is_owner: true,
                    door: DoorMode::Password,
                    wall: 2,
                    floor: 4,
                    wall_pattern: 1,
                    floor_pattern: 3,
                    view: 2,
                    ..RoomInfo::default()
                },
            },
        ),
        (
            "room_rights",
            ServerMsg::RoomRights {
                names: vec!["Tegelfan".into(), "Mira".into()],
            },
        ),
        (
            "room_guests",
            ServerMsg::RoomGuests {
                names: vec!["Noor".into()],
            },
        ),
        (
            "room_deleted",
            ServerMsg::RoomDeleted {
                room_id: RoomId(101),
                name: "Kelderbar".into(),
            },
        ),
        (
            "doorbell",
            ServerMsg::Doorbell {
                user: UserId(7),
                name: "Mira".into(),
            },
        ),
        ("doorbell_done", ServerMsg::DoorbellDone { user: UserId(7) }),
        (
            "bell_answer",
            ServerMsg::BellAnswer {
                room_id: RoomId(101),
                open: false,
            },
        ),
        (
            "buren",
            ServerMsg::Buren {
                buren: vec![
                    Buur {
                        user: UserId(7),
                        name: "Mira".into(),
                        online: true,
                        place: Some(BuurPlace {
                            id: RoomId(1),
                            name: "Het Plein".into(),
                        }),
                    },
                    Buur {
                        user: UserId(8),
                        name: "Noor".into(),
                        online: false,
                        place: None,
                    },
                ],
                requests: vec![BuurRequest {
                    user: UserId(9),
                    name: "Sem".into(),
                }],
            },
        ),
        (
            "buren_empty",
            ServerMsg::Buren {
                buren: Vec::new(),
                requests: Vec::new(),
            },
        ),
        (
            "buur_changed",
            ServerMsg::BuurChanged {
                buur: Buur {
                    user: UserId(8),
                    name: "Noor".into(),
                    online: true,
                    place: None,
                },
            },
        ),
        ("buur_removed", ServerMsg::BuurRemoved { user: UserId(8) }),
        (
            "buur_requested",
            ServerMsg::BuurRequested {
                request: BuurRequest {
                    user: UserId(9),
                    name: "Sem".into(),
                },
            },
        ),
        (
            "invited",
            ServerMsg::Invited {
                user: UserId(9),
                name: "Sem".into(),
                room: BuurPlace {
                    id: RoomId(1042),
                    name: "Zolder van Sem".into(),
                },
            },
        ),
        (
            "buur_asked",
            ServerMsg::BuurAsked {
                name: "Mira".into(),
            },
        ),
        (
            "private_msg",
            ServerMsg::PrivateMsg {
                msg: PrivateMessage {
                    from: UserId(9),
                    to: UserId(7),
                    text: "Kom je naar mijn plek?".into(),
                    sent_at: 1_796_000_000,
                    id: 121,
                },
            },
        ),
        (
            "chats",
            ServerMsg::Chats {
                chats: vec![ChatSummary {
                    with: UserId(9),
                    name: "Sem".into(),
                    last: PrivateMessage {
                        from: UserId(9),
                        to: UserId(7),
                        text: "zullen we ruilen?".into(),
                        sent_at: 1_796_000_000,
                        id: 121,
                    },
                    unread: 2,
                }],
            },
        ),
        (
            "chat_history",
            ServerMsg::ChatHistory {
                with: UserId(9),
                messages: vec![PrivateMessage {
                    from: UserId(7),
                    to: UserId(9),
                    text: "hoi!".into(),
                    sent_at: 1_795_999_000,
                    id: 120,
                }],
                more: true,
            },
        ),
        (
            "ruil_asked",
            ServerMsg::RuilAsked {
                user: UserId(9),
                name: "Sem".into(),
            },
        ),
        (
            "ruil_state",
            ServerMsg::RuilState {
                ruil: RuilView {
                    with: UserId(9),
                    name: "Sem".into(),
                    mine: vec![RugzakItem {
                        id: ItemId(40),
                        def: "stoel".into(),
                    }],
                    theirs: vec![RugzakItem {
                        id: ItemId(50),
                        def: "lamp".into(),
                    }],
                    i_agree: true,
                    they_agree: true,
                    i_confirm: false,
                    they_confirm: true,
                },
            },
        ),
        (
            "block_list",
            ServerMsg::BlockList {
                players: vec![pixelplein_protocol::BlockedPlayer {
                    user: UserId(7),
                    name: "Sem".into(),
                }],
            },
        ),
        (
            "ruil_closed",
            ServerMsg::RuilClosed {
                reason: "Sem stopte de ruil.".into(),
            },
        ),
        (
            "kleurvlak",
            ServerMsg::Kleurvlak {
                game: KleurvlakState {
                    phase: KleurvlakPhase::Result,
                    ticks_left: 12,
                    teams: vec![
                        KleurvlakTeam {
                            team: 0,
                            score: 18,
                            players: vec![AvatarId(1), AvatarId(3)],
                        },
                        KleurvlakTeam {
                            team: 1,
                            score: 7,
                            players: vec![AvatarId(2), AvatarId(4)],
                        },
                    ],
                    winners: vec![0],
                },
            },
        ),
        (
            "kleurvlak_waiting",
            ServerMsg::Kleurvlak {
                game: KleurvlakState::default(),
            },
        ),
        (
            "stoelendans",
            ServerMsg::Stoelendans {
                game: StoelendansState {
                    phase: StoelendansPhase::RoundOver,
                    ticks_left: 4,
                    round: 2,
                    chairs: 2,
                    players: vec![AvatarId(1), AvatarId(3)],
                    out: vec![AvatarId(2)],
                    winner: None,
                },
            },
        ),
        (
            "quiz",
            ServerMsg::Quiz {
                game: QuizState {
                    phase: QuizPhase::Reveal,
                    ticks_left: 6,
                    number: 2,
                    total: 6,
                    question: "Hoeveel poten heeft een spin?".to_owned(),
                    answers: vec!["Zes".to_owned(), "Acht".to_owned(), "Tien".to_owned()],
                    correct: Some(1),
                    right: vec![AvatarId(1)],
                    scores: vec![
                        QuizScore {
                            avatar: AvatarId(1),
                            score: 2,
                        },
                        QuizScore {
                            avatar: AvatarId(3),
                            score: 1,
                        },
                    ],
                    winners: Vec::new(),
                },
            },
        ),
        (
            "quiz_waiting",
            ServerMsg::Quiz {
                game: QuizState::default(),
            },
        ),
        (
            "stoelendans_waiting",
            ServerMsg::Stoelendans {
                game: StoelendansState::default(),
            },
        ),
        (
            "tiles_coloured",
            ServerMsg::TilesColoured {
                tiles: vec![ColouredTile {
                    pos: TilePos::new(3, 4),
                    team: 1,
                }],
            },
        ),
        (
            "springplank",
            ServerMsg::Springplank {
                plank: Springplank {
                    on_plank: Some(AvatarId(3)),
                    ticks_left: 14,
                    queue: vec![AvatarId(5), AvatarId(2)],
                    judging: Some(Judging {
                        avatar: AvatarId(4),
                        name: "Noor".into(),
                        moves: vec![DiveMove::Bommetje],
                        ticks_left: 9,
                    }),
                    last: Some(DiveResult {
                        name: "Sem".into(),
                        moves: vec![DiveMove::Spreid],
                        tenths: 75,
                        scores: 4,
                    }),
                    best: Some(DiveResult {
                        name: "Lot".into(),
                        moves: vec![DiveMove::Salto, DiveMove::Schroef],
                        tenths: 92,
                        scores: 6,
                    }),
                },
            },
        ),
        (
            "springplank_empty",
            ServerMsg::Springplank {
                plank: Springplank::default(),
            },
        ),
        (
            "dived",
            ServerMsg::Dived {
                avatar: AvatarId(3),
                plank: ItemId(12),
                moves: vec![DiveMove::Salto],
                to: TilePos::new(7, 4),
            },
        ),
        (
            "score_card",
            ServerMsg::ScoreCard {
                avatar: AvatarId(5),
                score: 9,
            },
        ),
        (
            "notice",
            ServerMsg::Notice {
                text: "Je melding is verstuurd.".into(),
            },
        ),
        (
            "room_bans",
            ServerMsg::RoomBans {
                names: vec!["Pestkop".into()],
            },
        ),
        (
            "reports",
            ServerMsg::Reports {
                reports: vec![Report {
                    id: 3,
                    reporter: "Mira".into(),
                    target: "Pestkop".into(),
                    target_user: UserId(12),
                    target_guest: false,
                    room: "Het Plein".into(),
                    reason: ReportReason::Bullying,
                    chat: vec!["Pestkop: ga weg".into()],
                    at: 1_700_000_000,
                }],
            },
        ),
        (
            "kaartje",
            ServerMsg::Kaartje {
                kaartje: Kaartje {
                    user: UserId(12),
                    name: "Mira".into(),
                    zin: "Altijd in voor Kleurvlak".into(),
                    since: 1_700_000_000,
                    plekken: 2,
                    pluimen: 7,
                    pluim_gegeven: true,
                    pluimen_over: 2,
                },
            },
        ),
        (
            "pluim_gekregen",
            ServerMsg::PluimGekregen {
                name: "Noor".into(),
                knopen: 1,
            },
        ),
        (
            "gastenboek",
            ServerMsg::Gastenboek {
                room: RoomId(101),
                entries: vec![GastenboekEntry {
                    id: 7,
                    user: UserId(12),
                    name: "Mira".into(),
                    text: "Wat een gezellige plek!".into(),
                    at: 1_700_000_000,
                }],
            },
        ),
        (
            "dieren",
            ServerMsg::Dieren {
                dieren: vec![huisdier()],
            },
        ),
        (
            "dier_bought",
            ServerMsg::DierBought {
                key: 12,
                dier: huisdier(),
            },
        ),
        (
            "voerbak",
            ServerMsg::Voerbak {
                voerbak: Voerbak {
                    brokjes: 3,
                    lekkernij: 5,
                },
            },
        ),
        ("dier_updated", ServerMsg::DierUpdated { dier: huisdier() }),
        (
            "dier_rijder",
            ServerMsg::DierRijder {
                id: 4,
                rijder: Some(AvatarId(3)),
            },
        ),
        (
            "dier_joined",
            ServerMsg::DierJoined {
                dier: DierState {
                    id: 4,
                    baas: UserId(12),
                    baas_naam: "Mira".into(),
                    naam: "Bello".into(),
                    look: DierLook {
                        soort: Soort::Kat,
                        kleur: 7,
                        ras: 0,
                    },
                    niveau: 2,
                    pos: TilePos::new(3, 4),
                    z: 0,
                    dir: Direction::SouthWest,
                    pose: Some(DierActie::Zit),
                    rijder: Some(AvatarId(3)),
                },
            },
        ),
        ("dier_left", ServerMsg::DierLeft { id: 4 }),
        (
            "beker",
            ServerMsg::Beker {
                item: 7,
                opschrift: Some(pixelplein_protocol::Opschrift {
                    tekst: "Kampioen 2026".into(),
                    door: "Noor".into(),
                    op: 1_796_817_600,
                }),
                mag_graveren: false,
            },
        ),
        (
            "bot_instellingen",
            ServerMsg::BotInstellingen {
                item: 7,
                instellingen: pixelplein_protocol::BotInstellingen {
                    naam: "Bram".into(),
                    zinnen: vec!["Hoi!".into()],
                    rondlopen: true,
                    groeten: false,
                    antwoorden: Vec::new(),
                    ober: false,
                    vragen: Vec::new(),
                    regels: Vec::new(),
                },
            },
        ),
        (
            "dier_moves",
            ServerMsg::DierMoves {
                stappen: vec![DierStap {
                    id: 4,
                    pos: TilePos::new(4, 4),
                    z: 0,
                    dir: Direction::SouthEast,
                }],
            },
        ),
        (
            "dier_does",
            ServerMsg::DierDoes {
                id: 4,
                actie: Some(DierActie::Spring),
            },
        ),
        ("dier_stands", ServerMsg::DierDoes { id: 4, actie: None }),
        (
            "ruil_done",
            ServerMsg::RuilDone {
                gave: vec![ItemId(40)],
                got: vec![RugzakItem {
                    id: ItemId(50),
                    def: "lamp".into(),
                }],
            },
        ),
    ]
}

/// Exhaustive on purpose: adding a variant breaks the build here until it
/// gets a sample and a name in the list below.
fn client_kind(msg: &ClientMsg) -> &'static str {
    match msg {
        ClientMsg::Hello { .. } => "hello",
        ClientMsg::JoinRoom { .. } => "join_room",
        ClientMsg::LeaveRoom => "leave_room",
        ClientMsg::WalkTo { .. } => "walk_to",
        ClientMsg::Chat { .. } => "chat",
        ClientMsg::Gesture { .. } => "gesture",
        ClientMsg::SetAppearance { .. } => "set_appearance",
        ClientMsg::PlaceItem { .. } => "place_item",
        ClientMsg::MoveItem { .. } => "move_item",
        ClientMsg::RotateItem { .. } => "rotate_item",
        ClientMsg::PickupItem { .. } => "pickup_item",
        ClientMsg::PickupAll => "pickup_all",
        ClientMsg::UseItem { .. } => "use_item",
        ClientMsg::SetItemTarget { .. } => "set_item_target",
        ClientMsg::Draw { .. } => "draw",
        ClientMsg::WipeDrawing { .. } => "wipe_drawing",
        ClientMsg::ReportDrawing { .. } => "report_drawing",
        ClientMsg::PlaceOwned { .. } => "place_owned",
        ClientMsg::Buy { .. } => "buy",
        ClientMsg::KoopPatroon { .. } => "koop_patroon",
        ClientMsg::Aantrekken { .. } => "aantrekken",
        ClientMsg::ListRugzak => "list_rugzak",
        ClientMsg::ListDagopdrachten => "list_dagopdrachten",
        ClientMsg::ListVerdiensten => "list_verdiensten",
        ClientMsg::ListSpaarpad => "list_spaarpad",
        ClientMsg::ListRooms { .. } => "list_rooms",
        ClientMsg::SetFavorite { .. } => "set_favorite",
        ClientMsg::RandomRoom => "random_room",
        ClientMsg::CreateRoom { .. } => "create_room",
        ClientMsg::UpdateRoom { .. } => "update_room",
        ClientMsg::SaveLayout { .. } => "save_layout",
        ClientMsg::GiveRights { .. } => "give_rights",
        ClientMsg::TakeRights { .. } => "take_rights",
        ClientMsg::AddGuest { .. } => "add_guest",
        ClientMsg::RemoveGuest { .. } => "remove_guest",
        ClientMsg::DeleteRoom { .. } => "delete_room",
        ClientMsg::RingBell { .. } => "ring_bell",
        ClientMsg::AnswerBell { .. } => "answer_bell",
        ClientMsg::AskBuur { .. } => "ask_buur",
        ClientMsg::AnswerBuur { .. } => "answer_buur",
        ClientMsg::RemoveBuur { .. } => "remove_buur",
        ClientMsg::FollowBuur { .. } => "follow_buur",
        ClientMsg::Invite { .. } => "invite",
        ClientMsg::SendPrivate { .. } => "send_private",
        ClientMsg::ChatHistory { .. } => "chat_history",
        ClientMsg::ChatRead { .. } => "chat_read",
        ClientMsg::ReportChat { .. } => "report_chat",
        ClientMsg::Block { .. } => "block",
        ClientMsg::Unblock { .. } => "unblock",
        ClientMsg::RuilAsk { .. } => "ruil_ask",
        ClientMsg::RuilAnswer { .. } => "ruil_answer",
        ClientMsg::RuilOffer { .. } => "ruil_offer",
        ClientMsg::RuilAgree => "ruil_agree",
        ClientMsg::RuilStop => "ruil_stop",
        ClientMsg::KleurvlakStart => "kleurvlak_start",
        ClientMsg::StoelendansStart => "stoelendans_start",
        ClientMsg::QuizStart => "quiz_start",
        ClientMsg::DiveQueue { .. } => "dive_queue",
        ClientMsg::Dive { .. } => "dive",
        ClientMsg::DiveScore { .. } => "dive_score",
        ClientMsg::Moderate { .. } => "moderate",
        ClientMsg::LiftBan { .. } => "lift_ban",
        ClientMsg::Report { .. } => "report",
        ClientMsg::GlobalBan { .. } => "global_ban",
        ClientMsg::ListReports => "list_reports",
        ClientMsg::HandleReport { .. } => "handle_report",
        ClientMsg::Kaartje { .. } => "kaartje",
        ClientMsg::SetZin { .. } => "set_zin",
        ClientMsg::GeefPluim { .. } => "geef_pluim",
        ClientMsg::BotBewaar { .. } => "bot_bewaar",
        ClientMsg::Graveer { .. } => "graveer",
        ClientMsg::Gastenboek => "gastenboek",
        ClientMsg::WriteGastenboek { .. } => "write_gastenboek",
        ClientMsg::WipeGastenboek { .. } => "wipe_gastenboek",
        ClientMsg::ReportGastenboek { .. } => "report_gastenboek",
        ClientMsg::BuyDier { .. } => "buy_dier",
        ClientMsg::ListDieren => "list_dieren",
        ClientMsg::TakeDier { .. } => "take_dier",
        ClientMsg::CommandDier { .. } => "command_dier",
        ClientMsg::StrokeDier { .. } => "stroke_dier",
        ClientMsg::FeedDier { .. } => "feed_dier",
        ClientMsg::BuyVoer { .. } => "buy_voer",
        ClientMsg::RijDier { .. } => "rij_dier",
        ClientMsg::ZetDier { .. } => "zet_dier",
        ClientMsg::Ping { .. } => "ping",
        ClientMsg::Flag { .. } => "flag",
    }
}
const CLIENT_KINDS: &[&str] = &[
    "hello",
    "join_room",
    "leave_room",
    "walk_to",
    "chat",
    "gesture",
    "set_appearance",
    "place_item",
    "move_item",
    "rotate_item",
    "pickup_item",
    "pickup_all",
    "use_item",
    "set_item_target",
    "draw",
    "wipe_drawing",
    "report_drawing",
    "place_owned",
    "buy",
    "koop_patroon",
    "list_rugzak",
    "list_dagopdrachten",
    "list_rooms",
    "set_favorite",
    "random_room",
    "create_room",
    "update_room",
    "save_layout",
    "give_rights",
    "take_rights",
    "delete_room",
    "ring_bell",
    "answer_bell",
    "ask_buur",
    "answer_buur",
    "remove_buur",
    "follow_buur",
    "invite",
    "send_private",
    "chat_history",
    "chat_read",
    "report_chat",
    "ruil_ask",
    "ruil_answer",
    "ruil_offer",
    "ruil_agree",
    "ruil_stop",
    "kleurvlak_start",
    "dive_queue",
    "dive",
    "dive_score",
    "moderate",
    "lift_ban",
    "report",
    "global_ban",
    "list_reports",
    "handle_report",
    "kaartje",
    "set_zin",
    "gastenboek",
    "write_gastenboek",
    "wipe_gastenboek",
    "report_gastenboek",
    "buy_dier",
    "list_dieren",
    "take_dier",
    "command_dier",
    "stroke_dier",
    "feed_dier",
    "buy_voer",
    "rij_dier",
    "ping",
    "flag",
];

fn server_kind(msg: &ServerMsg) -> &'static str {
    match msg {
        ServerMsg::Welcome { .. } => "welcome",
        ServerMsg::Flags { .. } => "flags",
        ServerMsg::FlagStanden { .. } => "flag_standen",
        ServerMsg::RoomSnapshot { .. } => "room_snapshot",
        ServerMsg::AvatarJoined { .. } => "avatar_joined",
        ServerMsg::AvatarLeft { .. } => "avatar_left",
        ServerMsg::AvatarMoves { .. } => "avatar_moves",
        ServerMsg::AvatarGesture { .. } => "avatar_gesture",
        ServerMsg::AvatarHolds { .. } => "avatar_holds",
        ServerMsg::AvatarAppearance { .. } => "avatar_appearance",
        ServerMsg::ChatMessage { .. } => "chat_message",
        ServerMsg::ItemPlaced { .. } => "item_placed",
        ServerMsg::ItemMoved { .. } => "item_moved",
        ServerMsg::ItemRemoved { .. } => "item_removed",
        ServerMsg::ItemChanged { .. } => "item_changed",
        ServerMsg::Drawing { .. } => "drawing",
        ServerMsg::DrawingDots { .. } => "drawing_dots",
        ServerMsg::Wallet { .. } => "wallet",
        ServerMsg::Dagopdrachten { .. } => "dagopdrachten",
        ServerMsg::Verdiensten { .. } => "verdiensten",
        ServerMsg::Spaarpad { .. } => "spaarpad",
        ServerMsg::Bought { .. } => "bought",
        ServerMsg::Patronen { .. } => "patronen",
        ServerMsg::PatroonGekocht { .. } => "patroon_gekocht",
        ServerMsg::Rugzak { .. } => "rugzak",
        ServerMsg::Kledingkast { .. } => "kledingkast",
        ServerMsg::KledingErbij { .. } => "kleding_erbij",
        ServerMsg::RugzakAdded { .. } => "rugzak_added",
        ServerMsg::RoomList { .. } => "room_list",
        ServerMsg::Favorite { .. } => "favorite",
        ServerMsg::RoomCreated { .. } => "room_created",
        ServerMsg::RoomUpdated { .. } => "room_updated",
        ServerMsg::RoomRights { .. } => "room_rights",
        ServerMsg::RoomGuests { .. } => "room_guests",
        ServerMsg::RoomDeleted { .. } => "room_deleted",
        ServerMsg::Doorbell { .. } => "doorbell",
        ServerMsg::DoorbellDone { .. } => "doorbell_done",
        ServerMsg::BellAnswer { .. } => "bell_answer",
        ServerMsg::Buren { .. } => "buren",
        ServerMsg::BuurChanged { .. } => "buur_changed",
        ServerMsg::BuurRemoved { .. } => "buur_removed",
        ServerMsg::BuurRequested { .. } => "buur_requested",
        ServerMsg::Invited { .. } => "invited",
        ServerMsg::BuurAsked { .. } => "buur_asked",
        ServerMsg::PrivateMsg { .. } => "private_msg",
        ServerMsg::Chats { .. } => "chats",
        ServerMsg::ChatHistory { .. } => "chat_history",
        ServerMsg::BlockList { .. } => "block_list",
        ServerMsg::RuilAsked { .. } => "ruil_asked",
        ServerMsg::RuilState { .. } => "ruil_state",
        ServerMsg::RuilClosed { .. } => "ruil_closed",
        ServerMsg::RuilDone { .. } => "ruil_done",
        ServerMsg::Kleurvlak { .. } => "kleurvlak",
        ServerMsg::TilesColoured { .. } => "tiles_coloured",
        ServerMsg::Stoelendans { .. } => "stoelendans",
        ServerMsg::Quiz { .. } => "quiz",
        ServerMsg::Springplank { .. } => "springplank",
        ServerMsg::Dived { .. } => "dived",
        ServerMsg::ScoreCard { .. } => "score_card",
        ServerMsg::Notice { .. } => "notice",
        ServerMsg::RoomBans { .. } => "room_bans",
        ServerMsg::Reports { .. } => "reports",
        ServerMsg::Kaartje { .. } => "kaartje",
        ServerMsg::PluimGekregen { .. } => "pluim_gekregen",
        ServerMsg::Gastenboek { .. } => "gastenboek",
        ServerMsg::Dieren { .. } => "dieren",
        ServerMsg::DierBought { .. } => "dier_bought",
        ServerMsg::Voerbak { .. } => "voerbak",
        ServerMsg::DierRijder { .. } => "dier_rijder",
        ServerMsg::DierUpdated { .. } => "dier_updated",
        ServerMsg::DierJoined { .. } => "dier_joined",
        ServerMsg::DierLeft { .. } => "dier_left",
        ServerMsg::BotInstellingen { .. } => "bot_instellingen",
        ServerMsg::Beker { .. } => "beker",
        ServerMsg::DierMoves { .. } => "dier_moves",
        ServerMsg::DierDoes { .. } => "dier_does",
        ServerMsg::Error { .. } => "error",
        ServerMsg::Pong { .. } => "pong",
    }
}
const SERVER_KINDS: &[&str] = &[
    "welcome",
    "flags",
    "flag_standen",
    "room_snapshot",
    "avatar_joined",
    "avatar_left",
    "avatar_moves",
    "avatar_gesture",
    "avatar_holds",
    "avatar_appearance",
    "chat_message",
    "item_placed",
    "item_moved",
    "item_removed",
    "item_changed",
    "drawing",
    "drawing_dots",
    "wallet",
    "dagopdrachten",
    "patronen",
    "patroon_gekocht",
    "bought",
    "rugzak",
    "rugzak_added",
    "room_list",
    "favorite",
    "room_created",
    "room_updated",
    "room_rights",
    "room_deleted",
    "doorbell",
    "doorbell_done",
    "bell_answer",
    "buren",
    "buur_changed",
    "buur_removed",
    "buur_requested",
    "invited",
    "buur_asked",
    "private_msg",
    "chats",
    "chat_history",
    "ruil_asked",
    "ruil_state",
    "ruil_closed",
    "ruil_done",
    "kleurvlak",
    "tiles_coloured",
    "springplank",
    "dived",
    "score_card",
    "notice",
    "room_bans",
    "reports",
    "kaartje",
    "gastenboek",
    "dieren",
    "dier_bought",
    "voerbak",
    "dier_rijder",
    "dier_updated",
    "dier_joined",
    "dier_left",
    "dier_moves",
    "dier_does",
    "error",
    "pong",
];

#[test]
fn every_client_message_has_a_sample() {
    for kind in CLIENT_KINDS {
        assert!(
            client_samples()
                .iter()
                .any(|(_, m)| client_kind(m) == *kind),
            "no sample for client message {kind}"
        );
    }
}

#[test]
fn every_server_message_has_a_sample() {
    for kind in SERVER_KINDS {
        assert!(
            server_samples()
                .iter()
                .any(|(_, m)| server_kind(m) == *kind),
            "no sample for server message {kind}"
        );
    }
}

#[test]
fn tag_on_the_wire_matches_kind() {
    for (_, msg) in client_samples() {
        let value: serde_json::Value = serde_json::from_str(&encode(&msg)).expect("valid json");
        assert_eq!(value["t"], client_kind(&msg));
    }
    for (_, msg) in server_samples() {
        let value: serde_json::Value = serde_json::from_str(&encode(&msg)).expect("valid json");
        assert_eq!(value["t"], server_kind(&msg));
    }
}

#[test]
fn client_messages_roundtrip() {
    for (name, msg) in client_samples() {
        let frame = encode(&msg);
        let back: ClientMsg = decode(&frame).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back, msg, "{name}");
    }
}

#[test]
fn server_messages_roundtrip() {
    for (name, msg) in server_samples() {
        let frame = encode(&msg);
        let back: ServerMsg = decode(&frame).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back, msg, "{name}");
    }
}

#[test]
fn client_wire_format() {
    for (name, msg) in client_samples() {
        insta::assert_snapshot!(format!("client_{name}"), encode(&msg));
    }
}

#[test]
fn server_wire_format() {
    for (name, msg) in server_samples() {
        insta::assert_snapshot!(format!("server_{name}"), encode(&msg));
    }
}

#[test]
fn optional_fields_may_be_left_out() {
    let msg: ClientMsg = decode(r#"{"t":"hello","version":1}"#).expect("decodes");
    assert_eq!(
        msg,
        ClientMsg::Hello {
            version: 1,
            token: None,
        }
    );
    let msg: ServerMsg = decode(
        r#"{"t":"room_snapshot","room":{"id":1,"name":"P","max_users":5},"layout":"d0","avatars":[]}"#,
    )
    .expect("decodes");
    let ServerMsg::RoomSnapshot { room, items, .. } = msg else {
        panic!("wrong variant");
    };
    assert!(room.description.is_empty());
    assert!(items.is_empty());
}

#[test]
fn unknown_type_is_refused() {
    let err = decode::<ClientMsg>(r#"{"t":"teleport","pos":{"x":1,"y":1}}"#).expect_err("refused");
    assert!(matches!(err, DecodeError::Invalid(_)), "{err}");
}

#[test]
fn server_messages_are_not_client_messages() {
    let frame = encode(&ServerMsg::Pong { nonce: 1 });
    assert!(decode::<ClientMsg>(&frame).is_err());
}

#[test]
fn missing_tag_or_field_is_refused() {
    assert!(decode::<ClientMsg>(r#"{"nonce":1}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"walk_to"}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"walk_to","pos":{"x":1}}"#).is_err());
}

#[test]
fn wrong_types_and_ranges_are_refused() {
    // x is an i16 on the wire too.
    assert!(decode::<ClientMsg>(r#"{"t":"walk_to","pos":{"x":40000,"y":1}}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"ping","nonce":-1}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"gesture","kind":"backflip"}"#).is_err());
    assert!(decode::<ClientMsg>(r#"{"t":"chat","text":"hoi","mode":{"kind":"whisper"}}"#).is_err());
}

#[test]
fn malformed_json_is_refused() {
    for frame in [
        "",
        "{",
        "null",
        "[]",
        "\"ping\"",
        r#"{"t":"ping","nonce":1"#,
    ] {
        assert!(decode::<ClientMsg>(frame).is_err(), "{frame:?}");
    }
}

#[test]
fn oversized_frame_is_refused_before_parsing() {
    let text = "a".repeat(MAX_FRAME_BYTES);
    let frame = encode(&ClientMsg::Chat {
        text,
        mode: ChatMode::Say,
    });
    assert_eq!(
        decode::<ClientMsg>(&frame),
        Err(DecodeError::TooLarge { bytes: frame.len() })
    );
}

#[test]
fn full_room_snapshot_fits_in_a_frame() {
    // 50 visitors (the largest Pleinplek) with long names on a 32×32 floor.
    let layout = vec!["0".repeat(32); 32].join("\n");
    let avatars = (0..50).map(|i| avatar(i, "Zestienletters__")).collect();
    let frame = encode(&ServerMsg::RoomSnapshot {
        room: RoomInfo {
            id: RoomId(1),
            name: "Het Plein".into(),
            description: "x".repeat(200),
            max_users: 50,
            may_build: false,
            ..RoomInfo::default()
        },
        layout,
        avatars,
        items: Vec::new(),
    });
    assert!(frame.len() < MAX_FRAME_BYTES / 2, "{} bytes", frame.len());
}

#[test]
fn appearance_ranges_are_checked() {
    assert!(Appearance::default().is_valid());
    let last = Appearance {
        skin: SKIN_TONES - 1,
        body: BODY_COLOURS - 1,
        ..Appearance::default()
    };
    assert!(last.is_valid());
    assert!(
        !Appearance {
            skin: SKIN_TONES,
            ..last
        }
        .is_valid()
    );
    assert!(
        !Appearance {
            body: BODY_COLOURS,
            ..last
        }
        .is_valid()
    );
    // Unknown hats or eyes do not even decode.
    let bad = r#"{"t":"set_appearance","appearance":{"skin":0,"body":0,"pattern":"plain","hat":"top_hat","eyes":"dots"}}"#;
    assert!(decode::<ClientMsg>(bad).is_err());
}

#[test]
fn seeded_appearances_are_valid_and_varied() {
    let looks: Vec<Appearance> = (0..200).map(Appearance::from_seed).collect();
    assert!(looks.iter().all(Appearance::is_valid));
    assert_eq!(Appearance::from_seed(42), Appearance::from_seed(42));
    for hat in Hat::ALL {
        assert!(looks.iter().any(|a| a.hat == hat), "{hat:?} never picked");
    }
    let bodies: std::collections::HashSet<u8> = looks.iter().map(|a| a.body).collect();
    assert_eq!(bodies.len(), usize::from(BODY_COLOURS));
}

#[test]
fn avatars_without_appearance_get_the_default() {
    let old = r#"{"id":1,"user":2,"name":"Oud","pos":{"x":1,"y":2},"z":0,"dir":"south"}"#;
    let avatar: AvatarState = serde_json::from_str(old).expect("decodes");
    assert_eq!(avatar.appearance, Appearance::default());
}

#[test]
fn every_gesture_has_a_name_on_the_wire() {
    for kind in GestureKind::ALL {
        let msg = ClientMsg::Gesture { kind };
        let back: ClientMsg = decode(&encode(&msg)).expect("round trip");
        assert_eq!(back, msg);
    }
    assert_eq!(
        encode(&ClientMsg::Gesture {
            kind: GestureKind::Jump
        }),
        r#"{"t":"gesture","kind":"jump"}"#
    );
    // Awake is left out, so older snapshots read the same.
    let awake = avatar(1, "Noor");
    assert!(!encode(&awake).contains("asleep"));
    assert!(!encode(&awake).contains("bot"), "een speler is geen bot");
    let asleep = AvatarState {
        asleep: true,
        ..avatar(1, "Noor")
    };
    assert!(encode(&asleep).contains(r#""asleep":true"#));
    let back: AvatarState = decode(&encode(&asleep)).expect("round trip");
    assert!(back.asleep);
}
