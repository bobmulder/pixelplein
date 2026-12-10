//! The Plek actor: one tokio task per active Plek that owns its state.
//!
//! Nobody else touches a Plek's [`Room`]. Sessions send [`RoomCmd`]s to the
//! actor's inbox; the actor answers through each member's outbox. Every
//! tick (500 ms) runs the Plek; walking goes in [`WALK_PARTS`] parts per
//! tick, so a diagonal step can take longer than a straight one (see
//! [`pixelplein_world::step_parts`]). The steps of a part go out in one
//! [`ServerMsg::AvatarMoves`].

mod beker;
mod bot;
mod deur;
mod dier;
mod ijs;
mod moderatie;
mod quiz;
mod rolpad;
mod stoelendans;
mod tekening;
mod voetbal;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use pixelplein_protocol::kleurvlak::{REWARD, REWARDS_PER_DAY};
use pixelplein_protocol::rooms::MAX_ROOM_GUESTS;
use pixelplein_protocol::{
    Appearance, AvatarId, AvatarState, AvatarStep, Catalogue, ChatMode, DICE_ROLLING, Direction,
    DoorMode, ErrorCode, GestureKind, Interaction, ItemId, ItemState, Markt, ModAction,
    ReportReason, RoomId, RoomInfo, RoomSettings, RugzakItem, ServerMsg, Snack, TRAMPOLINE,
    TilePos, UserId, UserInfo, split_colour,
};
use pixelplein_world::{PlaceError, Room, RoomLayout, Step, WALK_PARTS};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior};

use crate::automod::{Automod, Mute};
use crate::db::Db;
use crate::filter::WordFilter;
use crate::kleurvlak::Kleurvlak;
use crate::plein::{Access, Entry, RoomDef};
use crate::registry::RoomRegistry;
use crate::zwembad::Bad;
use pixelplein_protocol::BotAls;
use pixelplein_protocol::DiveMove;
use pixelplein_protocol::dagopdracht::OpdrachtKind;
use pixelplein_protocol::zwembad::landing;
use pixelplein_tekst::{Tekst, tekst};

/// Messages one member's outbox can hold. A client that falls this far
/// behind is dropped from the Plek, so one slow connection never slows the
/// Plek down.
pub const OUTBOX_CAPACITY: usize = 256;

/// Commands a Plek's inbox can hold.
const INBOX_CAPACITY: usize = 1024;

/// Most items in one Plek.
pub const MAX_ITEMS: usize = 200;

/// The built-in catalogue of spul, read once.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::builtin)
}

/// The built-in Markt, read once.
pub fn markt() -> &'static Markt {
    static MARKT: OnceLock<Markt> = OnceLock::new();
    MARKT.get_or_init(Markt::builtin)
}

/// What the actor sends one member's session.
#[derive(Debug, Clone, PartialEq)]
pub enum RoomEvent {
    /// Pass this on to the client.
    Msg(ServerMsg),
    /// The player used a teleport or a deurmat: take them to `room`, onto
    /// item `arrive` if it is given.
    MoveTo { room: RoomId, arrive: Option<u64> },
    /// The player did something that may be one of today's dagopdrachten;
    /// the session checks and pays.
    Opdracht(OpdrachtKind),
}

/// Where the actor sends events for one member.
pub type Outbox = mpsc::Sender<RoomEvent>;

/// Ticks a dice rolls before it shows its number.
const DICE_TICKS: u8 = 2;
/// Ticks a fridge door stays open.
const DOOR_TICKS: u8 = 3;
/// Ticks dat je in de lichtstraal van een teleporter staat voor je gaat.
const TELEPORT_TICKS: u8 = 2;
/// Ticks dat een teleporter oplicht.
const BEAM_TICKS: u8 = 3;
/// The catalogue key of the hometrainer, whose pedals turn while someone
/// sits on it.
const HOMETRAINER: &str = "hometrainer";
/// How long an avatar holds what it took from a fridge.
pub const HOLD_TIME: Duration = Duration::from_secs(60);

/// Timing of Plek actors.
#[derive(Debug, Clone, Copy)]
pub struct RoomTiming {
    /// Time between two simulation steps.
    pub tick: Duration,
    /// How long an empty Plek keeps running before it stops.
    pub idle_timeout: Duration,
    /// How long an avatar stands still, doing nothing, before it falls
    /// asleep.
    pub doze: Duration,
}

impl Default for RoomTiming {
    fn default() -> Self {
        Self {
            tick: Duration::from_millis(500),
            idle_timeout: Duration::from_secs(60),
            doze: Duration::from_secs(120),
        }
    }
}

/// Welke delen van de instellingen van een bot iemand mag veranderen:
/// met een flag uit blijft dat deel zoals het was.
#[derive(Debug, Clone, Copy)]
pub struct BotFlags {
    pub trefwoorden: bool,
    pub ober: bool,
    pub spelleider: bool,
    pub blokjes: bool,
}

/// A request to a Plek actor.
#[derive(Debug)]
pub enum RoomCmd {
    /// Enter the Plek. The actor sends the snapshot to `out` and answers
    /// with the new avatar's id, or with why the player cannot enter.
    Join {
        user: UserInfo,
        appearance: Appearance,
        /// Arrive on this item (a teleport plate) instead of at the door.
        arrive: Option<u64>,
        out: Outbox,
        reply: oneshot::Sender<Result<AvatarId, ErrorCode>>,
    },
    Leave {
        avatar: AvatarId,
    },
    WalkTo {
        avatar: AvatarId,
        pos: TilePos,
    },
    /// `text` has been checked by the session already.
    Chat {
        avatar: AvatarId,
        text: String,
        /// De tekst van voor het woordfilter, als dat er iets uit weghaalde.
        raw: Option<String>,
        mode: ChatMode,
    },
    /// The server muted the player of `avatar` by itself.
    AutoMuted {
        avatar: AvatarId,
        mute: Mute,
    },
    Gesture {
        avatar: AvatarId,
        kind: GestureKind,
    },
    /// `appearance` has been checked by the session already.
    SetAppearance {
        avatar: AvatarId,
        appearance: Appearance,
    },
    PlaceItem {
        avatar: AvatarId,
        def: String,
        pos: TilePos,
        rot: u8,
    },
    /// Put item `id` from the rugzak of `owner` (the avatar's account)
    /// down.
    PlaceOwned {
        avatar: AvatarId,
        owner: UserId,
        id: ItemId,
        pos: TilePos,
        rot: u8,
    },
    MoveItem {
        avatar: AvatarId,
        id: ItemId,
        pos: TilePos,
        rot: u8,
    },
    RotateItem {
        avatar: AvatarId,
        id: ItemId,
    },
    PickupItem {
        avatar: AvatarId,
        id: ItemId,
    },
    /// Pick up all spul in the Plek at once: the owner, or anyone where
    /// everyone builds.
    PickupAll {
        avatar: AvatarId,
    },
    /// New settings from the owner, checked by the session already.
    /// `password_hash` is the hash of a new password, if one came.
    UpdateSettings {
        avatar: AvatarId,
        settings: RoomSettings,
        password_hash: Option<String>,
    },
    /// The owner gives the Plek a floor plan they drew, checked by the
    /// session already.
    SaveLayout {
        avatar: AvatarId,
        layout: RoomLayout,
    },
    /// The owner gives (`give`) or takes building rights.
    SetRights {
        avatar: AvatarId,
        user: UserId,
        name: String,
        give: bool,
    },
    /// The owner puts a player on the guest list (`add`) or takes them off.
    SetGuest {
        avatar: AvatarId,
        user: UserId,
        name: String,
        add: bool,
    },
    /// Use an item: switch it, roll it, or go through it.
    UseItem {
        avatar: AvatarId,
        id: ItemId,
    },
    /// Bewaar de naam en zinnen van een bot; de sessie schoonde ze op.
    BotBewaar {
        avatar: AvatarId,
        item: u64,
        instellingen: pixelplein_protocol::BotInstellingen,
        /// Wat meegaat; wat niet mag, blijft zoals het was.
        mag: BotFlags,
    },
    /// Graveer een tekst op een beker; de sessie schoonde hem op.
    Graveer {
        avatar: AvatarId,
        item: u64,
        tekst: String,
    },
    /// Draw dots on a whiteboard; the session checked them.
    Draw {
        avatar: AvatarId,
        id: ItemId,
        dots: Vec<pixelplein_protocol::tekening::Dot>,
    },
    /// Wipe a whiteboard. `admin`: a beheerder, who may everywhere.
    WipeDrawing {
        avatar: AvatarId,
        id: ItemId,
        admin: bool,
    },
    /// Report the drawing on a whiteboard.
    ReportDrawing {
        avatar: AvatarId,
        id: ItemId,
    },
    /// Point a deurmat at a Plek; the session checked that it exists.
    SetItemTarget {
        avatar: AvatarId,
        id: ItemId,
        target: RoomId,
    },
    /// Start a game of Kleurvlak.
    KleurvlakStart {
        avatar: AvatarId,
    },
    /// Start een spel Stoelendans.
    StoelendansStart {
        avatar: AvatarId,
    },
    /// Start een Quiz.
    QuizStart {
        avatar: AvatarId,
    },
    /// Join or leave the queue for the springplank.
    DiveQueue {
        avatar: AvatarId,
        join: bool,
    },
    /// Jump off the springplank.
    Dive {
        avatar: AvatarId,
        moves: Vec<DiveMove>,
    },
    /// A score for the jump the jury scores now.
    DiveScore {
        avatar: AvatarId,
        score: u8,
    },
    /// Mute, send away or ban a visitor. `admin` says the avatar's player
    /// is a beheerder, who may do this in every Plek.
    Moderate {
        avatar: AvatarId,
        target: AvatarId,
        action: ModAction,
        admin: bool,
    },
    /// The owner lets a banned player in again.
    LiftBan {
        avatar: AvatarId,
        user: UserId,
    },
    /// Report a visitor to the beheerders.
    Report {
        avatar: AvatarId,
        target: AvatarId,
        reason: ReportReason,
    },
    /// A beheerder banned this player from Pixelplein: close their
    /// connection if they are here. Answers with their name.
    SendAway {
        user: UserId,
        reply: oneshot::Sender<Option<String>>,
    },
    /// The Plek was thrown away: send everyone to Het Plein with `why`
    /// and stop.
    Close {
        why: String,
    },
    /// Spul that is gone from the database (its owner left Pixelplein).
    RemoveItems {
        ids: Vec<u64>,
    },
    /// `user`, outside, rings the bell. Answers with the Plek's name, or
    /// why nobody hears it; the answer to the bell goes to `answer`.
    Ring {
        user: UserInfo,
        answer: mpsc::Sender<ServerMsg>,
        reply: oneshot::Sender<Result<String, ErrorCode>>,
    },
    /// A member opens the door for `user`, or not.
    AnswerBell {
        avatar: AvatarId,
        user: UserId,
        open: bool,
    },
    /// `user` no longer waits at the door.
    StopRinging {
        user: UserId,
    },
    /// Someone who may build here invited `user`: the door opens for them
    /// once, until `until`. `reply` says it is done.
    Invite {
        user: UserId,
        until: std::time::Instant,
        reply: oneshot::Sender<()>,
    },
    /// Het dier van `avatar` komt mee de plek in (of in plaats van het
    /// dier dat er al was).
    DierKomt {
        avatar: AvatarId,
        dier: crate::dier::DierRij,
    },
    /// Het dier van `avatar` gaat naar huis.
    DierGaat {
        avatar: AvatarId,
    },
    DierCommando {
        avatar: AvatarId,
        id: u64,
        commando: pixelplein_protocol::Commando,
    },
    /// `avatar` stapt op het eigen paard `id`, of met `None` eraf.
    DierRijden {
        avatar: AvatarId,
        id: Option<u64>,
    },
    DierAaien {
        avatar: AvatarId,
        id: u64,
    },
    /// `avatar` voert het eigen dier `id` met `voer`; met `betalen` gaat
    /// er een portie uit de voerbak.
    DierVoeren {
        avatar: AvatarId,
        id: u64,
        voer: pixelplein_protocol::Voer,
        betalen: bool,
    },
    /// `avatar` laat het eigen dier `id` hier wonen. Het antwoord is de
    /// plek waar het eerst woonde, of `None` als het niet lukte (dan
    /// hoorde `avatar` al waarom).
    DierZetten {
        avatar: AvatarId,
        id: u64,
        reply: oneshot::Sender<Option<Option<RoomId>>>,
    },
    /// Dier `id` woont hier niet meer.
    DierWeg {
        id: u64,
    },
}

