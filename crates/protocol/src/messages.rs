//! The two message enums: what a client may say, and what the server says.

use serde::{Deserialize, Serialize};

use crate::blokkeren::BlockedPlayer;
use crate::buren::{Buur, BuurPlace, BuurRequest, ChatSummary, PrivateMessage};
use crate::dagopdracht::Dagopdracht;
use crate::dier::{Commando, DierActie, DierLook, DierStap, DierState, Huisdier, Voer, Voerbak};
use crate::flags::FlagStand;
use crate::gastenboek::GastenboekEntry;
use crate::ids::{AvatarId, ItemId, RoomId, UserId};
use crate::kaartje::Kaartje;
use crate::kleding::Stuk;
use crate::kleurvlak::{ColouredTile, KleurvlakState};
use crate::markt::RugzakItem;
use crate::moderatie::{ModAction, Report, ReportReason};
use crate::quiz::QuizState;
use crate::rooms::{RoomSettings, RoomSummary, RoomTab};
use crate::ruil::RuilView;
use crate::spaarpad::PadStand;
use crate::stoelendans::StoelendansState;
use crate::tekening::Dot;
use crate::types::{
    Appearance, AvatarState, AvatarStep, ChatMode, ErrorCode, GestureKind, ItemState, RoomInfo,
    Snack, TilePos, UserInfo,
};
use crate::verdiensten::{Mutatie, Verdienste};
use crate::zwembad::{DiveMove, Springplank};

