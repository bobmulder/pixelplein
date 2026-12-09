//! Online mode: the client talks to the server over a WebSocket (design
//! 3.7, `NetPlugin`).
//!
//! The work is split in two plugins:
//!
//! - [`NetLogicPlugin`] turns [`ServerMsg`]s ([`Incoming`]) into the plek on
//!   screen and turns clicks and chat into [`ClientMsg`]s ([`Outgoing`]). It
//!   has no socket, so tests can feed it messages directly.
//! - [`NetPlugin`] adds the socket ([`ewebsock`], natively and in the
//!   browser): it connects, says hello, sends and receives, and reconnects
//!   after a growing pause when the connection drops.
//!
//! Only players with an account come in: without a session token the
//! client does not connect at all, and the account form asks to log in.

use bevy::prelude::*;
use ewebsock::{Options, WsEvent, WsMessage, WsReceiver, WsSender};
use pixelplein_protocol::{
    ActieveFlags, AvatarId, ChatMode, ClientMsg, ErrorCode, Flag, FlagStand, ItemId, PLEIN_ID,
    PROTOCOL_VERSION, RoomId, ServerMsg, UserInfo, decode, encode,
};
use pixelplein_world::RoomLayout;

use crate::avatar::{AvatarName, AvatarView};
use crate::chat::{ChatInput, whisper_parts, whisper_start};
use crate::input::TileClicked;
use crate::melding::Melding;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarGone, AvatarHeld, AvatarRestyled, AvatarStepped,
    BuildRequest, ChatSaid, ChatTyped, CurrentRoom, GestureChosen, LookChosen, MyKnopen, MyLook,
    MyRugzak, PlekDetails, RoomChosen, RoomSpul, StatusLine,
};
use pixelplein_tekst::{Tekst, tekst};

/// Seconds to wait before the first reconnect; it doubles up to
/// [`MAX_RETRY_SECONDS`].
pub const FIRST_RETRY_SECONDS: f32 = 1.0;
/// Longest wait between two reconnects.
pub const MAX_RETRY_SECONDS: f32 = 10.0;

/// Where to connect and with which account.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct NetConfig {
    /// WebSocket address, such as `ws://127.0.0.1:8080/ws`.
    pub url: String,
    /// Session token of the account; without one we do not connect.
    pub token: Option<String>,
}

/// Close the connection and connect again straight away, for example
/// after logging in, so the new hello carries the token.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reconnect;

/// A message from the server.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct Incoming(pub ServerMsg);

/// A message for the server. Dropped while there is no connection.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct Outgoing(pub ClientMsg);

/// Who we are on the server, once it said welcome.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub user: Option<UserInfo>,
    /// The plek we are in or are going to; we come back to it after a
    /// reconnect. `None` means the Plein.
    pub room: Option<RoomId>,
    /// Send our look after the next welcome: a new account takes along
    /// the look made in the editor before it existed.
    pub bring_look: bool,
    /// A beheerder banned us: do not connect again by ourselves.
    pub banned: bool,
    /// We logged in somewhere else and the server sent this page away:
    /// do not connect again by ourselves, or the two would keep taking
    /// turns.
    pub replaced: bool,
    /// The server runs a newer Pixelplein: do not connect again before the
    /// page is renewed.
    pub outdated: bool,
}

/// Turns server messages into the plek on screen and player actions into
/// client messages.
pub struct NetLogicPlugin;

/// De feature flags die de server voor ons aan heeft staan (zie
/// [`pixelplein_protocol::flags`]). Zonder server staat alles aan.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ServerFlags(pub ActieveFlags);

impl ServerFlags {
    pub fn aan(&self, flag: Flag) -> bool {
        self.0.aan(flag)
    }
}

/// Een knop of paneel dat alleen in beeld is als `0` aan staat. Alleen voor
/// wat geen ander systeem zelf laat verschijnen.
#[derive(Component, Debug, Clone, Copy)]
pub struct FlagKnop(pub Flag);