/// The Plek actor stopped; look it up in the registry again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomGone;

/// What sessions may read of a Plek without asking its actor.
#[derive(Debug, Default)]
struct Shared {
    users: AtomicU16,
    access: RwLock<Access>,
    /// The owner turned ruilen off here.
    no_trade: AtomicBool,
}

/// A cheap, cloneable way to reach a running Plek actor.
#[derive(Debug, Clone)]
pub struct RoomHandle {
    id: RoomId,
    generation: u64,
    tx: mpsc::Sender<RoomCmd>,
    shared: Arc<Shared>,
}

impl RoomHandle {
    /// Which Plek this is.
    pub fn id(&self) -> RoomId {
        self.id
    }

    /// Visitors right now.
    pub fn users(&self) -> u16 {
        self.shared.users.load(Ordering::Relaxed)
    }

    /// Whether players may ruil here.
    pub fn trade_allowed(&self) -> bool {
        !self.shared.no_trade.load(Ordering::Relaxed)
    }

    /// What it takes for `user` to get through the door.
    pub fn entry(&self, user: UserId) -> Entry {
        self.shared
            .access
            .read()
            .map_or(Entry::Locked, |access| access.entry(user))
    }

    /// Whether `user` may build here, and so open the door for others.
    pub fn may_build(&self, user: UserId) -> bool {
        self.shared
            .access
            .read()
            .is_ok_and(|access| access.may_build(user))
    }

    /// Unique per started actor, so a stopping actor only removes itself
    /// from the registry and never its successor.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the actor has stopped taking commands.
    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }

    pub async fn send(&self, cmd: RoomCmd) -> Result<(), RoomGone> {
        self.tx.send(cmd).await.map_err(|_| RoomGone)
    }

    /// Enters the Plek; see [`RoomCmd::Join`].
    pub async fn join(
        &self,
        user: UserInfo,
        appearance: Appearance,
        arrive: Option<u64>,
        out: Outbox,
    ) -> Result<Result<AvatarId, ErrorCode>, RoomGone> {
        let (reply, answer) = oneshot::channel();
        self.send(RoomCmd::Join {
            user,
            appearance,
            arrive,
            out,
            reply,
        })
        .await?;
        answer.await.map_err(|_| RoomGone)
    }
}

/// A filter of the owner's eigen filterwoorden; none when there are none.
fn own_filter(words: &[String]) -> Option<WordFilter> {
    (!words.is_empty()).then(|| WordFilter::parse(&words.join("\n")))
}

/// Item ids for spul that is not (yet) in the database: far above the ids
/// the database hands out.
const LOCAL_ITEM_IDS: u64 = 1 << 62;

/// Starts the actor for a Plek and returns its handle. A stored Plek keeps
/// its spul in `db`.
pub fn spawn(
    def: RoomDef,
    layout: RoomLayout,
    db: Db,
    timing: RoomTiming,
    generation: u64,
    registry: RoomRegistry,
) -> RoomHandle {
    let (tx, rx) = mpsc::channel(INBOX_CAPACITY);
    let shared = Arc::new(Shared {
        users: AtomicU16::new(0),
        access: RwLock::new(def.access),
        no_trade: AtomicBool::new(def.info.options.no_trade),
    });
    let bad = layout.has_water().then(Bad::default);
    let mut room = Room::new(layout);
    room.set_walk_through(def.info.options.walk_through);
    let word_filter = own_filter(&def.info.options.filter_words);
    let mut actor = RoomActor {
        info: def.info,
        layout_text: def.layout,
        room,
        word_filter,
        members: BTreeMap::new(),
        next_avatar: 1,
        items: BTreeMap::new(),
        next_item: LOCAL_ITEM_IDS,
        shared: shared.clone(),
        store: def.stored.then(|| db.clone()),
        rolling: BTreeMap::new(),
        boards: BTreeMap::new(),
        open_doors: BTreeMap::new(),
        swings: BTreeMap::new(),
        pedalling: BTreeMap::new(),
        dieren: BTreeMap::new(),
        bots: BTreeMap::new(),
        portier: bot::Portier::default(),
        db,
        game: def.game.then(Kleurvlak::default),
        stoelendans: def.stoelendans.then(stoelendans::Spel::default),
        quiz: def.quiz.then(crate::quiz::Quiz::default),
        bad,
        muted: BTreeMap::new(),
        chat_log: VecDeque::new(),
        bells: BTreeMap::new(),
        closing: false,
        registry: registry.clone(),
        automod: registry.automod().clone(),
        flags: registry.flags().clone(),
        doze: timing.doze,
        beaming: BTreeMap::new(),
        beams: BTreeMap::new(),
        rolled_items: BTreeSet::new(),
        rolled_ticks: 0,
        stepped: BTreeSet::new(),
        ballen: BTreeMap::new(),
        doelpunten: BTreeMap::new(),
        glijden: BTreeMap::new(),
        opschriften: BTreeMap::new(),
    };
    for item in def.spul {
        let id = item.id.unwrap_or_else(|| actor.local_id());
        if let Err(err) = actor.put_item(id, &item.def, item.pos, item.rot) {
            tracing::error!(room_id = %actor.info.id, def = item.def, pos = ?item.pos, %err, "beginspul past niet");
            continue;
        }
        if let Some(placed) = actor.items.get_mut(&id) {
            placed.state = item.state;
            placed.target = item.target;
            placed.link = item.link;
        }
    }
    let id = actor.info.id;
    tokio::spawn(actor.run(rx, timing, generation, registry));
    RoomHandle {
        id,
        generation,
        tx,
        shared,
    }
}

struct Member {
    user: UserInfo,
    appearance: Appearance,
    dir: Direction,
    gesture: Option<GestureKind>,
    /// Sitting because it stands on a seat, not because it chose to.
    on_seat: bool,
    /// A teleport plate it walks to, to use on arrival.
    pending_use: Option<u64>,
    /// Asleep: it did nothing for a while, or chose to sleep.
    asleep: bool,
    /// When it last did something: walked, talked, made a gesture.
    active: Instant,
    /// What it took from a fridge, and until when it holds it.
    holding: Option<(Snack, Instant)>,
    out: Outbox,
}

/// What the actor keeps of one placed item besides its place.
#[derive(Debug, Clone, Default)]
struct Placed {
    def: String,
    interaction: Interaction,
    state: u8,
    target: Option<RoomId>,
    /// The fixed pair of a built-in teleport plate.
    link: Option<(RoomId, u64)>,
}

struct RoomActor {
    info: RoomInfo,
    layout_text: String,
    room: Room<AvatarId>,
    members: BTreeMap<AvatarId, Member>,
    next_avatar: u32,
    /// Every placed item, by item id.
    items: BTreeMap<u64, Placed>,
    next_item: u64,
    shared: Arc<Shared>,
    /// Where the spul of a player's Plek is kept.
    store: Option<Db>,
    /// Dice that are rolling, with the ticks they still roll and the
    /// number they showed before.
    rolling: BTreeMap<u64, (u8, u8)>,
    /// Fridges with the door open, with the ticks until it shuts.
    open_doors: BTreeMap<u64, u8>,
    /// Hoops and punching bags that were hit, with the states still to
    /// come, one each tick.
    swings: BTreeMap<u64, VecDeque<u8>>,
    /// Hometrainers someone pedals on.
    pedalling: BTreeMap<u64, u8>,
    /// The drawings on whiteboards, by item id.
    boards: BTreeMap<u64, tekening::Board>,
    /// De huisdieren in de plek, op id.
    dieren: BTreeMap<u64, dier::DierInPlek>,
    /// De bots bij hun laadpalen, op avatar.
    bots: bot::Bots,
    /// Alle plekken, voor bots die de weg wijzen.
    registry: RoomRegistry,
    /// Wie er kwam, voor portier-bots.
    portier: bot::Portier,
    /// For Knopen won in a game.
    db: Db,
    /// The game of the Kleurvlak plek.
    game: Option<Kleurvlak>,
    /// Het spel van de plek van Stoelendans.
    stoelendans: Option<stoelendans::Spel>,
    /// De Quiz van de plek van de Quiz.
    quiz: Option<crate::quiz::Quiz>,
    /// The springplank of a plek with water.
    bad: Option<Bad>,
    /// Players who may not chat here, until when.
    muted: BTreeMap<UserId, Instant>,
    /// The last lines of chat, for reports.
    chat_log: VecDeque<String>,
    /// The owner's eigen filterwoorden.
    word_filter: Option<WordFilter>,
    /// Who rang the bell and waits at the door.
    bells: BTreeMap<UserId, deur::Bell>,
    /// The Plek was thrown away; the actor stops.
    closing: bool,
    /// Automatic mutes, which hold in every Plek.
    automod: Automod,
    /// How long an avatar does nothing before it falls asleep.
    doze: Duration,
    /// Welke functies aan staan.
    flags: crate::flags::Flags,
    /// Wie in een teleporter staat, met de plaat en de ticks tot hij gaat.
    beaming: BTreeMap<AvatarId, (u64, u8)>,
    /// Teleporters die oplichten, met de ticks tot ze doven.
    beams: BTreeMap<u64, u8>,
    /// Spul dat een rolpad verschoof en nog niet is opgeslagen.
    rolled_items: BTreeSet<u64>,
    /// Ticks sinds verschoven spul voor het laatst werd opgeslagen.
    rolled_ticks: u8,
    /// Wie sinds de vorige tick een stap zette: een rolpad laat die staan.
    stepped: BTreeSet<AvatarId>,
    /// Ballen die rollen.
    ballen: BTreeMap<u64, voetbal::Rol>,
    /// Goals per doel, zolang de Plek draait.
    doelpunten: BTreeMap<u64, u32>,
    /// Wie over schaatsijs glijdt, met de richting.
    glijden: BTreeMap<AvatarId, (i16, i16)>,
    /// Opschriften op bekers die al gelezen of gegraveerd zijn.
    opschriften: BTreeMap<u64, pixelplein_protocol::Opschrift>,
}