/// A message from a client to the server.
///
/// The server is authoritative: these are requests, and the server decides
/// what happens and tells everyone involved through [`ServerMsg`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    /// First message on every connection.
    Hello {
        /// The [`PROTOCOL_VERSION`](crate::PROTOCOL_VERSION) the client speaks.
        version: u32,
        /// Session token of the player's account. Without one the server
        /// answers [`ErrorCode::NotLoggedIn`](crate::ErrorCode::NotLoggedIn):
        /// only players with an account come in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
    },
    /// Enter a Plek, leaving the current one if any.
    JoinRoom {
        room_id: RoomId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
    },
    /// Leave the current Plek.
    LeaveRoom,
    /// Walk to a tile; the server plans the route.
    WalkTo { pos: TilePos },
    /// Say something.
    Chat { text: String, mode: ChatMode },
    /// Make a gesture.
    Gesture { kind: GestureKind },
    /// Change how your avatar looks. Kept for the rest of the session.
    SetAppearance { appearance: Appearance },
    /// Put a new item down where everyone may build (the Proefplek). `def`
    /// is a key from the catalogue (`assets/data/spul.ron`), `rot` is 0, 2,
    /// 4 or 6.
    PlaceItem { def: String, pos: TilePos, rot: u8 },
    /// Move a placed item to another tile, possibly turning it.
    MoveItem { id: ItemId, pos: TilePos, rot: u8 },
    /// Turn a placed item a quarter on the spot.
    RotateItem { id: ItemId },
    /// Pick a placed item up, back into the rugzak.
    PickupItem { id: ItemId },
    /// Pick up all spul in the Plek at once, back into the rugzakken of
    /// their owners. Only the owner of the Plek, or anyone where everyone
    /// builds.
    PickupAll,
    /// Use an item: switch a lamp, roll a dice, take a teleport plate
    /// (walking onto it first). See [`Interaction`](crate::Interaction).
    UseItem { id: ItemId },
    /// Choose where a deurmat sends whoever steps on it. Needs building
    /// rights.
    SetItemTarget { id: ItemId, room_id: RoomId },
    /// Draw on a whiteboard in the Plek you are in: set these pixels (at
    /// most [`MAX_DOTS`](crate::tekening::MAX_DOTS)). Everyone else there
    /// gets [`ServerMsg::DrawingDots`].
    Draw { id: ItemId, dots: Vec<Dot> },
    /// Wipe a whiteboard clean. Needs building rights (or a beheerder).
    WipeDrawing { id: ItemId },
    /// Report the drawing on a whiteboard to the beheerders, against
    /// whoever drew on it last.
    ReportDrawing { id: ItemId },
    /// Put an item from your rugzak down in the Plek you are in. Needs
    /// building rights; in Pixelplein's own Plekken use
    /// [`ClientMsg::PlaceItem`] instead.
    PlaceOwned { id: ItemId, pos: TilePos, rot: u8 },
    /// Buy one `def` from the Markt (needs an account). `key` names this
    /// purchase: a second `Buy` with the same key is not charged again,
    /// so a double click buys once. The server answers
    /// [`ServerMsg::Bought`] and [`ServerMsg::Wallet`].
    Buy { def: String, key: u32 },
    /// Koop een patroon voor muur of vloer, of een uitzicht (sleutel uit
    /// [`crate::patroon`], zoals `behang:strepen`). `key` werkt als bij
    /// [`ClientMsg::Buy`]. De server antwoordt
    /// [`ServerMsg::PatroonGekocht`] en [`ServerMsg::Wallet`].
    KoopPatroon { patroon: String, key: u32 },
    /// Trek kledingstuk `item` uit je rugzak aan: het gaat naar je
    /// kledingkast. De server antwoordt [`ServerMsg::KledingErbij`].
    Aantrekken { item: ItemId },
    /// Ask for today's dagopdrachten; the server answers
    /// [`ServerMsg::Dagopdrachten`]. Needs an account.
    ListDagopdrachten,
    /// Ask where your Knopen came from; the server answers
    /// [`ServerMsg::Verdiensten`]. Needs an account.
    ListVerdiensten,
    /// Ask what is in your rugzak; the server answers
    /// [`ServerMsg::Rugzak`].
    ListRugzak,
    /// Ask for a list of the Plattegrond; the server answers
    /// [`ServerMsg::RoomList`].
    ListRooms { tab: RoomTab },
    /// Put a star on a players' Plek, or take it off again (see
    /// [`RoomTab::Favorites`]). Needs an account; at most
    /// [`MAX_FAVORITES`](crate::rooms::MAX_FAVORITES) stars. The server
    /// answers [`ServerMsg::Favorite`].
    SetFavorite { room_id: RoomId, favorite: bool },
    /// Go somewhere at random ("Zomaar ergens heen"): a Plek with people,
    /// whose door is open to everyone and that is not full. The server
    /// answers as for [`ClientMsg::JoinRoom`], or with
    /// [`ErrorCode::RoomNotFound`](crate::ErrorCode::RoomNotFound) when
    /// there is no such Plek but the one you are in.
    RandomRoom,
    /// Make a new Plek of your own from one of the
    /// [`LAYOUTS`](crate::LAYOUTS); the server answers
    /// [`ServerMsg::RoomCreated`]. Needs an account.
    CreateRoom { name: String, layout: String },
    /// Change the settings of the Plek you are in and own.
    UpdateRoom { settings: RoomSettings },
    /// Give the Plek you are in and own a floor plan you drew, in the text
    /// format of `pixelplein-world` (see
    /// [`check_drawn_layout`](crate::rooms::check_drawn_layout)). Spul
    /// that no longer fits goes back into its owner's rugzak; whoever
    /// stood on a tile that is gone goes to the door. Everyone inside gets
    /// a new [`ServerMsg::RoomSnapshot`].
    SaveLayout { layout: String },
    /// Let a player build in the Plek you are in and own.
    GiveRights { name: String },
    /// Take building rights away again.
    TakeRights { name: String },
    /// Put a player on the guest list of the Plek you are in and own:
    /// they may always come in, whatever the door. The server answers
    /// [`ServerMsg::RoomGuests`].
    AddGuest { name: String },
    /// Take a player off the guest list again.
    RemoveGuest { name: String },
    /// Throw away a Plek of your own for good. Everyone in it goes to Het
    /// Plein and all spul in it goes back into its owner's rugzak. The
    /// server answers [`ServerMsg::RoomDeleted`].
    DeleteRoom { room_id: RoomId },
    /// Ring the bell at the locked door of a Plek. Whoever is inside and
    /// may build there hears it ([`ServerMsg::Doorbell`]); the answer comes
    /// as [`ServerMsg::BellAnswer`].
    RingBell { room_id: RoomId },
    /// Answer the bell of `user` at the Plek you are in: open lets them in
    /// once. Needs building rights there.
    AnswerBell { user: UserId, open: bool },
    /// Ask the player with this account name to be your Buur. If they
    /// asked you already, you are Buren at once. Needs an account.
    AskBuur { name: String },
    /// Answer a request of `user` to be Buren.
    AnswerBuur { user: UserId, accept: bool },
    /// Stop being Buren with `user`.
    RemoveBuur { user: UserId },
    /// Go to the Plek your Buur `user` is in; its door decides as always.
    FollowBuur { user: UserId },
    /// Invite your Buur `user`, who is online, to the Plek you are in: they
    /// get [`ServerMsg::Invited`]. If its door is not open to them and you
    /// may build there, it opens for them once, for
    /// [`INVITE_SECS`](crate::buren::INVITE_SECS). The server answers
    /// [`ServerMsg::Notice`].
    Invite { user: UserId },
    /// Send your Buur `to` a private message. It waits for them if they
    /// are offline.
    SendPrivate { to: UserId, text: String },
    /// Ask for the kept messages with `with`, newest first in pages of
    /// [`crate::buren::CHAT_PAGE`]: those before message `before`, or the
    /// newest without it. The server answers [`ServerMsg::ChatHistory`].
    ChatHistory {
        with: UserId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<u64>,
    },
    /// You have read the messages of `with` up to message `upto`.
    ChatRead { with: UserId, upto: u64 },
    /// Report the conversation with `with` to the beheerders; its last
    /// messages go with the report.
    ReportChat { with: UserId, reason: ReportReason },
    /// Blokkeer `user`: je ziet diens chat en berichten niet meer, die kan
    /// je geen verzoeken sturen, en Buren zijn jullie niet meer. De server
    /// antwoordt met [`ServerMsg::BlockList`].
    Block { user: UserId },
    /// Deblokkeer `user` weer. De server antwoordt met [`ServerMsg::BlockList`].
    Unblock { user: UserId },
    /// Ask `user`, a player with an account in the same Plek, to ruil.
    RuilAsk { user: UserId },
    /// Answer a request to ruil; yes opens the ruil for both.
    RuilAnswer { user: UserId, accept: bool },
    /// What you put in the ruil, from your rugzak: all of it, each time.
    /// Takes back both agreements.
    RuilOffer { items: Vec<ItemId> },
    /// Agree with what is on the table; once both agree, confirm the ruil.
    RuilAgree,
    /// Stop the ruil.
    RuilStop,
    /// Start a game of Kleurvlak in the Kleurvlak plek.
    KleurvlakStart,
    /// Start een spel Stoelendans in de plek van Stoelendans.
    StoelendansStart,
    /// Start een spel in de plek van de Quiz.
    QuizStart,
    /// Join (or leave) the queue for the springplank in the zwembad.
    /// Needs swimwear.
    DiveQueue { join: bool },
    /// Jump off the springplank with these moves (at most
    /// [`MAX_MOVES`](crate::zwembad::MAX_MOVES)); only for whoever stands on it.
    Dive { moves: Vec<DiveMove> },
    /// Hold up a score from 1 to 10 for the jump the jury scores now.
    DiveScore { score: u8 },
    /// Mute, send away or ban a visitor of the Plek you are in. Needs to
    /// be the owner of the Plek, or a beheerder.
    Moderate { avatar: AvatarId, action: ModAction },
    /// Let a banned player into your Plek again.
    LiftBan { name: String },
    /// Report a player in the same Plek to the beheerders.
    Report {
        avatar: AvatarId,
        reason: ReportReason,
    },
    /// Beheerders only: keep an account out of all of Pixelplein for
    /// `days` days (0 lifts the ban).
    GlobalBan { user: UserId, days: u16 },
    /// Beheerders only: ask for the open reports; the server answers
    /// [`ServerMsg::Reports`].
    ListReports,
    /// Beheerders only: mark a report as handled.
    HandleReport { id: u64 },
    /// Ask for the visitekaartje of `user`, a player with an account; the
    /// server answers [`ServerMsg::Kaartje`].
    Kaartje { user: UserId },
    /// Change the short line on your own visitekaartje (needs an account).
    /// An empty zin clears it. The server answers with your new
    /// [`ServerMsg::Kaartje`].
    SetZin { zin: String },
    /// Geef `user`, een speler met een account in dezelfde plek, een
    /// pluim. Hoogstens [`PLUIMEN_PER_DAG`](crate::kaartje::PLUIMEN_PER_DAG)
    /// per dag, niet aan jezelf en één per speler per dag. De server
    /// antwoordt met hun nieuwe [`ServerMsg::Kaartje`].
    GeefPluim { user: UserId },
    /// Bewaar de naam en zinnen van de bot op laadpaal `item`; alleen
    /// de eigenaar van de plek mag dat.
    BotBewaar {
        item: u64,
        instellingen: crate::BotInstellingen,
    },
    /// Graveer `tekst` op beker `item`; alleen wie in de plek mag bouwen,
    /// en maar één keer. De server antwoordt met [`ServerMsg::Beker`].
    Graveer { item: u64, tekst: String },
    /// Vraag het gastenboek van de plek waar je bent; de server antwoordt
    /// met [`ServerMsg::Gastenboek`].
    Gastenboek,
    /// Schrijf een boodschap in het gastenboek van de plek waar je bent
    /// (met een account, niet in je eigen plek). De server antwoordt met
    /// het nieuwe [`ServerMsg::Gastenboek`].
    WriteGastenboek { text: String },
    /// Wis boodschap `id` uit het gastenboek van de plek waar je bent: de
    /// eigenaar en beheerders elke, wie schreef de eigen.
    WipeGastenboek { id: u64 },
    /// Meld boodschap `id` uit het gastenboek van de plek waar je bent bij
    /// de beheerders.
    ReportGastenboek { id: u64, reason: ReportReason },
    /// Koop een huisdier met deze look en naam (met een account). `key`
    /// noemt deze aankoop, zoals bij [`ClientMsg::Buy`]. De server
    /// antwoordt met [`ServerMsg::DierBought`] en [`ServerMsg::Wallet`].
    BuyDier {
        look: DierLook,
        naam: String,
        key: u32,
    },
    /// Vraag je eigen dieren; de server antwoordt met [`ServerMsg::Dieren`].
    ListDieren,
    /// Neem dier `id` mee, of laat ze allemaal thuis (`None`). Het dier
    /// komt meteen in de plek waar je bent. De server antwoordt met
    /// [`ServerMsg::Dieren`].
    TakeDier {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u64>,
    },
    /// Geef je eigen dier `id`, dat met je mee is, een commando.
    CommandDier { id: u64, commando: Commando },
    /// Aai dier `id` in de plek waar je bent.
    StrokeDier { id: u64 },
    /// Voer je eigen dier `id` met `voer` uit je voerbak.
    FeedDier {
        id: u64,
        #[serde(default)]
        voer: Voer,
    },
    /// Koop [`crate::dier::VOER_PER_KEER`] porties `voer`. Met dezelfde
    /// `key` gebeurt het maar één keer. De server antwoordt met
    /// [`ServerMsg::Voerbak`] en [`ServerMsg::Wallet`].
    BuyVoer { voer: Voer, key: u32 },
    /// Stap op je eigen paard `id` (dat met je mee is), of met `None` er
    /// weer af. Iedereen in de plek hoort [`ServerMsg::DierRijder`].
    RijDier { id: Option<u64> },
    /// Laat je dier `id` wonen in de plek waar je bent (alleen een eigen
    /// plek). Daar loopt het rond, ook als je er niet bent; het gaat niet
    /// meer mee. [`ClientMsg::TakeDier`] haalt het weer op. De server
    /// antwoordt met [`ServerMsg::Dieren`].
    ZetDier { id: u64 },
    /// Alleen beheerders: zet feature flag `flag` (een sleutel als
    /// `gastenboek`) op `stand`. Zonder `stand`, of met een lege `flag`,
    /// zet de server niets. Het antwoord is [`ServerMsg::FlagStanden`],
    /// na een wijziging met een [`ServerMsg::Notice`]; wie online is, krijgt een nieuwe
    /// [`ServerMsg::Flags`] als er voor hem iets verandert.
    Flag {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        flag: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stand: Option<FlagStand>,
    },
    /// Vraag hoe ver je op de open spaarpaden bent; de server antwoordt
    /// [`ServerMsg::Spaarpad`]. Alleen met een account.
    ListSpaarpad,
    /// Keep-alive and latency check; the server answers [`ServerMsg::Pong`].
    Ping { nonce: u32 },
}