/// Onthoudt wat de server over de flags zegt.
fn follow_flags(mut incoming: MessageReader<Incoming>, mut flags: ResMut<ServerFlags>) {
    for Incoming(msg) in incoming.read() {
        if let ServerMsg::Flags { aan } = msg {
            flags.set_if_neq(ServerFlags(ActieveFlags::uit_keys(aan)));
        }
    }
}

/// Laat elke [`FlagKnop`] zien of verbergt hem.
fn show_flag_knoppen(flags: Res<ServerFlags>, mut knoppen: Query<(Ref<FlagKnop>, &mut Node)>) {
    for (knop, mut node) in &mut knoppen {
        if !flags.is_changed() && !knop.is_added() {
            continue;
        }
        let display = if flags.aan(knop.0) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

impl Plugin for NetLogicPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<TileClicked>()
            .add_message::<Reconnect>()
            .init_resource::<Session>()
            .init_resource::<ServerFlags>()
            .add_systems(
                Update,
                (follow_flags, handle_incoming, send_actions)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(Update, show_flag_knoppen.in_set(room::RoomSystems::Views));
    }
}

/// [`NetLogicPlugin`] plus the WebSocket connection.
pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(NetLogicPlugin)
            .insert_non_send(Link::default())
            .add_systems(PreUpdate, pump_socket)
            .add_systems(PostUpdate, flush_outgoing);
    }
}