impl RoomActor {
    async fn run(
        mut self,
        mut rx: mpsc::Receiver<RoomCmd>,
        timing: RoomTiming,
        generation: u64,
        registry: RoomRegistry,
    ) {
        let room_id = self.info.id;
        tracing::info!(%room_id, "plek gestart");
        // Lopen gaat in delen van een tick; de rest van de plek eens per tick.
        let mut ticker = tokio::time::interval(timing.tick / u32::from(WALK_PARTS));
        let mut part: u8 = 0;
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut empty_since = Some(Instant::now());
        self.load_boards().await;
        self.load_dieren().await;

        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(cmd) => {
                        self.handle(cmd).await;
                        if self.closing {
                            break;
                        }
                    }
                    None => break,
                },
                now = ticker.tick() => {
                    if part == 0 {
                        self.tick().await;
                    } else {
                        let stepped = self.walk().await;
                        self.stepped.extend(stepped);
                    }
                    part = (part + 1) % WALK_PARTS;
                    if !self.members.is_empty() {
                        empty_since = None;
                    } else if let Some(since) = empty_since {
                        if now.duration_since(since) >= timing.idle_timeout {
                            break;
                        }
                    } else {
                        empty_since = Some(now);
                    }
                }
            }
        }

        // Stop taking commands first, then leave the registry. A command
        // still in the inbox is dropped with its reply channel, so the
        // sender looks the Plek up again and starts a fresh actor.
        rx.close();
        self.save_boards().await;
        self.save_rolled(true).await;
        registry.remove(room_id, generation);
        tracing::info!(%room_id, "plek gestopt");
    }

    async fn handle(&mut self, cmd: RoomCmd) {
        match cmd {
            RoomCmd::Join {
                user,
                appearance,
                arrive,
                out,
                reply,
            } => {
                let result = self.join(user, appearance, arrive, out);
                // The session may have gone away meanwhile; then the
                // avatar leaves again when its outbox turns out closed.
                let _ = reply.send(result);
            }
            RoomCmd::Leave { avatar } => self.leave(avatar),
            RoomCmd::WalkTo { avatar, pos } => self.walk_to(avatar, pos),
            RoomCmd::Chat {
                avatar,
                text,
                raw,
                mode,
            } => {
                let hoort = matches!(mode, ChatMode::Say | ChatMode::Shout).then(|| text.clone());
                self.chat(avatar, text, raw, mode);
                if let Some(text) = hoort {
                    self.dier_hoort(avatar, &text).await;
                }
            }
            RoomCmd::AutoMuted { avatar, mute } => self.auto_muted(avatar, mute).await,
            RoomCmd::Gesture { avatar, kind } => self.gesture(avatar, kind),
            RoomCmd::SetAppearance { avatar, appearance } => {
                self.set_appearance(avatar, appearance);
            }
            RoomCmd::PlaceItem {
                avatar,
                def,
                pos,
                rot,
            } => self.place_item(avatar, &def, pos, rot).await,
            RoomCmd::PlaceOwned {
                avatar,
                owner,
                id,
                pos,
                rot,
            } => self.place_owned(avatar, owner, id.0, pos, rot).await,
            RoomCmd::MoveItem {
                avatar,
                id,
                pos,
                rot,
            } => self.move_item(avatar, id, Some((pos, rot))).await,
            RoomCmd::RotateItem { avatar, id } => self.move_item(avatar, id, None).await,
            RoomCmd::PickupItem { avatar, id } => self.pickup_item(avatar, id).await,
            RoomCmd::PickupAll { avatar } => self.pickup_all(avatar).await,
            RoomCmd::UpdateSettings {
                avatar,
                settings,
                password_hash,
            } => self.update_settings(avatar, settings, password_hash).await,
            RoomCmd::SaveLayout { avatar, layout } => self.save_layout(avatar, layout).await,
            RoomCmd::SetRights {
                avatar,
                user,
                name,
                give,
            } => self.set_rights(avatar, user, name, give).await,
            RoomCmd::SetGuest {
                avatar,
                user,
                name,
                add,
            } => self.set_guest(avatar, user, name, add).await,
            RoomCmd::UseItem { avatar, id } => self.use_item(avatar, id.0).await,
            RoomCmd::BotBewaar {
                avatar,
                item,
                instellingen,
                mag,
            } => self.bot_bewaar(avatar, item, instellingen, mag).await,
            RoomCmd::Graveer {
                avatar,
                item,
                tekst,
            } => self.graveer(avatar, item, tekst).await,
            RoomCmd::Draw { avatar, id, dots } => self.draw(avatar, id, &dots),
            RoomCmd::WipeDrawing { avatar, id, admin } => {
                self.wipe_drawing(avatar, id, admin).await;
            }
            RoomCmd::ReportDrawing { avatar, id } => self.report_drawing(avatar, id).await,
            RoomCmd::SetItemTarget { avatar, id, target } => {
                self.set_item_target(avatar, id.0, target).await;
            }
            RoomCmd::KleurvlakStart { avatar } => self.start_game(avatar),
            RoomCmd::StoelendansStart { avatar } => self.start_stoelendans(avatar),
            RoomCmd::QuizStart { avatar } => self.start_quiz(avatar),
            RoomCmd::DiveQueue { avatar, join } => self.dive_queue(avatar, join),
            RoomCmd::Dive { avatar, moves } => self.dive(avatar, moves),
            RoomCmd::DiveScore { avatar, score } => self.dive_score(avatar, score),
            RoomCmd::Moderate {
                avatar,
                target,
                action,
                admin,
            } => self.moderate(avatar, target, action, admin).await,
            RoomCmd::LiftBan { avatar, user } => self.lift_ban(avatar, user).await,
            RoomCmd::Report {
                avatar,
                target,
                reason,
            } => self.report(avatar, target, reason).await,
            RoomCmd::SendAway { user, reply } => {
                let _ = reply.send(self.send_away(user));
            }
            RoomCmd::Close { why } => self.close(&why),
            RoomCmd::RemoveItems { ids } => self.remove_items(&ids),
            RoomCmd::Ring {
                user,
                answer,
                reply,
            } => {
                let _ = reply.send(self.ring(user, answer));
            }
            RoomCmd::AnswerBell { avatar, user, open } => self.answer_bell(avatar, user, open),
            RoomCmd::StopRinging { user } => self.stop_ringing(user),
            RoomCmd::Invite { user, until, reply } => {
                self.change_access(|access| access.invite(user, until));
                let _ = reply.send(());
            }
            RoomCmd::DierKomt { avatar, dier } => self.dier_komt(avatar, dier),
            RoomCmd::DierGaat { avatar } => self.dier_gaat(avatar),
            RoomCmd::DierCommando {
                avatar,
                id,
                commando,
            } => self.dier_commando(avatar, id, commando).await,
            RoomCmd::DierAaien { avatar, id } => self.dier_aaien(avatar, id),
            RoomCmd::DierRijden { avatar, id } => self.dier_rijden(avatar, id),
            RoomCmd::DierVoeren {
                avatar,
                id,
                voer,
                betalen,
            } => self.dier_voeren(avatar, id, voer, betalen).await,
            RoomCmd::DierZetten { avatar, id, reply } => {
                let _ = reply.send(self.dier_zetten(avatar, id).await);
            }
            RoomCmd::DierWeg { id } => self.dier_weg(id),
        }
    }

    fn local_id(&mut self) -> u64 {
        let id = self.next_item;
        self.next_item += 1;
        id
    }

    fn access(&self) -> Access {
        self.shared
            .access
            .read()
            .map(|a| a.clone())
            .unwrap_or_default()
    }

    fn change_access(&self, change: impl FnOnce(&mut Access)) {
        if let Ok(mut access) = self.shared.access.write() {
            change(&mut access);
        }
    }

    /// The Plek as `user` sees it.
    fn info_for(&self, user: UserId) -> RoomInfo {
        let access = self.access();
        let is_owner = access.is_owner(user);
        let mut info = RoomInfo {
            may_build: access.may_build(user),
            is_owner,
            may_moderate: self.may_moderate(&access, user),
            ..self.info.clone()
        };
        if !is_owner {
            info.options.filter_words.clear();
        }
        info
    }

    /// Whether `user` may mute, send away and ban here: the owner, or a
    /// builder when the owner allows that.
    fn may_moderate(&self, access: &Access, user: UserId) -> bool {
        access.is_owner(user)
            || (self.info.options.builders_moderate && access.rights.contains_key(&user))
    }

    fn owner_of(&self, avatar: AvatarId) -> bool {
        self.members
            .get(&avatar)
            .is_some_and(|m| self.access().is_owner(m.user.id))
    }

    /// Puts a new item `id` down.
    fn put_item(&mut self, id: u64, def: &str, pos: TilePos, rot: u8) -> Result<(), PlaceError> {
        let def = catalogue().get(def).ok_or(PlaceError::Unknown)?;
        self.room.place_item(id, def.shape(), pos, rot)?;
        self.items.insert(
            id,
            Placed {
                def: def.key.clone(),
                interaction: def.interaction,
                ..Placed::default()
            },
        );
        Ok(())
    }

    fn item_state(&self, id: u64) -> Option<ItemState> {
        let item = self.room.furniture().get(id)?;
        let placed = self.items.get(&id)?;
        Some(ItemState {
            id: ItemId(id),
            def: placed.def.clone(),
            pos: item.pos,
            z: item.z,
            rot: item.rot,
            state: placed.state,
            target: placed.target,
        })
    }

    /// Whether `avatar` may change the spul here; tells them if not.
    fn may_build(&mut self, avatar: AvatarId) -> bool {
        let Some(member) = self.members.get(&avatar) else {
            return false;
        };
        if !self.access().may_build(member.user.id) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::DezePlekGeenSpul.tekst().to_owned(),
            );
            return false;
        }
        true
    }

    /// Whether another item fits; tells `avatar` if not.
    fn has_room_for_more(&mut self, avatar: AvatarId) -> bool {
        if self.items.len() >= MAX_ITEMS {
            self.send_error(
                avatar,
                ErrorCode::BadPlacement,
                tekst!(MeerDanSpullenPlek, MAX_ITEMS),
            );
            return false;
        }
        true
    }

    /// New spul from the catalogue, where everyone may build (the
    /// Proefplek). Players' Plekken take spul from the rugzak instead.
    async fn place_item(&mut self, avatar: AvatarId, def: &str, pos: TilePos, rot: u8) {
        if !self.may_build(avatar) {
            return;
        }
        if self.store.is_some() {
            self.send_error(
                avatar,
                ErrorCode::NotForSale,
                Tekst::KoopSpulMarktZet.tekst().to_owned(),
            );
            return;
        }
        if !self.has_room_for_more(avatar) {
            return;
        }
        if catalogue().get(def).is_some_and(|d| !d.for_everyone()) {
            self.placement_error(avatar, PlaceError::Unknown);
            return;
        }
        let id = self.local_id();
        if let Err(err) = self.put_item(id, def, pos, rot) {
            self.placement_error(avatar, err);
            return;
        }
        if let Some(item) = self.item_state(id) {
            self.broadcast(&ServerMsg::ItemPlaced { item });
        }
    }

    /// Spul from the rugzak of `owner`, in a player's Plek.
    async fn place_owned(
        &mut self,
        avatar: AvatarId,
        owner: UserId,
        id: u64,
        pos: TilePos,
        rot: u8,
    ) {
        if !self.may_build(avatar) {
            return;
        }
        let Some(db) = self.store.clone() else {
            self.send_error(
                avatar,
                ErrorCode::NotForSale,
                Tekst::HierZetSpulRugzak.tekst().to_owned(),
            );
            return;
        };
        if !self.has_room_for_more(avatar) {
            return;
        }
        let def = match db.rugzak_item(id, owner).await {
            Ok(Some(def)) => def,
            Ok(None) => {
                self.send_error(
                    avatar,
                    ErrorCode::NotForSale,
                    Tekst::ZitRugzak.tekst().to_owned(),
                );
                return;
            }
            Err(err) => {
                tracing::error!(room_id = %self.info.id, %err, "rugzak opzoeken mislukt");
                return;
            }
        };
        if self.items.contains_key(&id) {
            return;
        }
        if let Err(err) = self.put_item(id, &def, pos, rot) {
            self.placement_error(avatar, err);
            return;
        }
        let Some(item) = self.item_state(id) else {
            return;
        };
        match db
            .place_owned(id, owner, self.info.id, item.pos, item.z, item.rot)
            .await
        {
            Ok(true) => {}
            outcome => {
                if let Err(err) = outcome {
                    tracing::error!(room_id = %self.info.id, %err, "spul opslaan mislukt");
                }
                let _ = self.room.remove_item(id);
                self.items.remove(&id);
                self.send_error(
                    avatar,
                    ErrorCode::NotForSale,
                    Tekst::ZitMeerRugzak.tekst().to_owned(),
                );
                return;
            }
        }
        self.opdracht(avatar, OpdrachtKind::Inrichten);
        self.load_board(id).await;
        if self.items.get(&id).map(|p| p.interaction) == Some(Interaction::Teleport)
            && let Err(err) = db.pair_teleport(id, owner, &def).await
        {
            tracing::error!(room_id = %self.info.id, %err, "teleport koppelen mislukt");
        }
        self.broadcast(&ServerMsg::ItemPlaced { item });
    }

    /// Moves an item, or turns it a quarter in place when `to` is `None`.
    async fn move_item(&mut self, avatar: AvatarId, id: ItemId, to: Option<(TilePos, u8)>) {
        if !self.may_build(avatar) {
            return;
        }
        let Some(item) = self.room.furniture().get(id.0).copied() else {
            self.placement_error(avatar, PlaceError::Unknown);
            return;
        };
        let (pos, rot) = to.unwrap_or((item.pos, (item.rot + 2) % 8));
        match self.room.move_item(id.0, pos, rot) {
            Ok(_) => {
                if let Some(item) = self.item_state(id.0) {
                    if let Some(db) = &self.store
                        && let Err(err) = db.move_item(id.0, item.pos, item.z, item.rot).await
                    {
                        tracing::error!(room_id = %self.info.id, %err, "spul opslaan mislukt");
                    }
                    self.broadcast(&ServerMsg::ItemMoved { item });
                }
                self.update_seated();
            }
            Err(err) => self.placement_error(avatar, err),
        }
    }

    async fn pickup_item(&mut self, avatar: AvatarId, id: ItemId) {
        if !self.may_build(avatar) {
            return;
        }
        if let Err(err) = self.take_item(id).await {
            self.placement_error(avatar, err);
        }
    }

    /// Picks up every item in the Plek, the top of each stack first. Only
    /// the owner may (those with building rights pick up one by one), or
    /// anyone where everyone builds.
    async fn pickup_all(&mut self, avatar: AvatarId) {
        let Some(member) = self.members.get(&avatar) else {
            return;
        };
        let access = self.access();
        if !access.is_owner(member.user.id) && !access.everyone_builds {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::AllesOppakkenEigenaar.tekst().to_owned(),
            );
            return;
        }
        let mut items: Vec<(u64, i16)> = self
            .room
            .furniture()
            .iter()
            .map(|(id, item)| (id, item.z))
            .collect();
        items.sort_by_key(|&(id, z)| (std::cmp::Reverse(z), id));
        for (id, _) in items {
            if let Err(err) = self.take_item(ItemId(id)).await {
                tracing::warn!(room_id = %self.info.id, id, ?err, "alles oppakken: item bleef staan");
            }
        }
    }

    /// Vergeet alles wat de plek over item `id` bijhield; het is al uit
    /// het rooster gehaald.
    async fn forget_item(&mut self, id: u64) {
        self.items.remove(&id);
        self.beams.remove(&id);
        self.ballen.remove(&id);
        self.doelpunten.remove(&id);
        self.opschriften.remove(&id);
        self.rolling.remove(&id);
        self.swings.remove(&id);
        self.pedalling.remove(&id);
        self.put_away_board(id).await;
        for member in self.members.values_mut() {
            if member.pending_use == Some(id) {
                member.pending_use = None;
            }
        }
    }

    /// Een paspop met kleding: wie hem kocht, trekt de kleding aan. De
    /// paspop is dan weg en het stuk zit in de kledingkast; de client zet
    /// het daarna zelf aan.
    async fn wear(&mut self, avatar: AvatarId, id: u64) {
        let Some(user) = self.members.get(&avatar).map(|m| m.user.id) else {
            return;
        };
        let Some(db) = self.store.clone() else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::AlleenEigenKledingAan.tekst().to_owned(),
            );
            return;
        };
        match db.trek_aan(id, user, Some(self.info.id)).await {
            Ok(Some(stuk)) => {
                if let Err(err) = self.room.remove_item(id) {
                    tracing::error!(room_id = %self.info.id, id, ?err, "paspop bleef staan");
                }
                self.forget_item(id).await;
                self.broadcast(&ServerMsg::ItemRemoved { id: ItemId(id) });
                self.send_to(avatar, ServerMsg::KledingErbij { stuk, item: None });
                self.update_seated();
            }
            Ok(None) => self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::AlleenEigenKledingAan.tekst().to_owned(),
            ),
            Err(err) => {
                tracing::error!(room_id = %self.info.id, %err, "aantrekken mislukt");
            }
        }
    }

    /// Takes item `id` out of the Plek, back to its owner's rugzak.
    async fn take_item(&mut self, id: ItemId) -> Result<(), PlaceError> {
        match self.room.remove_item(id.0) {
            Ok(_) => {
                self.forget_item(id.0).await;
                let mut back = None;
                if let Some(db) = &self.store {
                    match db.pick_up(id.0).await {
                        Ok(owner) => back = owner,
                        Err(err) => {
                            tracing::error!(room_id = %self.info.id, %err, "spul opslaan mislukt");
                        }
                    }
                }
                self.broadcast(&ServerMsg::ItemRemoved { id });
                // Back in its owner's rugzak; tell them if they are here.
                if let Some((owner, def)) = back {
                    let here: Vec<AvatarId> = self
                        .members
                        .iter()
                        .filter(|(_, m)| m.user.id == owner)
                        .map(|(&a, _)| a)
                        .collect();
                    for avatar in here {
                        self.send_to(
                            avatar,
                            ServerMsg::RugzakAdded {
                                item: RugzakItem {
                                    id,
                                    def: def.clone(),
                                },
                            },
                        );
                    }
                }
                self.update_seated();
            }
            Err(err) => return Err(err),
        }
        Ok(())
    }

    fn placement_error(&mut self, avatar: AvatarId, err: PlaceError) {
        let text = pixelplein_protocol::place_error_text(err);
        self.send_error(avatar, ErrorCode::BadPlacement, text.to_owned());
    }

    /// Starts sitting for avatars that stand still on a seat, and ends it
    /// for those whose seat went away.
    fn update_seated(&mut self) {
        let mut changes = Vec::new();
        for (&id, member) in &mut self.members {
            let seat = self
                .room
                .avatar(id)
                .filter(|a| !a.is_walking())
                .and_then(|a| self.room.floor().seat(a.pos()).copied());
            match seat {
                Some(seat) => {
                    let dir = Direction::from_rotation(seat.rot);
                    if member.gesture != Some(GestureKind::Sit) || member.dir != dir {
                        member.gesture = Some(GestureKind::Sit);
                        member.dir = dir;
                        member.asleep = false;
                        changes.push((id, Some(GestureKind::Sit)));
                    }
                    member.on_seat = true;
                }
                None if member.on_seat => {
                    member.on_seat = false;
                    if member.gesture == Some(GestureKind::Sit) {
                        member.gesture = None;
                        member.asleep = false;
                        changes.push((id, None));
                    }
                }
                None => {}
            }
        }
        for (id, kind) in changes {
            self.broadcast(&ServerMsg::AvatarGesture { id, kind });
            if kind == Some(GestureKind::Sit) {
                self.bots_regel(|als| matches!(als, BotAls::Zitten), Some(id));
            }
        }
    }

    fn join(
        &mut self,
        user: UserInfo,
        appearance: Appearance,
        arrive: Option<u64>,
        out: Outbox,
    ) -> Result<AvatarId, ErrorCode> {
        if self.members.len() >= usize::from(self.info.max_users) {
            return Err(ErrorCode::RoomFull);
        }
        let id = AvatarId(self.next_avatar);
        self.next_avatar = self.next_avatar.wrapping_add(1).max(1);
        if self.room.add_avatar(id).is_err() {
            return Err(ErrorCode::Internal);
        }
        if let Some(plate) = arrive.and_then(|item| self.room.furniture().get(item)) {
            // Something may stand on the plate now; then the door it is.
            let _ = self.room.place_avatar(id, plate.pos);
        }
        if let Some(plate) = arrive {
            self.beam(plate);
        }
        self.members.insert(
            id,
            Member {
                user,
                appearance: Appearance {
                    swim: false,
                    ..appearance
                },
                dir: Direction::default(),
                gesture: None,
                on_seat: false,
                pending_use: None,
                asleep: false,
                active: Instant::now(),
                holding: None,
                out,
            },
        );

        let user_id = self.members.get(&id).map(|m| m.user.id).unwrap_or_default();
        self.send_snapshot(id);
        if let Some(game) = &self.game {
            let (state, tiles) = (game.state(), game.tiles());
            self.send_to(id, ServerMsg::Kleurvlak { game: state });
            if !tiles.is_empty() {
                self.send_to(id, ServerMsg::TilesColoured { tiles });
            }
        }
        self.stoelendans_on_join(id);
        self.quiz_on_join(id);
        if let Some(bad) = &self.bad {
            let plank = bad.state();
            self.send_to(id, ServerMsg::Springplank { plank });
        }
        if let Some(avatar) = self.avatar_state(id) {
            self.broadcast_except(id, &ServerMsg::AvatarJoined { avatar });
        }
        self.bells_on_join(id, user_id);
        if let Some(name) = self.members.get(&id).map(|m| m.user.name.clone()) {
            self.bots_groeten(user_id, &name);
            self.bots_regel(|als| matches!(als, BotAls::Binnen), Some(id));
        }
        let (db, room) = (self.db.clone(), self.info.id);
        tokio::spawn(async move {
            db.log_event(crate::inzicht::EVENT_BEZOEK, Some(user_id), Some(room), "")
                .await;
        });
        self.count_users();
        tracing::debug!(room_id = %self.info.id, avatar = %id, "binnengekomen");
        Ok(id)
    }

    /// Sends member `id` the whole Plek as it is now, and its owner who
    /// may build and who is banned.
    fn send_snapshot(&mut self, id: AvatarId) {
        let Some(user_id) = self.members.get(&id).map(|m| m.user.id) else {
            return;
        };
        let mut avatars: Vec<AvatarState> = self
            .members
            .keys()
            .filter_map(|&a| self.avatar_state(a))
            .collect();
        avatars.extend(self.bot_states());
        let snapshot = ServerMsg::RoomSnapshot {
            room: self.info_for(user_id),
            layout: self.layout_text.clone(),
            avatars,
            items: self
                .items
                .keys()
                .filter_map(|&i| self.item_state(i))
                .collect(),
        };
        self.send_to(id, snapshot);
        self.send_boards(id);
        self.send_dieren(id);
        let holders: Vec<(AvatarId, Snack)> = self
            .members
            .iter()
            .filter_map(|(&a, m)| Some((a, m.holding?.0)))
            .collect();
        for (avatar, snack) in holders {
            self.send_to(
                id,
                ServerMsg::AvatarHolds {
                    id: avatar,
                    snack: Some(snack),
                },
            );
        }
        if self.access().is_owner(user_id) {
            let names = self.rights_names();
            self.send_to(id, ServerMsg::RoomRights { names });
            let names = self.guest_names();
            self.send_to(id, ServerMsg::RoomGuests { names });
            let names = self.ban_names();
            self.send_to(id, ServerMsg::RoomBans { names });
        }
    }

    fn leave(&mut self, id: AvatarId) {
        self.beaming.remove(&id);
        self.glijden.remove(&id);
        if self.members.remove(&id).is_none() {
            return;
        }
        self.dier_gaat(id);
        self.room.remove_avatar(id);
        if self.bad.as_mut().is_some_and(|bad| bad.gone(id)) {
            self.send_plank();
        }
        self.count_users();
        self.broadcast(&ServerMsg::AvatarLeft { id });
        self.check_bells();
        if self.members.is_empty() {
            self.bots_regel(|als| matches!(als, BotAls::Leeg), None);
        }
        tracing::debug!(room_id = %self.info.id, avatar = %id, "vertrokken");
    }

    fn walk_to(&mut self, id: AvatarId, pos: TilePos) {
        if !self.members.contains_key(&id) {
            return;
        }
        if self.bad.as_ref().is_some_and(|bad| bad.is_busy(id)) {
            // On the springplank: the only way down is jumping.
            return;
        }
        if self.glijdt(id) {
            // Op het ijs stuur je niet: eerst uitglijden.
            return;
        }
        let swims = self.room.avatar(id).is_some_and(|a| a.swims());
        if self.room.layout().is_water(pos) && !swims {
            self.send_error(
                id,
                ErrorCode::BadTile,
                Tekst::EerstZwemkleding.tekst().to_owned(),
            );
            return;
        }
        if self.stoelendans_blocks(id, pos) {
            return;
        }
        self.wake(id);
        if !self.room.layout().is_tile(pos) || self.room.walk_to(id, pos).is_err() {
            self.send_error(
                id,
                ErrorCode::BadTile,
                Tekst::DaarNaartoeLopen.tekst().to_owned(),
            );
            return;
        }
        // Walking ends sitting or dancing, and changes the plan.
        let ended = self.members.get_mut(&id).is_some_and(|m| {
            m.on_seat = false;
            m.pending_use = None;
            m.gesture.take().is_some()
        });
        if ended {
            self.broadcast(&ServerMsg::AvatarGesture { id, kind: None });
        }
    }

    fn count_users(&self) {
        let users = u16::try_from(self.members.len()).unwrap_or(u16::MAX);
        self.shared.users.store(users, Ordering::Relaxed);
    }

    fn rights_names(&self) -> Vec<String> {
        self.access().rights.into_values().collect()
    }

    fn guest_names(&self) -> Vec<String> {
        self.access().guests.into_values().collect()
    }

    /// Tells every member how the Plek looks to them now.
    fn send_room_updates(&mut self, only: Option<UserId>) {
        let updates: Vec<(AvatarId, RoomInfo)> = self
            .members
            .iter()
            .filter(|(_, m)| only.is_none_or(|u| m.user.id == u))
            .map(|(&id, m)| (id, self.info_for(m.user.id)))
            .collect();
        for (id, room) in updates {
            self.send_to(id, ServerMsg::RoomUpdated { room });
        }
    }

    async fn update_settings(
        &mut self,
        avatar: AvatarId,
        settings: RoomSettings,
        password_hash: Option<String>,
    ) {
        if !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::AlleenEigenaarDezePlek.tekst().to_owned(),
            );
            return;
        }
        // Met de flag uit blijven behang, vloer en uitzicht zoals ze zijn.
        let ander_patroon = (settings.wall_pattern, settings.floor_pattern, settings.view)
            != (
                self.info.wall_pattern,
                self.info.floor_pattern,
                self.info.view,
            );
        if ander_patroon
            && !self
                .flags
                .voor_iedereen(pixelplein_protocol::Flag::Patronen)
        {
            self.send_error(
                avatar,
                ErrorCode::FeatureOff,
                tekst!(
                    FunctieStaatUit,
                    functie = pixelplein_protocol::Flag::Patronen.naam()
                ),
            );
            return;
        }
        let has_password = password_hash.is_some() || self.access().password_hash.is_some();
        if settings.door == DoorMode::Password && !has_password {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                Tekst::KiesWachtwoordDeur.tekst().to_owned(),
            );
            return;
        }
        let Some(db) = self.store.clone() else {
            return;
        };
        if let Err(err) = db
            .save_room_settings(self.info.id, &settings, password_hash.as_deref())
            .await
        {
            tracing::error!(room_id = %self.info.id, %err, "instellingen opslaan mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                Tekst::InstellingenKondenBewaardWorden.tekst().to_owned(),
            );
            return;
        }
        self.info.name = settings.name;
        self.info.description = settings.description;
        self.info.door = settings.door;
        self.info.max_users = settings.max_users;
        self.info.wall = settings.wall;
        self.info.floor = settings.floor;
        self.info.wall_pattern = settings.wall_pattern;
        self.info.floor_pattern = settings.floor_pattern;
        self.info.view = settings.view;
        self.word_filter = own_filter(&settings.options.filter_words);
        self.room.set_walk_through(settings.options.walk_through);
        self.shared
            .no_trade
            .store(settings.options.no_trade, Ordering::Relaxed);
        self.info.options = settings.options;
        self.change_access(|access| {
            access.door = settings.door;
            if let Some(hash) = password_hash {
                access.password_hash = Some(hash);
            }
        });
        self.send_room_updates(None);
    }

    /// Puts the Plek on a new floor plan: spul that no longer fits goes
    /// back into its owner's rugzak, whoever stood on a tile that is gone
    /// goes to the door, and everyone gets the Plek anew.
    async fn save_layout(&mut self, avatar: AvatarId, layout: RoomLayout) {
        let Some(db) = self.store.clone().filter(|_| self.owner_of(avatar)) else {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::AlleenEigenaarTekent.tekst().to_owned(),
            );
            return;
        };
        let text = layout.to_text();
        let (room, removed) = self.room.with_layout(layout);
        let old = self.room.furniture();
        let heights: Vec<(u64, i16)> = room
            .furniture()
            .iter()
            .filter(|&(id, item)| old.get(id).is_some_and(|o| o.z != item.z))
            .map(|(id, item)| (id, item.z))
            .collect();
        let back = match db
            .save_room_layout(self.info.id, &text, &removed, &heights)
            .await
        {
            Ok(back) => back,
            Err(err) => {
                tracing::error!(room_id = %self.info.id, %err, "plattegrond opslaan mislukt");
                self.send_error(
                    avatar,
                    ErrorCode::Internal,
                    Tekst::PlattegrondNietBewaard.tekst().to_owned(),
                );
                return;
            }
        };
        self.room = room;
        self.layout_text = text;
        for id in &removed {
            self.items.remove(id);
            self.rolling.remove(id);
            self.put_away_board(*id).await;
        }
        for member in self.members.values_mut() {
            member.pending_use = None;
        }
        self.update_seated();
        let ids: Vec<AvatarId> = self.members.keys().copied().collect();
        for &id in &ids {
            self.send_snapshot(id);
        }
        // Spul back in a rugzak: tell its owner if they are here.
        for (owner, item) in back {
            let here: Vec<AvatarId> = self
                .members
                .iter()
                .filter(|(_, m)| m.user.id == owner)
                .map(|(&a, _)| a)
                .collect();
            for id in here {
                self.send_to(id, ServerMsg::RugzakAdded { item: item.clone() });
            }
        }
        for id in ids {
            let text = if id != avatar {
                Tekst::PlattegrondVeranderd.tekst().to_owned()
            } else if removed.is_empty() {
                Tekst::PlattegrondBewaard.tekst().to_owned()
            } else {
                tekst!(PlattegrondBewaardSpulTerug, n = removed.len())
            };
            self.send_to(id, ServerMsg::Notice { text });
        }
        tracing::info!(room_id = %self.info.id, removed = removed.len(), "plattegrond bewaard");
    }

    async fn set_rights(&mut self, avatar: AvatarId, user: UserId, name: String, give: bool) {
        if !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::AlleenEigenaarGeeftRechten.tekst().to_owned(),
            );
            return;
        }
        if self.access().is_owner(user) {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                Tekst::HebtZelfAlAlle.tekst().to_owned(),
            );
            return;
        }
        let Some(db) = self.store.clone() else {
            return;
        };
        let saved = if give {
            db.give_rights(self.info.id, user).await
        } else {
            db.take_rights(self.info.id, user).await
        };
        if let Err(err) = saved {
            tracing::error!(room_id = %self.info.id, %err, "rechten opslaan mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                Tekst::RechtenKondenBewaardWorden.tekst().to_owned(),
            );
            return;
        }
        self.change_access(|access| {
            if give {
                access.rights.insert(user, name);
            } else {
                access.rights.remove(&user);
            }
        });
        let names = self.rights_names();
        self.send_to(avatar, ServerMsg::RoomRights { names });
        self.send_room_updates(Some(user));
    }

    async fn set_guest(&mut self, avatar: AvatarId, user: UserId, name: String, add: bool) {
        if !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::AlleenEigenaarKiestGasten.tekst().to_owned(),
            );
            return;
        }
        let access = self.access();
        if access.is_owner(user) {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                Tekst::JijMagAltijdBinnen.tekst().to_owned(),
            );
            return;
        }
        if add && !access.guests.contains_key(&user) && access.guests.len() >= MAX_ROOM_GUESTS {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                tekst!(GastenlijstVol, MAX_ROOM_GUESTS),
            );
            return;
        }
        let Some(db) = self.store.clone() else {
            return;
        };
        let saved = if add {
            db.add_guest(self.info.id, user).await
        } else {
            db.remove_guest(self.info.id, user).await
        };
        if let Err(err) = saved {
            tracing::error!(room_id = %self.info.id, %err, "gastenlijst opslaan mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                Tekst::GastenlijstKonNietBewaard.tekst().to_owned(),
            );
            return;
        }
        self.change_access(|access| {
            if add {
                access.guests.insert(user, name);
            } else {
                access.guests.remove(&user);
            }
        });
        let names = self.guest_names();
        self.send_to(avatar, ServerMsg::RoomGuests { names });
    }

    fn chat(&mut self, from: AvatarId, text: String, raw: Option<String>, mode: ChatMode) {
        let Some(user) = self.members.get(&from).map(|m| m.user.id) else {
            return;
        };
        if let Some(minutes) = self.muted_minutes(user) {
            self.send_error(from, ErrorCode::Muted, tekst!(BentGedemptDezePlek, minutes));
            return;
        }
        if let ChatMode::Whisper { target } = mode
            && !self.members.contains_key(&target)
        {
            self.send_error(
                from,
                ErrorCode::BadTarget,
                Tekst::SpelerDezePlek.tekst().to_owned(),
            );
            return;
        }
        if self.info.options.quiet && !self.access().may_build(user) {
            self.send_error(
                from,
                ErrorCode::Muted,
                Tekst::StilInDezePlek.tekst().to_owned(),
            );
            return;
        }
        let text = match &self.word_filter {
            Some(filter) => filter.censor(&text),
            None => text,
        };
        self.remember_chat(from, &text, mode);
        self.keep_chat(from, &text, raw, mode);
        self.wake(from);
        if self.has_company() {
            self.opdracht(from, OpdrachtKind::Praat);
        }
        if matches!(mode, ChatMode::Say | ChatMode::Shout) {
            self.bots_horen(from, &text, mode);
        }
        let msg = ServerMsg::ChatMessage { from, text, mode };
        match mode {
            ChatMode::Say | ChatMode::Shout | ChatMode::Think | ChatMode::Announce => {
                self.broadcast(&msg);
            }
            ChatMode::Whisper { target } => {
                self.send_to(from, msg.clone());
                if target != from {
                    self.send_to(target, msg);
                }
            }
        }
    }

    fn set_appearance(&mut self, id: AvatarId, appearance: Appearance) {
        let Some(member) = self.members.get_mut(&id) else {
            return;
        };
        // Swimwear comes from the kleedhokje, not from the editor.
        let appearance = Appearance {
            swim: member.appearance.swim,
            ..appearance
        };
        if member.appearance == appearance {
            return;
        }
        member.appearance = appearance;
        self.broadcast(&ServerMsg::AvatarAppearance { id, appearance });
        self.wake(id);
    }

    fn gesture(&mut self, id: AvatarId, kind: GestureKind) {
        let Some(member) = self.members.get_mut(&id) else {
            return;
        };
        member.active = Instant::now();
        if kind == GestureKind::Sleep {
            if member.asleep {
                return;
            }
            // Sleeping stops walking and dancing, but not sitting.
            let _ = self.room.stop(id);
            if member.gesture == Some(GestureKind::Dance) {
                member.gesture = None;
            }
            member.asleep = true;
        } else {
            // Anything else wakes up. A brief gesture (waving, jumping, a
            // face) is over at once; it does not replace sitting or dancing.
            member.asleep = false;
            if kind.is_lasting() {
                let _ = self.room.stop(id);
                member.gesture = Some(kind);
            }
        }
        self.broadcast(&ServerMsg::AvatarGesture {
            id,
            kind: Some(kind),
        });
        if kind == GestureKind::Wave {
            self.bots_zien_zwaaien(id);
        }
        if self.has_company() {
            match kind {
                GestureKind::Wave => self.opdracht(id, OpdrachtKind::Zwaai),
                GestureKind::Dance => self.opdracht(id, OpdrachtKind::Dans),
                _ => {}
            }
        }
    }

    /// `id` did something: it is awake now, and everyone sees it wake up.
    fn wake(&mut self, id: AvatarId) {
        let Some(member) = self.members.get_mut(&id) else {
            return;
        };
        member.active = Instant::now();
        if !member.asleep {
            return;
        }
        member.asleep = false;
        let kind = member.gesture;
        self.broadcast(&ServerMsg::AvatarGesture { id, kind });
    }

    /// Avatars that stood still too long without doing anything fall
    /// asleep. Dancing keeps them awake.
    fn doze(&mut self) {
        let now = Instant::now();
        let jumping: BTreeSet<AvatarId> = self
            .members
            .keys()
            .copied()
            .filter(|&id| self.on_trampoline(id))
            .collect();
        let mut sleepers = Vec::new();
        for (&id, member) in &mut self.members {
            let idle = now.saturating_duration_since(member.active) >= self.doze;
            let walking = self.room.avatar(id).is_some_and(|a| a.is_walking());
            // Op een trampoline spring je, en wie springt valt niet in slaap.
            let busy =
                walking || jumping.contains(&id) || member.gesture == Some(GestureKind::Dance);
            if idle && !member.asleep && !busy {
                member.asleep = true;
                sleepers.push(id);
            }
        }
        for id in sleepers {
            self.broadcast(&ServerMsg::AvatarGesture {
                id,
                kind: Some(GestureKind::Sleep),
            });
        }
    }

    /// Whether `id` stands on a trampoline, where it jumps by itself.
    fn on_trampoline(&self, id: AvatarId) -> bool {
        let Some(pos) = self.room.avatar(id).map(|a| a.pos()) else {
            return false;
        };
        self.room
            .furniture()
            .top_at(pos, None)
            .and_then(|(item, _)| self.items.get(&item))
            .is_some_and(|p| split_colour(&p.def).0 == TRAMPOLINE)
    }

    async fn tick(&mut self) {
        let started = std::time::Instant::now();
        self.tick_inner().await;
        crate::inzicht::record_tick(started.elapsed());
    }

    async fn tick_inner(&mut self) {
        self.save_boards().await;
        self.roll_dice().await;
        self.shut_doors().await;
        self.swing().await;
        self.pedal().await;
        self.finish_snacks();
        let mut stepped = std::mem::take(&mut self.stepped);
        stepped.extend(self.walk().await);
        if self.flags.voor_iedereen(pixelplein_protocol::Flag::Rolpad) {
            self.roll(&stepped).await;
        }
        self.ballen_tick();
        self.glij_tick().await;
        self.save_rolled(false).await;
        self.beam_tick().await;
        self.dieren_tick();
        self.bots_tick().await;
        self.play().await;
        self.play_stoelendans().await;
        self.play_quiz().await;
        self.springplank();
        self.doze();
    }

    /// One part of a tick of walking: moves everyone whose last step is
    /// done one step further; returns who stepped.
    async fn walk(&mut self) -> BTreeSet<AvatarId> {
        let steps = self.room.walk_part();
        if steps.is_empty() {
            return BTreeSet::new();
        }
        let stepped = steps.iter().map(|s| s.id).collect();
        let arrived: Vec<AvatarId> = steps
            .iter()
            .map(|s| s.id)
            .filter(|&id| self.room.avatar(id).is_some_and(|a| !a.is_walking()))
            .collect();
        let moves = steps
            .iter()
            .map(|step| {
                let dir = direction(step);
                if let Some(member) = self.members.get_mut(&step.id) {
                    member.dir = dir;
                } else if let Some(bot) = self.bots.get_mut(&step.id) {
                    bot.dir = dir;
                }
                AvatarStep {
                    id: step.id,
                    pos: step.to,
                    z: step.z,
                    dir,
                    rolled: false,
                }
            })
            .collect();
        self.broadcast(&ServerMsg::AvatarMoves { moves });
        self.trap_ballen(&steps);
        self.op_ijs(&steps);
        self.turn_gates();
        if !arrived.is_empty() {
            for &id in &arrived {
                if let Some(pos) = self
                    .room
                    .avatar(id)
                    .map(|a| a.pos())
                    .filter(|_| self.members.contains_key(&id))
                {
                    self.bots_regel(
                        |als| matches!(als, BotAls::Tegel { tegel } if *tegel == pos),
                        Some(id),
                    );
                }
            }
            self.update_seated();
            for id in arrived {
                self.arrive(id).await;
            }
        }
        stepped
    }

    /// Opens the arms of every one-way gate someone stands in (state 1)
    /// and shuts them again behind them (0). Only for the eye: walking
    /// through is decided by the room, so this is not saved.
    fn turn_gates(&mut self) {
        let mut changed = Vec::new();
        for (id, item) in self.room.furniture().iter() {
            if !item.shape.one_way {
                continue;
            }
            let taken = self.room.avatars().any(|(_, a)| item.covers(a.pos()));
            if let Some(placed) = self.items.get_mut(&id)
                && placed.state != u8::from(taken)
            {
                placed.state = u8::from(taken);
                changed.push((id, placed.state));
            }
        }
        for (id, state) in changed {
            self.broadcast(&ServerMsg::ItemChanged {
                id: ItemId(id),
                state,
            });
        }
    }

    /// One tick of the game of Kleurvlak: colour tiles, tell the scores,
    /// and reward the winners when it ends.
    async fn play(&mut self) {
        let Some(game) = self.game.as_mut() else {
            return;
        };
        let present: Vec<(AvatarId, TilePos)> = self
            .members
            .keys()
            .filter_map(|&id| self.room.avatar(id).map(|a| (id, a.pos())))
            .collect();
        let layout = self.room.layout();
        let tick = game.tick(&present, |pos| layout.is_tile(pos) && pos != layout.door());
        let state = tick.state.then(|| game.state());
        if !tick.coloured.is_empty() {
            self.broadcast(&ServerMsg::TilesColoured {
                tiles: tick.coloured,
            });
        }
        if let Some(game) = state {
            self.broadcast(&ServerMsg::Kleurvlak { game });
        }
        for avatar in tick.played {
            self.opdracht(avatar, OpdrachtKind::Kleurvlak);
        }
        for avatar in tick.winners.unwrap_or_default() {
            let Some(user) = self.members.get(&avatar).map(|m| m.user.id) else {
                continue;
            };
            let day = crate::knopen::today();
            match self
                .db
                .reward(user, REWARD, "kleurvlak", day, REWARDS_PER_DAY)
                .await
            {
                Ok(Some(knopen)) => self.send_to(avatar, ServerMsg::Wallet { knopen, bonus: 0 }),
                Ok(None) => self.send_to(
                    avatar,
                    ServerMsg::Notice {
                        text: tekst!(KleurvlakGenoegVandaag, most = REWARDS_PER_DAY),
                    },
                ),
                Err(err) => tracing::error!(%err, %user, "beloning mislukt"),
            }
        }
    }

    fn start_game(&mut self, avatar: AvatarId) {
        let players = self.members.len();
        let Some(game) = self.game.as_mut() else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::HierGeenSpel.tekst().to_owned(),
            );
            return;
        };
        match game.start(players) {
            Ok(()) => {
                let game = game.state();
                self.broadcast(&ServerMsg::Kleurvlak { game });
            }
            Err(why) => self.send_error(avatar, ErrorCode::CannotUse, why.to_owned()),
        }
    }

    /// Shuts fridges that were open long enough.
    async fn shut_doors(&mut self) {
        let mut done = Vec::new();
        for (&id, ticks) in &mut self.open_doors {
            *ticks = ticks.saturating_sub(1);
            if *ticks == 0 {
                done.push(id);
            }
        }
        for id in done {
            self.open_doors.remove(&id);
            if self.items.contains_key(&id) {
                self.set_state(id, 0).await;
            }
        }
    }

    /// Hoops and punching bags that were hit move on to their next state.
    async fn swing(&mut self) {
        let mut next = Vec::new();
        self.swings.retain(|&id, states| match states.pop_front() {
            Some(state) => {
                next.push((id, state));
                true
            }
            None => false,
        });
        for (id, state) in next {
            if state == 0 {
                self.set_state(id, state).await;
            } else {
                self.show_state(id, state);
            }
        }
    }

    /// Hometrainers turn their pedals while someone sits on them, and stop
    /// when they get up.
    async fn pedal(&mut self) {
        let seated: Vec<u64> = self
            .members
            .iter()
            .filter(|(_, m)| m.on_seat)
            .filter_map(|(&id, _)| self.room.avatar(id).map(|a| a.pos()))
            .filter_map(|pos| self.room.floor().seat(pos).map(|_| pos))
            .filter_map(|pos| {
                self.items
                    .iter()
                    .filter(|(_, p)| split_colour(&p.def).0 == HOMETRAINER)
                    .map(|(&id, _)| id)
                    .find(|&id| {
                        self.room
                            .furniture()
                            .get(id)
                            .is_some_and(|item| item.covers(pos))
                    })
            })
            .collect();
        let stopped: Vec<u64> = self
            .pedalling
            .keys()
            .copied()
            .filter(|id| !seated.contains(id))
            .collect();
        for id in stopped {
            self.pedalling.remove(&id);
            if self.items.contains_key(&id) {
                self.set_state(id, 0).await;
            }
        }
        for id in seated {
            let state = match self.pedalling.get(&id) {
                Some(1) => 2,
                _ => 1,
            };
            self.pedalling.insert(id, state);
            self.show_state(id, state);
        }
    }

    /// Snacks held long enough are eaten up.
    fn finish_snacks(&mut self) {
        let now = Instant::now();
        let mut done = Vec::new();
        for (&id, member) in &mut self.members {
            if member.holding.is_some_and(|(_, until)| until <= now) {
                member.holding = None;
                done.push(id);
            }
        }
        for id in done {
            self.broadcast(&ServerMsg::AvatarHolds { id, snack: None });
        }
    }

    /// Lets dice that rolled long enough show a number.
    async fn roll_dice(&mut self) {
        let mut done = Vec::new();
        for (&id, (ticks, before)) in &mut self.rolling {
            *ticks = ticks.saturating_sub(1);
            if *ticks == 0 {
                done.push((id, *before));
            }
        }
        for (id, before) in done {
            self.rolling.remove(&id);
            self.set_state(id, roll_die_except(before)).await;
        }
    }

    /// An avatar stopped walking: a teleport plate it meant to use, or a
    /// deurmat it stepped on, takes it away.
    async fn arrive(&mut self, avatar: AvatarId) {
        if !self.members.contains_key(&avatar) {
            // Een bot gaat niet door deurmatten of teleporters.
            return;
        }
        let Some(pos) = self.room.avatar(avatar).map(|a| a.pos()) else {
            return;
        };
        let pending = self
            .members
            .get_mut(&avatar)
            .and_then(|m| m.pending_use.take());
        if let Some(plate) = pending
            && self
                .items
                .get(&plate)
                .is_some_and(|p| p.interaction == Interaction::Teleport)
            && self.stands_on(avatar, plate)
        {
            self.teleport(avatar, plate).await;
            return;
        }
        if let Some(target) = pending
            && self.next_to(avatar, target)
        {
            self.use_here(avatar, target).await;
            return;
        }
        let on = self
            .room
            .furniture()
            .top_at(pos, None)
            .and_then(|(id, _)| self.items.get(&id))
            .map(|p| p.interaction);
        if on == Some(Interaction::Kleedhokje) {
            self.change_clothes(avatar);
            return;
        }
        // Erop lopen is genoeg: niet nog eens dubbelklikken.
        if on == Some(Interaction::Teleport)
            && let Some((plate, _)) = self.room.furniture().top_at(pos, None)
        {
            self.teleport(avatar, plate).await;
            return;
        }
        let mat = self
            .room
            .furniture()
            .top_at(pos, None)
            .map(|(id, _)| id)
            .and_then(|id| self.items.get(&id).map(|p| (id, p)))
            .filter(|(_, p)| p.interaction == Interaction::Doormat)
            .and_then(|(_, p)| p.target);
        if let Some(room) = mat
            && room != self.info.id
        {
            self.depart(avatar, room, None);
        }
    }

    /// Whether the avatar stands still where it can use the item: on a
    /// tile beside it, or on the item itself when you stand or sit on it,
    /// or under it when it hangs on the wall.
    fn next_to(&self, avatar: AvatarId, id: u64) -> bool {
        let Some(pos) = self
            .room
            .avatar(avatar)
            .filter(|a| !a.is_walking())
            .map(|a| a.pos())
        else {
            return false;
        };
        self.room.furniture().get(id).is_some_and(|item| {
            if item.covers(pos) {
                return item.shape.wall || item.shape.sittable || item.shape.walkable;
            }
            item.tiles().iter().any(|t| t.is_adjacent(pos))
        })
    }

    /// Using spul that you work by hand (a lamp, a fridge, a jukebox):
    /// whoever stands beside it uses it at once; anyone else walks up to it
    /// first and uses it on arrival (see [`Self::arrive`]). The server
    /// decides this, so a client cannot switch a lamp across the room.
    async fn walk_up(&mut self, avatar: AvatarId, id: u64) {
        if self.next_to(avatar, id) {
            self.use_here(avatar, id).await;
            return;
        }
        let Some(spot) = self.spot_next_to(avatar, id) else {
            self.send_error(
                avatar,
                ErrorCode::BadTile,
                Tekst::DaarNaartoeLopen.tekst().to_owned(),
            );
            return;
        };
        self.walk_to(avatar, spot);
        if self
            .room
            .avatar(avatar)
            .is_some_and(|a| a.goal() == Some(spot))
            && let Some(member) = self.members.get_mut(&avatar)
        {
            member.pending_use = Some(id);
        }
    }

    /// The avatar stands beside item `id`: it turns to it and uses it.
    async fn use_here(&mut self, avatar: AvatarId, id: u64) {
        let Some(placed) = self.items.get(&id) else {
            return;
        };
        let (interaction, state) = (placed.interaction, placed.state);
        match interaction {
            Interaction::Throw | Interaction::Punch => {
                self.hit(avatar, id).await;
                return;
            }
            Interaction::Toggle
            | Interaction::Cycle(_)
            | Interaction::Play(_)
            | Interaction::Fridge
            | Interaction::IceCart
            | Interaction::Dice => {}
            _ => return,
        }
        self.turn_to(avatar, id);
        match interaction {
            Interaction::Fridge | Interaction::IceCart => {
                let before = self
                    .members
                    .get(&avatar)
                    .and_then(|m| m.holding.map(|(s, _)| s));
                let snack = pick_snack(before, interaction.treats());
                if let Some(member) = self.members.get_mut(&avatar) {
                    member.holding = Some((snack, Instant::now() + HOLD_TIME));
                }
                self.broadcast(&ServerMsg::AvatarHolds {
                    id: avatar,
                    snack: Some(snack),
                });
                if self.open_doors.insert(id, DOOR_TICKS).is_none() {
                    self.set_state(id, 1).await;
                }
            }
            Interaction::Dice => {
                if self.rolling.contains_key(&id) {
                    return;
                }
                self.rolling.insert(id, (DICE_TICKS, state));
                self.set_state(id, DICE_ROLLING).await;
            }
            _ => {
                let state = interaction.next_state(state);
                self.set_state(id, state).await;
            }
        }
    }

    /// The avatar turns to face item `id`, if it stands beside it (not on
    /// it), and everyone sees it turn.
    fn turn_to(&mut self, avatar: AvatarId, id: u64) {
        let (Some((pos, z)), Some(item)) = (
            self.room.avatar(avatar).map(|a| (a.pos(), a.z())),
            self.room.furniture().get(id).copied(),
        ) else {
            return;
        };
        if item.covers(pos) {
            return;
        }
        let target = item
            .tiles()
            .into_iter()
            .min_by_key(|t| {
                (i32::from(t.x) - i32::from(pos.x)).abs()
                    + (i32::from(t.y) - i32::from(pos.y)).abs()
            })
            .unwrap_or(item.pos);
        let dir = facing(pos, target);
        if let Some(member) = self.members.get_mut(&avatar) {
            if member.dir == dir {
                return;
            }
            member.dir = dir;
        }
        self.broadcast(&ServerMsg::AvatarMoves {
            moves: vec![AvatarStep {
                id: avatar,
                pos,
                z,
                dir,
                rolled: false,
            }],
        });
    }

    /// The free tile beside the item that the avatar reaches in the fewest
    /// steps.
    fn spot_next_to(&mut self, avatar: AvatarId, id: u64) -> Option<TilePos> {
        let item = *self.room.furniture().get(id)?;
        let tiles = item.tiles();
        let mut spots: Vec<TilePos> = tiles
            .iter()
            .flat_map(|t| {
                (-1..=1).flat_map(move |dx| (-1..=1).filter_map(move |dy| t.offset(dx, dy)))
            })
            .filter(|t| !item.covers(*t) && self.room.layout().is_tile(*t))
            .collect();
        if item.shape.wall {
            // Under spul on the wall is right in front of it.
            spots.extend(tiles.iter().copied());
        }
        let front = front_tiles(&item);
        spots.sort_by_key(|t| (t.y, t.x));
        spots.dedup();
        let taken: Vec<TilePos> = self
            .room
            .avatars()
            .filter(|&(other, _)| other != avatar)
            .map(|(_, a)| a.goal().unwrap_or(a.pos()))
            .collect();
        let best = spots
            .into_iter()
            .filter(|t| !taken.contains(t) && !self.room.layout().is_water(*t))
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|t| self.room.walk_to(avatar, t).ok().map(|steps| (steps, t)))
            // Right in front of it if that can, else the nearest side.
            .min_by_key(|&(steps, t)| (!front.contains(&t), steps))
            .map(|(_, t)| t);
        // The probes planned routes; the real walk plans its own.
        let _ = self.room.stop(avatar);
        best
    }

    /// The avatar beside a hoop or punching bag turns to it and throws or
    /// punches, and the ball flies or the bag swings.
    async fn hit(&mut self, avatar: AvatarId, id: u64) {
        let Some(interaction) = self.items.get(&id).map(|p| p.interaction) else {
            return;
        };
        let (kind, states): (GestureKind, &[u8]) = match interaction {
            Interaction::Throw => (GestureKind::Throw, &[1, 2, 3, 0]),
            Interaction::Punch => (GestureKind::Punch, &[1, 2, 1, 0]),
            _ => return,
        };
        if self.swings.contains_key(&id) {
            // Still flying or swinging: wait for it.
            return;
        }
        self.turn_to(avatar, id);
        self.gesture(avatar, kind);
        let mut states: VecDeque<u8> = states.iter().copied().collect();
        if let Some(first) = states.pop_front() {
            self.show_state(id, first);
        }
        self.swings.insert(id, states);
    }

    /// Whether the avatar stands still on the item.
    fn stands_on(&self, avatar: AvatarId, id: u64) -> bool {
        let Some(avatar) = self.room.avatar(avatar).filter(|a| !a.is_walking()) else {
            return false;
        };
        self.room
            .furniture()
            .get(id)
            .is_some_and(|item| item.covers(avatar.pos()))
    }

    /// Tells the session to take its player to another Plek.
    fn depart(&mut self, avatar: AvatarId, room: RoomId, arrive: Option<u64>) {
        let sent = self
            .members
            .get(&avatar)
            .is_some_and(|m| m.out.try_send(RoomEvent::MoveTo { room, arrive }).is_ok());
        if !sent {
            self.drop_members(vec![avatar]);
        }
    }

    /// Sends an avatar that stands on a teleport plate to its pair.
    /// Stapt `avatar` in teleporter `plate`: de plaat licht op en na
    /// [`TELEPORT_TICKS`] ticks gaat hij (zie [`RoomActor::beam_tick`]).
    /// Wie intussen wegloopt, blijft.
    async fn teleport(&mut self, avatar: AvatarId, plate: u64) {
        if self.beaming.contains_key(&avatar) {
            return;
        }
        self.beaming.insert(avatar, (plate, TELEPORT_TICKS));
        self.beam(plate);
    }

    /// Laat teleporter `plate` even oplichten (staat 1), alleen om te
    /// zien: dat wordt niet bewaard.
    fn beam(&mut self, plate: u64) {
        if self
            .items
            .get(&plate)
            .is_some_and(|p| p.interaction == Interaction::Teleport)
        {
            self.show_state(plate, 1);
            self.beams.insert(plate, BEAM_TICKS);
        }
    }

    /// Eén tick van teleporteren: wie lang genoeg in de lichtstraal stond
    /// gaat, en platen die lang genoeg oplichtten doven.
    async fn beam_tick(&mut self) {
        let mut klaar = Vec::new();
        for (&avatar, (plate, ticks)) in &mut self.beaming {
            *ticks = ticks.saturating_sub(1);
            if *ticks == 0 {
                klaar.push((avatar, *plate));
            }
        }
        for (avatar, plate) in klaar {
            self.beaming.remove(&avatar);
            // Nog op de plaat (of erin), niet weggelopen.
            if self.stands_on(avatar, plate)
                && !self.room.avatar(avatar).is_some_and(|a| a.is_walking())
            {
                self.teleport_now(avatar, plate).await;
            }
        }
        let mut uit = Vec::new();
        for (&plate, ticks) in &mut self.beams {
            *ticks = ticks.saturating_sub(1);
            if *ticks == 0 {
                uit.push(plate);
            }
        }
        for plate in uit {
            self.beams.remove(&plate);
            self.show_state(plate, 0);
        }
    }

    async fn teleport_now(&mut self, avatar: AvatarId, plate: u64) {
        let link = self.items.get(&plate).and_then(|p| p.link);
        let pair = match (link, &self.store) {
            (Some(link), _) => Some(link),
            (None, Some(db)) => match db.teleport_target(plate).await {
                Ok(pair) => pair,
                Err(err) => {
                    tracing::error!(room_id = %self.info.id, %err, "teleport opzoeken mislukt");
                    None
                }
            },
            (None, None) => None,
        };
        let Some((room, item)) = pair else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::DezeTeleportplaatHeeftGeen.tekst().to_owned(),
            );
            return;
        };
        if room != self.info.id {
            self.depart(avatar, room, Some(item));
            return;
        }
        // Both plates stand here: hop over without leaving.
        let Some(to) = self.room.furniture().get(item).map(|i| i.pos) else {
            return;
        };
        if self.room.place_avatar(avatar, to).is_err() {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::AnderePlaatBezet.tekst().to_owned(),
            );
            return;
        }
        self.broadcast(&ServerMsg::AvatarLeft { id: avatar });
        if let Some(state) = self.avatar_state(avatar) {
            self.broadcast(&ServerMsg::AvatarJoined { avatar: state });
        }
        self.beam(item);
    }

    /// Changes what an item shows, keeps it and tells everyone.
    /// Shows a passing state of an item (a ball in flight, a pedal turned)
    /// without saving it: the item ends in a state that is saved.
    fn show_state(&mut self, id: u64, state: u8) {
        let Some(placed) = self.items.get_mut(&id) else {
            return;
        };
        placed.state = state;
        self.broadcast(&ServerMsg::ItemChanged {
            id: ItemId(id),
            state,
        });
    }

    async fn set_state(&mut self, id: u64, state: u8) {
        let Some(placed) = self.items.get_mut(&id) else {
            return;
        };
        placed.state = state;
        if let Some(db) = &self.store
            && state != DICE_ROLLING
            && let Err(err) = db.set_item_state(id, state).await
        {
            tracing::error!(room_id = %self.info.id, %err, "stand van spul opslaan mislukt");
        }
        self.broadcast(&ServerMsg::ItemChanged {
            id: ItemId(id),
            state,
        });
    }

    async fn use_item(&mut self, avatar: AvatarId, id: u64) {
        if !self.members.contains_key(&avatar) {
            return;
        }
        let Some(placed) = self.items.get(&id) else {
            self.placement_error(avatar, PlaceError::Unknown);
            return;
        };
        if self.is_stoelendans_jukebox(id) {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::StoelendansJukebox.tekst().to_owned(),
            );
            return;
        }
        match placed.interaction {
            Interaction::None => self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::DitSpulNietsDoen.tekst().to_owned(),
            ),
            Interaction::Draw => self.open_board(avatar, id),
            Interaction::Bot => self.bot_openen(avatar, id),
            Interaction::Beker => self.beker_openen(avatar, id).await,
            Interaction::Aantrekken => self.wear(avatar, id).await,
            Interaction::Toggle
            | Interaction::Cycle(_)
            | Interaction::Play(_)
            | Interaction::Fridge
            | Interaction::IceCart
            | Interaction::Dice
            | Interaction::Throw
            | Interaction::Punch => self.walk_up(avatar, id).await,
            Interaction::Springplank => self.dive_queue(avatar, true),
            Interaction::Teleport
            | Interaction::Doormat
            | Interaction::Kleedhokje
            | Interaction::Rolpad
            | Interaction::Bal
            | Interaction::Ijs => {
                let teleport = placed.interaction == Interaction::Teleport;
                if teleport && self.stands_on(avatar, id) {
                    self.teleport(avatar, id).await;
                    return;
                }
                let Some(pos) = self.room.furniture().get(id).map(|i| i.pos) else {
                    return;
                };
                if self.room.avatar(avatar).is_some_and(|a| a.pos() == pos) {
                    // Already on the mat: as if stepping on it.
                    self.arrive(avatar).await;
                    return;
                }
                self.walk_to(avatar, pos);
                if teleport
                    && self
                        .room
                        .avatar(avatar)
                        .is_some_and(|a| a.goal() == Some(pos))
                    && let Some(member) = self.members.get_mut(&avatar)
                {
                    member.pending_use = Some(id);
                }
            }
        }
    }

    async fn set_item_target(&mut self, avatar: AvatarId, id: u64, target: RoomId) {
        if !self.may_build(avatar) {
            return;
        }
        let Some(placed) = self.items.get(&id) else {
            self.placement_error(avatar, PlaceError::Unknown);
            return;
        };
        if placed.interaction != Interaction::Doormat {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::AlleenDeurmatPlekWijzen.tekst().to_owned(),
            );
            return;
        }
        if target == self.info.id {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                Tekst::KiesAnderePlekDan.tekst().to_owned(),
            );
            return;
        }
        if let Some(db) = &self.store
            && let Err(err) = db.set_item_target(id, target).await
        {
            tracing::error!(room_id = %self.info.id, %err, "bestemming opslaan mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                Tekst::BestemmingKonBewaardWorden.tekst().to_owned(),
            );
            return;
        }
        if let Some(placed) = self.items.get_mut(&id) {
            placed.target = Some(target);
        }
        if let Some(item) = self.item_state(id) {
            self.broadcast(&ServerMsg::ItemMoved { item });
        }
    }

    /// Tells everyone how the springplank stands.
    fn send_plank(&mut self) {
        if let Some(bad) = &self.bad {
            let plank = bad.state();
            self.broadcast(&ServerMsg::Springplank { plank });
        }
    }

    /// The springplank of this plek: its id, tile and rotation.
    fn plank_item(&self) -> Option<(u64, TilePos, u8)> {
        let (&id, _) = self
            .items
            .iter()
            .find(|(_, p)| p.interaction == Interaction::Springplank)?;
        let item = self.room.furniture().get(id)?;
        Some((id, item.pos, item.rot))
    }

    /// An avatar stepped into a kleedhokje: it comes out in swimwear, or
    /// dressed again.
    fn change_clothes(&mut self, avatar: AvatarId) {
        if self.bad.is_none() {
            return;
        }
        let Some(member) = self.members.get_mut(&avatar) else {
            return;
        };
        let swim = !member.appearance.swim;
        member.appearance.swim = swim;
        let appearance = member.appearance;
        let _ = self.room.set_swims(avatar, swim);
        self.broadcast(&ServerMsg::AvatarAppearance {
            id: avatar,
            appearance,
        });
        let text = if swim {
            Tekst::ZwemkledingAan
        } else {
            Tekst::WeerAangekleed
        };
        self.send_to(
            avatar,
            ServerMsg::Notice {
                text: text.tekst().to_owned(),
            },
        );
        if !swim && self.bad.as_mut().is_some_and(|bad| bad.leave(avatar)) {
            self.send_plank();
        }
    }

    fn dive_queue(&mut self, avatar: AvatarId, join: bool) {
        if !self.members.contains_key(&avatar) {
            return;
        }
        if self.bad.is_none() || self.plank_item().is_none() {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::HierGeenSpel.tekst().to_owned(),
            );
            return;
        }
        let swims = self.room.avatar(avatar).is_some_and(|a| a.swims());
        let Some(bad) = self.bad.as_mut() else {
            return;
        };
        let result = if !join {
            bad.leave(avatar);
            Ok(())
        } else if !swims {
            Err(Tekst::EerstZwemkleding.tekst().to_owned())
        } else {
            bad.join(avatar)
        };
        match result {
            Ok(()) => self.send_plank(),
            Err(why) => self.send_error(avatar, ErrorCode::CannotUse, why),
        }
    }

    fn dive(&mut self, avatar: AvatarId, moves: Vec<DiveMove>) {
        let Some(bad) = self.bad.as_mut() else {
            return;
        };
        match bad.dive(avatar, moves) {
            Ok(()) => {
                self.opdracht(avatar, OpdrachtKind::Duik);
                self.dived(avatar);
            }
            Err(why) => self.send_error(avatar, ErrorCode::CannotUse, why),
        }
    }

    fn dive_score(&mut self, avatar: AvatarId, score: u8) {
        if !self.members.contains_key(&avatar) {
            return;
        }
        let Some(bad) = self.bad.as_mut() else {
            return;
        };
        match bad.score(avatar, score) {
            Ok(()) => self.broadcast(&ServerMsg::ScoreCard { avatar, score }),
            Err(why) => self.send_error(avatar, ErrorCode::CannotUse, why),
        }
    }

    /// Tells everyone that `avatar` jumps, with the moves it chose.
    fn dived(&mut self, avatar: AvatarId) {
        let Some(moves) = self.bad.as_ref().and_then(|bad| bad.flying(avatar)) else {
            return;
        };
        let Some((plank, pos, rot)) = self.plank_item() else {
            return;
        };
        let to = landing(pos, rot).unwrap_or(pos);
        self.broadcast(&ServerMsg::Dived {
            avatar,
            plank: ItemId(plank),
            moves,
            to,
        });
        self.send_plank();
    }

    /// One tick of the springplank: call the next one up, jump for who
    /// waited too long, land.
    fn springplank(&mut self) {
        let members = &self.members;
        let Some(bad) = self.bad.as_mut() else {
            return;
        };
        let tick = bad.tick(|a| members.get(&a).map(|m| m.user.name.clone()));
        if let Some(avatar) = tick.on_plank {
            self.onto_plank(avatar);
        }
        if let Some((avatar, _)) = tick.jumped {
            self.dived(avatar);
        }
        if tick.changed {
            self.send_plank();
        }
    }

    /// `avatar` is up: it stands on the plank. In the room it already
    /// waits in the water where it will land, so nobody takes that spot;
    /// clients draw it on the plank until it jumps.
    fn onto_plank(&mut self, avatar: AvatarId) {
        let Some((_, pos, rot)) = self.plank_item() else {
            return;
        };
        let to = landing(pos, rot).unwrap_or(pos);
        if self.room.place_avatar(avatar, to).is_err() {
            return;
        }
        let ended = self.members.get_mut(&avatar).is_some_and(|m| {
            m.on_seat = false;
            m.pending_use = None;
            m.gesture.take().is_some()
        });
        if ended {
            self.broadcast(&ServerMsg::AvatarGesture {
                id: avatar,
                kind: None,
            });
        }
        self.broadcast(&ServerMsg::AvatarLeft { id: avatar });
        if let Some(state) = self.avatar_state(avatar) {
            self.broadcast(&ServerMsg::AvatarJoined { avatar: state });
        }
    }

    fn avatar_state(&self, id: AvatarId) -> Option<AvatarState> {
        let Some(member) = self.members.get(&id) else {
            return self.bot_state(id);
        };
        let avatar = self.room.avatar(id)?;
        Some(AvatarState {
            id,
            user: member.user.id,
            name: member.user.name.clone(),
            pos: avatar.pos(),
            z: avatar.z(),
            dir: member.dir,
            gesture: member.gesture,
            asleep: member.asleep,
            appearance: member.appearance,
            bot: None,
        })
    }

    fn send_error(&mut self, id: AvatarId, code: ErrorCode, message: String) {
        self.send_to(id, ServerMsg::Error { code, message });
    }

    fn send_to(&mut self, id: AvatarId, msg: ServerMsg) {
        let delivered = self
            .members
            .get(&id)
            .is_some_and(|m| m.out.try_send(RoomEvent::Msg(msg)).is_ok());
        if !delivered {
            self.drop_members(vec![id]);
        }
    }

    /// Tells the session of `id` that it did `kind`, for the dagopdrachten.
    /// Not worth dropping anyone for when their outbox is full.
    fn opdracht(&self, id: AvatarId, kind: OpdrachtKind) {
        if let Some(member) = self.members.get(&id) {
            let _ = member.out.try_send(RoomEvent::Opdracht(kind));
        }
    }

    /// Someone else is in the plek too.
    fn has_company(&self) -> bool {
        self.members.len() > 1
    }

    fn broadcast(&mut self, msg: &ServerMsg) {
        self.broadcast_filtered(msg, None);
    }

    fn broadcast_except(&mut self, except: AvatarId, msg: &ServerMsg) {
        self.broadcast_filtered(msg, Some(except));
    }

    fn broadcast_filtered(&mut self, msg: &ServerMsg, except: Option<AvatarId>) {
        let failed: Vec<AvatarId> = self
            .members
            .iter()
            .filter(|(id, _)| Some(**id) != except)
            .filter(|(_, m)| m.out.try_send(RoomEvent::Msg(msg.clone())).is_err())
            .map(|(&id, _)| id)
            .collect();
        self.drop_members(failed);
    }

    /// Removes members whose outbox is closed (the session ended) or full
    /// (the client cannot keep up). Dropping the outbox tells a still
    /// running session that it is out of the Plek.
    fn drop_members(&mut self, ids: Vec<AvatarId>) {
        for id in ids {
            if self.members.contains_key(&id) {
                tracing::debug!(room_id = %self.info.id, avatar = %id, "verbinding kan niet bijhouden");
                self.leave(id);
            }
        }
    }
}