/// A message from the server to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    /// Answer to an accepted [`ClientMsg::Hello`].
    Welcome {
        user: UserInfo,
        protocol: u32,
        /// The player is a beheerder (from M15).
        #[serde(default, skip_serializing_if = "is_false")]
        admin: bool,
    },
    /// De [`Flag`](crate::Flag)s die voor deze speler aan staan, als
    /// sleutels (zie [`ActieveFlags`](crate::ActieveFlags)); na
    /// [`ServerMsg::Welcome`] en bij elke wijziging. Wat er niet in staat,
    /// staat uit.
    Flags { aan: Vec<String> },
    /// Alleen voor beheerders: alle flags met hun stand, voor het venster
    /// met schakelaars; antwoord op [`ClientMsg::Flag`].
    FlagStanden { flags: Vec<crate::flags::FlagInfo> },
    /// Everything about a Plek the client just entered.
    RoomSnapshot {
        room: RoomInfo,
        /// Floor plan in the text format of `pixelplein-world`.
        layout: String,
        avatars: Vec<AvatarState>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<ItemState>,
    },
    /// Someone entered the Plek.
    AvatarJoined { avatar: AvatarState },
    /// Someone left the Plek.
    AvatarLeft { id: AvatarId },
    /// All steps taken in one tick, in a single message.
    AvatarMoves { moves: Vec<AvatarStep> },
    /// An avatar made a gesture; `None` ends a lasting gesture.
    /// `Sleep` means it fell asleep; any other one means it is awake (to
    /// wake a sleeper the server sends the lasting gesture again, or
    /// `None`).
    AvatarGesture {
        id: AvatarId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<GestureKind>,
    },
    /// An avatar took something from a fridge, or ate it up (`None`).
    /// Sent to a newcomer for everyone who holds something.
    AvatarHolds {
        id: AvatarId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snack: Option<Snack>,
    },
    /// An avatar changed how it looks.
    AvatarAppearance {
        id: AvatarId,
        appearance: Appearance,
    },
    /// Someone spoke.
    ChatMessage {
        from: AvatarId,
        text: String,
        mode: ChatMode,
    },
    /// An item was put down.
    ItemPlaced { item: ItemState },
    /// An item was moved or turned; `item` is its new state.
    ItemMoved { item: ItemState },
    /// An item was picked up.
    ItemRemoved { id: ItemId },
    /// An item shows something else: on or off, a number on a dice.
    ItemChanged { id: ItemId, state: u8 },
    /// The whole drawing on a whiteboard: after entering a Plek (only for
    /// boards with a drawing), and when a board is wiped. `pixels` is in
    /// the wire form of [`Drawing`](crate::tekening::Drawing); `by` is who
    /// drew on it last.
    Drawing {
        id: ItemId,
        pixels: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Someone drew these pixels on a whiteboard.
    DrawingDots {
        id: ItemId,
        dots: Vec<Dot>,
        by: String,
    },
    /// How many Knopen you have; sent after logging in with an account
    /// and after every change. `bonus` is today's bonus, when it was just
    /// given.
    Wallet {
        knopen: u32,
        #[serde(default, skip_serializing_if = "is_zero")]
        bonus: u32,
    },
    /// Today's dagopdrachten and which are done; sent after logging in,
    /// on [`ClientMsg::ListDagopdrachten`] and whenever one is done.
    Dagopdrachten { opdrachten: Vec<Dagopdracht> },
    /// Wat je verdiende, op [`ClientMsg::ListVerdiensten`]: per bron (in de
    /// volgorde van [`Bron::ALL`](crate::verdiensten::Bron::ALL)) vandaag
    /// en in totaal, wat je in totaal uitgaf, en de laatste regels van het
    /// logboek van je Knopen, nieuwste eerst.
    Verdiensten {
        bronnen: Vec<Verdienste>,
        uitgegeven: u32,
        recent: Vec<Mutatie>,
    },
    /// The purchase `key` went through; `item` is in your rugzak now.
    Bought { key: u32, item: RugzakItem },
    /// Alle patronen die je gekocht hebt (sleutels uit [`crate::patroon`]);
    /// komt na het inloggen.
    Patronen { patronen: Vec<String> },
    /// De aankoop `key` is gelukt: `patroon` is nu van je.
    PatroonGekocht { key: u32, patroon: String },
    /// Everything in your rugzak.
    Rugzak { items: Vec<RugzakItem> },
    /// Alle kleding in je kledingkast; komt na het inloggen.
    Kledingkast { stukken: Vec<Stuk> },
    /// Je trok een kledingstuk aan: het zit nu in je kledingkast. `item`
    /// is het spul uit je rugzak dat daarvoor op is; `None` als het een
    /// paspop in de plek was (die verdwijnt met [`ServerMsg::ItemRemoved`]).
    KledingErbij { stuk: Stuk, item: Option<ItemId> },
    /// Spul of yours was picked up in the Plek you are in and went back
    /// into your rugzak.
    RugzakAdded { item: RugzakItem },
    /// One list of the Plattegrond.
    RoomList {
        tab: RoomTab,
        rooms: Vec<RoomSummary>,
    },
    /// Plek `room_id` has a star of yours now, or not any more.
    Favorite { room_id: RoomId, favorite: bool },
    /// Your new Plek is ready to enter.
    RoomCreated { room: RoomSummary },
    /// Something about the Plek you are in changed: its settings, or
    /// whether you may build.
    RoomUpdated { room: RoomInfo },
    /// Who may build in your Plek; sent to its owner on entering and on
    /// every change.
    RoomRights { names: Vec<String> },
    /// Who may always come in to your Plek; sent to its owner on entering
    /// and on every change.
    RoomGuests { names: Vec<String> },
    /// Your Plek is gone for good.
    RoomDeleted { room_id: RoomId, name: String },
    /// `name` rings the bell at the door of the Plek you are in. Sent to
    /// everyone inside who may build there.
    Doorbell { user: UserId, name: String },
    /// The bell of `user` was answered, or they stopped waiting: take the
    /// question away.
    DoorbellDone { user: UserId },
    /// Whether the door of `room_id` opened for you. If it did, you enter
    /// straight away and a [`ServerMsg::RoomSnapshot`] follows.
    BellAnswer { room_id: RoomId, open: bool },
    /// Your Buren and the open requests to you; sent after logging in with
    /// an account.
    Buren {
        buren: Vec<Buur>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        requests: Vec<BuurRequest>,
    },
    /// A Buur came online, went offline or to another Plek, or you just
    /// became Buren.
    BuurChanged { buur: Buur },
    /// You and `user` are no longer Buren.
    BuurRemoved { user: UserId },
    /// Someone asks to be your Buur.
    BuurRequested { request: BuurRequest },
    /// Your request to `name` went out; they will see it when they are
    /// online.
    BuurAsked { name: String },
    /// Your Buur `user` invites you to the Plek `room`; go there with
    /// [`ClientMsg::JoinRoom`].
    Invited {
        user: UserId,
        name: String,
        room: BuurPlace,
    },
    /// A private message to you, or one of yours that went out. Messages
    /// that waited while you were offline come after [`ServerMsg::Buren`].
    PrivateMsg { msg: PrivateMessage },
    /// Your conversations, newest first; sent after [`ServerMsg::Buren`]
    /// when logging in.
    Chats { chats: Vec<ChatSummary> },
    /// A page of kept messages with `with`, oldest first; `more` when
    /// there are older ones.
    ChatHistory {
        with: UserId,
        messages: Vec<PrivateMessage>,
        #[serde(default)]
        more: bool,
    },
    /// Wie je hebt geblokkeerd, op naam; na het inloggen en na elke
    /// verandering.
    BlockList { players: Vec<BlockedPlayer> },
    /// `user`, in the same Plek, asks to ruil.
    RuilAsked { user: UserId, name: String },
    /// The ruil as it stands now; sent on every change.
    RuilState { ruil: RuilView },
    /// The ruil stopped without swapping anything; `reason` is shown.
    RuilClosed { reason: String },
    /// The ruil went through: `gave` left your rugzak, `got` came in.
    RuilDone {
        gave: Vec<ItemId>,
        got: Vec<RugzakItem>,
    },
    /// How the game of Kleurvlak stands; sent on entering the plek, when
    /// the phase changes and about once a second during a game.
    Kleurvlak { game: KleurvlakState },
    /// Tiles that took a team's colour this tick. Sent with all coloured
    /// tiles on entering during a game. A new game starts uncoloured.
    TilesColoured { tiles: Vec<ColouredTile> },
    /// Hoe het spel Stoelendans staat; bij binnenkomen in de plek, bij elke
    /// nieuwe fase en ongeveer elke seconde tijdens het zoeken.
    Stoelendans { game: StoelendansState },
    /// Hoe de Quiz staat; bij binnenkomen in de plek, bij elke nieuwe fase
    /// en ongeveer elke seconde tijdens een vraag.
    Quiz { game: QuizState },
    /// How the springplank in the zwembad stands; sent on entering the
    /// zwembad and whenever it changes.
    Springplank { plank: Springplank },
    /// `avatar` jumped off the springplank: it flies from the plank on
    /// item `plank` to `to` in the water, with these moves.
    Dived {
        avatar: AvatarId,
        plank: ItemId,
        moves: Vec<DiveMove>,
        to: TilePos,
    },
    /// `avatar` holds up a score for the jump.
    ScoreCard { avatar: AvatarId, score: u8 },
    /// Something the player should know, such as that a report was sent
    /// or that the owner muted them.
    Notice { text: String },
    /// The players banned from your Plek; only sent to the owner.
    RoomBans { names: Vec<String> },
    /// The open reports, newest first; only sent to beheerders.
    Reports { reports: Vec<Report> },
    /// The visitekaartje of a player with an account.
    Kaartje { kaartje: Kaartje },
    /// `name` gaf je een pluim; `knopen` is wat je ervoor kreeg (0 als je
    /// vandaag genoeg pluim-Knopen had).
    PluimGekregen { name: String, knopen: u32 },
    /// Het gastenboek van plek `room`, nieuwste eerst; zonder boodschappen
    /// van spelers die jij of de eigenaar hebt geblokkeerd.
    Gastenboek {
        room: RoomId,
        entries: Vec<GastenboekEntry>,
    },
    /// Je eigen dieren, oudste eerst.
    Dieren { dieren: Vec<Huisdier> },
    /// De aankoop `key` ging door; `dier` is van jou.
    DierBought { key: u32, dier: Huisdier },
    /// Wat er in je voerbak zit, na kopen of voeren, en samen met
    /// [`ServerMsg::Dieren`].
    Voerbak { voerbak: Voerbak },
    /// Op dier `id` rijdt nu `rijder`, of niemand meer. Een bereden dier
    /// staat waar de rijder staat.
    DierRijder {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rijder: Option<AvatarId>,
    },
    /// Hoe het nu met je dier gaat, na eten, aaien of een commando.
    DierUpdated { dier: Huisdier },
    /// Er kwam een dier in de plek, of het was er al toen je binnenkwam.
    DierJoined { dier: DierState },
    /// Een dier ging weg uit de plek.
    DierLeft { id: u64 },
    /// De instellingen van de bot op laadpaal `item`, om te veranderen:
    /// de eigenaar dubbelklikte op de laadpaal.
    BotInstellingen {
        item: u64,
        instellingen: crate::BotInstellingen,
    },
    /// Wat er op beker `item` staat: je dubbelklikte erop. Met
    /// `mag_graveren` mag jij er nu iets op zetten.
    Beker {
        item: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        opschrift: Option<crate::Opschrift>,
        #[serde(default)]
        mag_graveren: bool,
    },
    /// Alle stappen van dieren in één tik.
    DierMoves { stappen: Vec<DierStap> },
    /// Een dier doet iets; `None` is weer gewoon staan.
    DierDoes {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actie: Option<DierActie>,
    },
    /// Hoe ver je bent op elk spaarpad dat nu open is (het Spaarpad en
    /// een seizoenspad); na het inloggen, op [`ClientMsg::ListSpaarpad`]
    /// en na elke stap.
    Spaarpad { paden: Vec<PadStand> },
    /// A request was refused or failed. `message` is shown to the player.
    Error { code: ErrorCode, message: String },
    /// Answer to [`ClientMsg::Ping`] with the same nonce.
    Pong { nonce: u32 },
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}