/// What a server message changes. Public so tests can follow along.
#[allow(clippy::too_many_arguments)]
fn handle_incoming(
    mut incoming: MessageReader<Incoming>,
    mut config: Option<ResMut<NetConfig>>,
    mut session: ResMut<Session>,
    mut current: ResMut<CurrentRoom>,
    (mut status, mut meldingen): (ResMut<StatusLine>, MessageWriter<Melding>),
    mut my_look: ResMut<MyLook>,
    mut outgoing: MessageWriter<Outgoing>,
    mut appeared: MessageWriter<AvatarAppeared>,
    mut stepped: MessageWriter<AvatarStepped>,
    mut gone: MessageWriter<AvatarGone>,
    mut said: MessageWriter<ChatSaid>,
    mut changed: (
        MessageWriter<AvatarRestyled>,
        MessageWriter<AvatarGestured>,
        MessageWriter<AvatarHeld>,
    ),
    mut spul: ResMut<RoomSpul>,
    mut details: ResMut<PlekDetails>,
    (mut knopen, mut rugzak): (ResMut<MyKnopen>, ResMut<MyRugzak>),
) {
    // Who came and went this frame, in order; only the last word on each
    // avatar counts. The server takes an avatar that hops between two
    // teleport plates in one Plek away and puts it back in one go.
    let mut presence: Vec<(u32, Option<AvatarAppeared>)> = Vec::new();
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Welcome { user, .. } => {
                // Connected: no more line about the connection.
                status.0.clear();
                meldingen.write(Melding::info(tekst!(BentBinnen, name = user.name)));
                session.user = Some(user.clone());
                // An account hears its Knopen and rugzak next.
                knopen.0 = None;
                rugzak.0.clear();
                // Our look first, so we enter the plek in it. An account
                // has its own saved look, unless it is brand new.
                if std::mem::take(&mut session.bring_look) {
                    // Een nieuw account heeft alleen de gratis kleding.
                    let mut appearance = my_look.0;
                    appearance.kleding = appearance.kleding.alleen(|_| false);
                    outgoing.write(Outgoing(ClientMsg::SetAppearance { appearance }));
                }
                outgoing.write(Outgoing(ClientMsg::JoinRoom {
                    room_id: session.room.unwrap_or(PLEIN_ID),
                    password: None,
                }));
            }
            ServerMsg::RoomSnapshot {
                room,
                layout,
                avatars,
                items,
            } => {
                let layout = match RoomLayout::parse_with_islands(layout) {
                    Ok(layout) => layout,
                    Err(err) => {
                        warn!("plek {} kan niet getekend worden: {err}", room.id.0);
                        meldingen.write(Melding::fout(Tekst::DezePlekGetekendWorden.tekst()));
                        continue;
                    }
                };
                let me = session.user.as_ref().map(|u| u.id);
                *current = CurrentRoom::new(room.name.clone(), layout);
                current.id = room.id.0;
                current.may_build = room.may_build;
                *details = PlekDetails {
                    info: room.clone(),
                    rights: Vec::new(),
                    guests: Vec::new(),
                };
                let own = avatars.iter().find(|a| Some(a.user) == me);
                current.own = own.map(|a| a.id.0);
                // An account comes with its saved look: show it in the editor.
                if let Some(own) = own
                    && session.user.is_some()
                {
                    my_look.set_if_neq(MyLook(own.appearance));
                }
                session.room = Some(room.id);
                // Inside: an old refusal no longer matters.
                if session.user.is_some() {
                    status.0.clear();
                }
                *spul = RoomSpul::from_items(items);
                // The avatars of the plek we left no longer matter.
                presence.clear();
                presence.extend(avatars.iter().map(|a| (a.id.0, Some(appeared_from(a)))));
            }
            ServerMsg::AvatarJoined { avatar } => {
                presence.push((avatar.id.0, Some(appeared_from(avatar))));
            }
            ServerMsg::AvatarLeft { id } => {
                presence.push((id.0, None));
            }
            ServerMsg::AvatarMoves { moves } => {
                stepped.write_batch(moves.iter().map(|step| AvatarStepped {
                    id: step.id.0,
                    to: step.pos,
                    z: step.z,
                    rolled: step.rolled,
                }));
            }
            ServerMsg::ChatMessage { from, text, mode } => {
                said.write(ChatSaid {
                    from: from.0,
                    text: text.clone(),
                    kind: (*mode).into(),
                });
            }
            ServerMsg::AvatarAppearance { id, appearance } => {
                changed.0.write(AvatarRestyled {
                    id: id.0,
                    appearance: *appearance,
                });
            }
            ServerMsg::AvatarGesture { id, kind } => {
                changed.1.write(AvatarGestured {
                    id: id.0,
                    kind: *kind,
                });
            }
            ServerMsg::AvatarHolds { id, snack } => {
                changed.2.write(AvatarHeld {
                    id: id.0,
                    snack: *snack,
                });
            }
            ServerMsg::ItemPlaced { item } => {
                spul.set(item);
                // Spul from our rugzak is in the plek now.
                rugzak.remove(item.id.0);
            }
            ServerMsg::ItemMoved { item } => {
                spul.set(item);
            }
            ServerMsg::Wallet { knopen: k, bonus } => {
                knopen.0 = Some(*k);
                if *bonus > 0 {
                    meldingen.write(Melding::gelukt(tekst!(DagbonusKnopenErbijHebt, bonus, k)));
                }
            }
            ServerMsg::PluimGekregen { name, knopen } => {
                meldingen.write(Melding::gelukt(if *knopen > 0 {
                    tekst!(PluimGekregenKnoop, name, knopen)
                } else {
                    tekst!(PluimGekregen, name)
                }));
            }
            ServerMsg::Bought { item, .. } | ServerMsg::RugzakAdded { item } => {
                rugzak.add(item);
            }
            ServerMsg::Rugzak { items } => {
                rugzak.0.clone_from(items);
            }
            ServerMsg::ItemRemoved { id } => {
                spul.remove(id.0);
            }
            ServerMsg::ItemChanged { id, state } => {
                spul.set_state(id.0, *state);
            }
            ServerMsg::Pong { .. } => {}
            // Volgt follow_flags.
            ServerMsg::Flags { .. } => {}
            // Volgt het venster van beheerders (flagvenster).
            ServerMsg::FlagStanden { .. } => {}
            ServerMsg::RoomUpdated { room } if room.id.0 == current.id => {
                // The same plek with new settings: keep the avatars.
                let plain = current.bypass_change_detection();
                plain.name.clone_from(&room.name);
                plain.may_build = room.may_build;
                details.info = room.clone();
            }
            ServerMsg::RoomRights { names } => details.rights.clone_from(names),
            ServerMsg::RoomGuests { names } => details.guests.clone_from(names),
            ServerMsg::RoomUpdated { .. }
            | ServerMsg::RoomList { .. }
            | ServerMsg::Favorite { .. }
            | ServerMsg::RoomCreated { .. }
            | ServerMsg::RoomDeleted { .. }
            | ServerMsg::Doorbell { .. }
            | ServerMsg::DoorbellDone { .. }
            | ServerMsg::BellAnswer { .. }
            // The Vrienden lade and the chat windows handle these.
            | ServerMsg::Buren { .. }
            | ServerMsg::Chats { .. }
            | ServerMsg::ChatHistory { .. }
            | ServerMsg::BuurChanged { .. }
            | ServerMsg::BuurRemoved { .. }
            | ServerMsg::BlockList { .. }
            | ServerMsg::BuurRequested { .. }
            | ServerMsg::Invited { .. }
            | ServerMsg::BuurAsked { .. }
            | ServerMsg::PrivateMsg { .. }
            // And the ruil panel these.
            | ServerMsg::RuilAsked { .. }
            | ServerMsg::RuilState { .. }
            | ServerMsg::RuilClosed { .. }
            | ServerMsg::RuilDone { .. }
            // And Kleurvlak these.
            | ServerMsg::Kleurvlak { .. }
            | ServerMsg::TilesColoured { .. }
            // En Stoelendans deze.
            | ServerMsg::Stoelendans { .. }
            // En de Quiz deze.
            | ServerMsg::Quiz { .. }
            // And the Mensen panel these.
            | ServerMsg::Notice { .. }
            | ServerMsg::RoomBans { .. }
            | ServerMsg::Reports { .. }
            | ServerMsg::Kaartje { .. }
            // En het gastenboek deze.
            | ServerMsg::Gastenboek { .. }
            | ServerMsg::Springplank { .. }
            | ServerMsg::Dived { .. }
            | ServerMsg::ScoreCard { .. }
            // And the whiteboards these.
            | ServerMsg::Drawing { .. }
            | ServerMsg::DrawingDots { .. }
            // And the Markt the dagopdrachten.
            | ServerMsg::Kledingkast { .. }
            | ServerMsg::KledingErbij { .. }
            | ServerMsg::Dagopdrachten { .. }
            | ServerMsg::Patronen { .. }
            | ServerMsg::PatroonGekocht { .. }
            // En de huisdieren deze.
            | ServerMsg::Dieren { .. }
            | ServerMsg::DierBought { .. }
            | ServerMsg::Voerbak { .. }
            | ServerMsg::DierUpdated { .. }
            | ServerMsg::DierJoined { .. }
            | ServerMsg::DierLeft { .. }
            | ServerMsg::BotInstellingen { .. }
            | ServerMsg::Beker { .. }
            | ServerMsg::DierRijder { .. }
            | ServerMsg::DierMoves { .. }
            | ServerMsg::DierDoes { .. }
            // En Wat je verdiende dit.
            | ServerMsg::Verdiensten { .. }
            // En het venster Spaarpad de stand.
            | ServerMsg::Spaarpad { .. } => {}
            ServerMsg::Error { code, message } => {
                if *code == ErrorCode::BannedEverywhere {
                    session.banned = true;
                }
                if *code == ErrorCode::BadName && session.user.is_some() {
                    session.replaced = true;
                }
                if *code == ErrorCode::VersionMismatch {
                    // A newer Pixelplein is out: one melding with a button
                    // that renews the page, and the status bar says it.
                    session.outdated = true;
                    status.0 = Tekst::NieuweVersie.tekst().to_owned();
                    meldingen.write(Melding::vernieuwen(Tekst::NieuweVersie.tekst()));
                    continue;
                }
                let logged_out = *code == ErrorCode::AccountDeleted
                    || (session.user.is_none()
                        && matches!(code, ErrorCode::BadToken | ErrorCode::NotLoggedIn));
                if logged_out && let Some(config) = config.as_mut() {
                    // The account is gone or the session ran out: forget
                    // the token. Without one we stay away until the
                    // player logs in again.
                    config.token = None;
                    crate::storage::save_token(None);
                }
                if logged_out || session.banned || session.replaced {
                    // Out: the status bar and the login form say why.
                    status.0 = message.clone();
                } else {
                    meldingen.write(Melding::let_op(message.clone()));
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let last: Vec<_> = presence
        .into_iter()
        .rev()
        .filter(|(id, _)| seen.insert(*id))
        .collect();
    for (id, came) in last.into_iter().rev() {
        match came {
            Some(avatar) => {
                appeared.write(avatar);
            }
            None => {
                gone.write(AvatarGone(id));
            }
        }
    }
}

fn appeared_from(avatar: &pixelplein_protocol::AvatarState) -> AvatarAppeared {
    AvatarAppeared {
        id: avatar.id.0,
        name: avatar.name.clone(),
        pos: avatar.pos,
        z: avatar.z,
        appearance: avatar.appearance,
        gesture: avatar.gesture,
        asleep: avatar.asleep,
        dir: avatar.dir,
    }
}

/// Clicks become walks, typed lines chat, the editor's choices looks and
/// gestures, and building requests spul changes, once we are in a plek.
#[allow(clippy::too_many_arguments)]
fn send_actions(
    mut clicks: MessageReader<TileClicked>,
    mut builds: MessageReader<BuildRequest>,
    mut rooms: MessageReader<RoomChosen>,
    mut typed: MessageReader<ChatTyped>,
    mut looks: MessageReader<LookChosen>,
    mut gestures: MessageReader<GestureChosen>,
    current: Res<CurrentRoom>,
    session: Res<Session>,
    mut outgoing: MessageWriter<Outgoing>,
    people: Query<(&AvatarView, &AvatarName)>,
    mut meldingen: MessageWriter<Melding>,
    mut chat_input: Option<ResMut<ChatInput>>,
) {
    // A look counts even outside a plek: it comes along to the next one.
    if let Some(LookChosen(appearance)) = looks.read().last().copied()
        && session.user.is_some()
    {
        outgoing.write(Outgoing(ClientMsg::SetAppearance { appearance }));
    }
    for GestureChosen(kind) in gestures.read() {
        if current.own.is_some() {
            outgoing.write(Outgoing(ClientMsg::Gesture { kind: *kind }));
        }
    }
    let in_room = current.own.is_some();
    if let Some(TileClicked(pos)) = clicks.read().last().copied()
        && in_room
    {
        outgoing.write(Outgoing(ClientMsg::WalkTo { pos }));
    }
    for ChatTyped(text) in typed.read() {
        if !in_room {
            continue;
        }
        let find = |name: &str| {
            people
                .iter()
                .find(|(_, n)| n.0.eq_ignore_ascii_case(name))
                .map(|(view, _)| AvatarId(view.id))
        };
        match chat_message(text, find) {
            Ok(msg) => outgoing.write(Outgoing(msg)),
            Err(name) => {
                meldingen.write(Melding::let_op(tekst!(NiemandInPlek, name)));
                // Do not keep whispering to nobody.
                if let Some(input) = chat_input.as_mut()
                    && input.0 == whisper_start(&name)
                {
                    input.0.clear();
                }
                continue;
            }
        };
    }
    for request in builds.read() {
        if in_room {
            outgoing.write(Outgoing(build_message(request)));
        }
    }
    if let Some(RoomChosen(id)) = rooms.read().last().copied()
        && session.user.is_some()
    {
        outgoing.write(Outgoing(ClientMsg::JoinRoom {
            room_id: RoomId(id),
            password: None,
        }));
    }
}

/// A building request as a message for the server.
pub fn build_message(request: &BuildRequest) -> ClientMsg {
    match request {
        BuildRequest::Place { def, pos, rot } => ClientMsg::PlaceItem {
            def: def.clone(),
            pos: *pos,
            rot: *rot,
        },
        BuildRequest::Move { id, pos, rot } => ClientMsg::MoveItem {
            id: ItemId(*id),
            pos: *pos,
            rot: *rot,
        },
        BuildRequest::Rotate { id } => ClientMsg::RotateItem { id: ItemId(*id) },
        BuildRequest::Pickup { id } => ClientMsg::PickupItem { id: ItemId(*id) },
        BuildRequest::PickupAll => ClientMsg::PickupAll,
        BuildRequest::PlaceOwned { id, pos, rot } => ClientMsg::PlaceOwned {
            id: ItemId(*id),
            pos: *pos,
            rot: *rot,
        },
        BuildRequest::Use { id } => ClientMsg::UseItem { id: ItemId(*id) },
        BuildRequest::Target { id, room } => ClientMsg::SetItemTarget {
            id: ItemId(*id),
            room_id: RoomId(*room),
        },
    }
}

/// A typed line as a chat message. A line that starts with `!` is
/// shouted, `/denk` thinks and `/omroep` announces (for beheerders); one that starts with `@naam` is whispered to the player
/// `find` gives for that name, or is the name back when nobody here has
/// it.
pub fn chat_message(
    line: &str,
    find: impl Fn(&str) -> Option<AvatarId>,
) -> Result<ClientMsg, String> {
    if let Some(msg) = flag_command(line) {
        return Ok(msg);
    }
    if let Some((name, text)) = whisper_parts(line) {
        let target = find(name).ok_or_else(|| name.to_owned())?;
        return Ok(ClientMsg::Chat {
            text: text.to_owned(),
            mode: ChatMode::Whisper { target },
        });
    }
    if let Some((mode, text)) = crate::chat::chat_command(line) {
        return Ok(ClientMsg::Chat {
            text: text.to_owned(),
            mode,
        });
    }
    Ok(match line.strip_prefix('!') {
        Some(rest) if !rest.trim().is_empty() => ClientMsg::Chat {
            text: rest.trim().to_owned(),
            mode: ChatMode::Shout,
        },
        _ => ClientMsg::Chat {
            text: line.to_owned(),
            mode: ChatMode::Say,
        },
    })
}

/// `/flag` (alle standen), of `/flag naam aan|uit|beheerders` voor
/// beheerders; de server beslist of het mag. `None` voor andere regels.
pub fn flag_command(line: &str) -> Option<ClientMsg> {
    let rest = line.trim().strip_prefix('/')?;
    let mut words = rest.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("flag") {
        return None;
    }
    let flag = words.next().unwrap_or("").to_owned();
    let stand = words.next().and_then(FlagStand::uit_key);
    Some(ClientMsg::Flag { flag, stand })
}

/// The hello message, with the session token of the account.
pub fn hello(token: &str) -> ClientMsg {
    ClientMsg::Hello {
        version: PROTOCOL_VERSION,
        token: Some(token.to_owned()),
    }
}

/// Shown while nobody is logged in.
pub fn log_in_first() -> &'static str {
    Tekst::LogInOfMaakAccount.tekst()
}

/// Seconds to wait before reconnect attempt `attempt` (counting from 1).
pub fn retry_delay(attempt: u32) -> f32 {
    let doublings = attempt.saturating_sub(1).min(8);
    (FIRST_RETRY_SECONDS * 2f32.powi(doublings as i32)).min(MAX_RETRY_SECONDS)
}

/// The open (or opening) WebSocket. Not `Send` in the browser, so it lives
/// in a non-send resource on the main thread.
#[derive(Default)]
struct Link {
    socket: Option<Socket>,
    /// Failed connections since the last good one.
    attempts: u32,
    /// When to try again, in seconds since start-up.
    retry_at: f64,
}

struct Socket {
    sender: WsSender,
    receiver: WsReceiver,
    open: bool,
}

impl Link {
    fn lost(&mut self, now: f64) {
        self.socket = None;
        self.attempts += 1;
        self.retry_at = now + f64::from(retry_delay(self.attempts));
    }
}

#[allow(clippy::too_many_arguments)]
fn pump_socket(
    mut link: NonSendMut<Link>,
    time: Res<Time<Real>>,
    config: Res<NetConfig>,
    mut session: ResMut<Session>,
    mut status: ResMut<StatusLine>,
    mut current: ResMut<CurrentRoom>,
    mut incoming: MessageWriter<Incoming>,
    mut reconnect: MessageReader<Reconnect>,
) {
    let now = time.elapsed_secs_f64();
    if reconnect.read().count() > 0 {
        if let Some(mut socket) = link.socket.take() {
            socket.sender.close();
        }
        link.attempts = 0;
        link.retry_at = 0.0;
        session.user = None;
        session.banned = false;
        session.replaced = false;
        current.own = None;
    }
    // No account, no connection: the account form asks to log in.
    let Some(token) = config.token.clone() else {
        if let Some(mut socket) = link.socket.take() {
            socket.sender.close();
        }
        link.attempts = 0;
        link.retry_at = 0.0;
        session.user = None;
        current.own = None;
        // Keep a reason that is there, such as an expired session.
        if status.0.is_empty() {
            status.0 = log_in_first().to_owned();
        }
        return;
    };
    if link.socket.is_none() && session.banned {
        status.0 = Tekst::BeheerderHeeftVerbannenPixelplein.tekst().to_owned();
        return;
    }
    if link.socket.is_none() && session.outdated {
        status.0 = Tekst::NieuweVersie.tekst().to_owned();
        return;
    }
    if link.socket.is_none() && session.replaced {
        status.0 = Tekst::EldersIngelogdHierUit.tekst().to_owned();
        return;
    }
    if link.socket.is_none() {
        if now < link.retry_at {
            let wait = (link.retry_at - now).ceil();
            status.0 = tekst!(GeenVerbindingOpnieuwProberen, wait);
            return;
        }
        match ewebsock::connect(config.url.clone(), Options::default()) {
            Ok((sender, receiver)) => {
                status.0 = Tekst::VerbindenServer.tekst().to_owned();
                link.socket = Some(Socket {
                    sender,
                    receiver,
                    open: false,
                });
            }
            Err(err) => {
                warn!("kan niet verbinden met {}: {err}", config.url);
                link.lost(now);
                return;
            }
        }
    }

    let mut dropped = false;
    if let Some(socket) = link.socket.as_mut() {
        while let Some(event) = socket.receiver.try_recv() {
            match event {
                WsEvent::Opened => {
                    socket.open = true;
                    socket.sender.send(WsMessage::Text(encode(&hello(&token))));
                }
                WsEvent::Message(WsMessage::Text(text)) => match decode::<ServerMsg>(&text) {
                    Ok(msg) => {
                        incoming.write(Incoming(msg));
                    }
                    Err(err) => warn!("onbekend bericht van de server: {err}"),
                },
                WsEvent::Message(_) => {}
                WsEvent::Error(err) => {
                    warn!("verbinding met de server: {err}");
                    dropped = true;
                    break;
                }
                WsEvent::Closed => {
                    dropped = true;
                    break;
                }
            }
        }
        if !dropped && socket.open {
            // The connection works: start counting failures afresh.
            link.attempts = 0;
        }
    }
    if dropped {
        link.lost(now);
        session.user = None;
        // Keep the plek on screen, but stop sending walks until we are back.
        current.own = None;
    }
}

fn flush_outgoing(mut link: NonSendMut<Link>, mut outgoing: MessageReader<Outgoing>) {
    let Some(socket) = link.socket.as_mut().filter(|s| s.open) else {
        outgoing.clear();
        return;
    };
    for Outgoing(msg) in outgoing.read() {
        socket.sender.send(WsMessage::Text(encode(msg)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_slow_down_to_a_limit() {
        assert_eq!(retry_delay(1), 1.0);
        assert_eq!(retry_delay(2), 2.0);
        assert_eq!(retry_delay(3), 4.0);
        assert_eq!(retry_delay(5), MAX_RETRY_SECONDS);
        assert_eq!(retry_delay(1000), MAX_RETRY_SECONDS);
    }

    fn nobody(_: &str) -> Option<AvatarId> {
        None
    }

    #[test]
    fn slash_flag_gaat_naar_de_server() {
        assert_eq!(
            chat_message("/flag gastenboek uit", nobody),
            Ok(ClientMsg::Flag {
                flag: "gastenboek".into(),
                stand: Some(FlagStand::Uit),
            })
        );
        assert_eq!(
            chat_message("/Flag", nobody),
            Ok(ClientMsg::Flag {
                flag: String::new(),
                stand: None,
            })
        );
        assert_eq!(crate::chat::gesture_command("/flag markt aan"), None);
        assert_eq!(flag_command("/flagge"), None);
    }

    #[test]
    fn een_knop_achter_een_flag_verdwijnt_als_hij_uit_gaat() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<Incoming>()
            .init_resource::<ServerFlags>()
            .add_systems(Update, (follow_flags, show_flag_knoppen).chain());
        let knop = app
            .world_mut()
            .spawn((FlagKnop(Flag::Markt), Node::default()))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Node>(knop).map(|n| n.display),
            Some(Display::Flex)
        );
        app.world_mut().write_message(Incoming(ServerMsg::Flags {
            aan: vec!["ruilen".into()],
        }));
        app.update();
        assert_eq!(
            app.world().get::<Node>(knop).map(|n| n.display),
            Some(Display::None)
        );
    }

    #[test]
    fn think_and_announce_have_their_own_mode() {
        assert_eq!(
            chat_message("/denk taart?", nobody),
            Ok(ClientMsg::Chat {
                text: "taart?".to_owned(),
                mode: ChatMode::Think
            })
        );
        assert_eq!(
            chat_message("/omroep Het zwembad sluit", nobody),
            Ok(ClientMsg::Chat {
                text: "Het zwembad sluit".to_owned(),
                mode: ChatMode::Announce
            })
        );
    }

    #[test]
    fn a_bang_shouts() {
        assert_eq!(
            chat_message("!hallo daar", nobody),
            Ok(ClientMsg::Chat {
                text: "hallo daar".to_owned(),
                mode: ChatMode::Shout
            })
        );
        assert_eq!(
            chat_message("!", nobody),
            Ok(ClientMsg::Chat {
                text: "!".to_owned(),
                mode: ChatMode::Say
            })
        );
        assert_eq!(
            chat_message("hoi", nobody),
            Ok(ClientMsg::Chat {
                text: "hoi".to_owned(),
                mode: ChatMode::Say
            })
        );
    }

    #[test]
    fn an_at_whispers_to_someone_here() {
        let noor = |name: &str| (name == "Noor").then_some(AvatarId(2));
        assert_eq!(
            chat_message("@Noor !psst", noor),
            Ok(ClientMsg::Chat {
                text: "!psst".to_owned(),
                mode: ChatMode::Whisper {
                    target: AvatarId(2)
                }
            })
        );
        assert_eq!(chat_message("@Pim hoi", noor), Err("Pim".to_owned()));
    }
}