/// A number from 1 to 6.
/// Something from `choices`, never what the avatar held already if there
/// is anything else.
fn pick_snack(before: Option<Snack>, choices: &[Snack]) -> Snack {
    if let [only] = choices {
        return *only;
    }
    let mut byte = [0u8; 1];
    for _ in 0..16 {
        if getrandom::fill(&mut byte).is_err() {
            break;
        }
        let snack = choices[usize::from(byte[0]) % choices.len()];
        if Some(snack) != before {
            return snack;
        }
    }
    // The next one along, without randomness.
    let i = before.and_then(|b| choices.iter().position(|&s| s == b));
    choices[i.map_or(0, |i| (i + 1) % choices.len())]
}

/// A number from 1 to 6, never `before`: every throw shows another number.
fn roll_die_except(before: u8) -> u8 {
    loop {
        let n = roll_die();
        if n != before {
            return n;
        }
    }
}

fn roll_die() -> u8 {
    let mut byte = [0u8; 1];
    loop {
        if getrandom::fill(&mut byte).is_err() {
            return 1;
        }
        // 252 is the largest multiple of 6 below 256: no number is likelier.
        if byte[0] < 252 {
            return byte[0] % 6 + 1;
        }
    }
}

/// The direction an avatar faces after a step, in screen terms: `x` grows
/// to the bottom right, `y` to the bottom left.
pub fn direction<K>(step: &Step<K>) -> Direction {
    facing(step.from, step.to)
}

/// The direction from tile `from` towards tile `to`.
/// The tiles right in front of an item: the side it faces (rotation 0
/// faces `y + 1`, 2 `x - 1`, 4 `y - 1`, 6 `x + 1`, like a seat), or for spul
/// on the wall the tiles under it.
pub fn front_tiles(item: &pixelplein_world::Item) -> Vec<TilePos> {
    let tiles = item.tiles();
    if item.shape.wall {
        return tiles;
    }
    let (dx, dy) = match item.rot {
        2 => (-1, 0),
        4 => (0, -1),
        6 => (1, 0),
        _ => (0, 1),
    };
    tiles
        .iter()
        .filter_map(|t| t.offset(dx, dy))
        .filter(|t| !item.covers(*t))
        .collect()
}

pub fn facing(from: TilePos, to: TilePos) -> Direction {
    let dx = (to.x - from.x).signum();
    let dy = (to.y - from.y).signum();
    match (dx, dy) {
        (1, 1) => Direction::South,
        (1, 0) => Direction::SouthEast,
        (1, -1) => Direction::East,
        (0, -1) => Direction::NorthEast,
        (-1, -1) => Direction::North,
        (-1, 0) => Direction::NorthWest,
        (-1, 1) => Direction::West,
        (0, 1) => Direction::SouthWest,
        _ => Direction::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_world::tile_to_screen;

    #[test]
    fn directions_match_the_screen() {
        // Check every neighbour against where it ends up on screen.
        let from = TilePos::new(5, 5);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if (dx, dy) == (0, 0) {
                    continue;
                }
                let to = TilePos::new(5 + dx, 5 + dy);
                let step = Step {
                    id: 0,
                    from,
                    to,
                    z: 0,
                };
                let a = tile_to_screen(from, 0);
                let b = tile_to_screen(to, 0);
                let sign = |v: f32| (v > 0.0) as i32 - (v < 0.0) as i32;
                let expected = match (sign(b.x - a.x), sign(b.y - a.y)) {
                    (0, 1) => Direction::South,
                    (1, 1) => Direction::SouthEast,
                    (1, 0) => Direction::East,
                    (1, -1) => Direction::NorthEast,
                    (0, -1) => Direction::North,
                    (-1, -1) => Direction::NorthWest,
                    (-1, 0) => Direction::West,
                    (-1, 1) => Direction::SouthWest,
                    other => panic!("unexpected {other:?}"),
                };
                assert_eq!(direction(&step), expected, "step {dx},{dy}");
            }
        }
    }
}
