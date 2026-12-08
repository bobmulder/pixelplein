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

use bevy::prelude::*;
use ewebsock::{Options, WsEvent, WsMessage, WsReceiver, WsSender};
use pixelplein_protocol::{
    AvatarId, ChatMode, ClientMsg, ErrorCode, ItemId, PLEIN_ID, PROTOCOL_VERSION, RoomId,
    ServerMsg, UserInfo, decode, encode,
};
use pixelplein_world::RoomLayout;

use crate::avatar::{AvatarName, AvatarView};
use crate::chat::{ChatInput, whisper_parts, whisper_start};
use crate::input::TileClicked;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarGone, AvatarRestyled, AvatarStepped, BuildRequest,
    ChatSaid, ChatTyped, CurrentRoom, GestureChosen, LookChosen, MyKnopen, MyLook, MyRugzak,
    PlekDetails, RoomChosen, RoomSpul, StatusLine,
};

/// Names tried after the first one was refused, before giving up.
const MAX_NAME_TRIES: u32 = 5;

/// Seconds to wait before the first reconnect; it doubles up to
/// [`MAX_RETRY_SECONDS`].
pub const FIRST_RETRY_SECONDS: f32 = 1.0;
/// Longest wait between two reconnects.
pub const MAX_RETRY_SECONDS: f32 = 10.0;

/// Where to connect and under which name.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct NetConfig {
    /// WebSocket address, such as `ws://127.0.0.1:8080/ws`.
    pub url: String,
    /// The guest name to ask for. Changes when the name is taken.
    pub guest_name: String,
    /// Session token of an account; without one we play as a guest.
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
    /// Names tried after the first one was taken.
    name_tries: u32,
    /// Send our look after the next welcome even as an account: a new
    /// account takes along the look the guest made.
    pub bring_look: bool,
    /// A beheerder banned us: do not connect again by ourselves.
    pub banned: bool,
}

/// Turns server messages into the plek on screen and player actions into
/// client messages.
pub struct NetLogicPlugin;

impl Plugin for NetLogicPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<TileClicked>()
            .add_message::<Reconnect>()
            .init_resource::<Session>()
            .add_systems(
                Update,
                (handle_incoming, send_actions)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            );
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
    mut status: ResMut<StatusLine>,
    mut my_look: ResMut<MyLook>,
    mut outgoing: MessageWriter<Outgoing>,
    mut appeared: MessageWriter<AvatarAppeared>,
    mut stepped: MessageWriter<AvatarStepped>,
    mut gone: MessageWriter<AvatarGone>,
    mut said: MessageWriter<ChatSaid>,
    mut changed: (MessageWriter<AvatarRestyled>, MessageWriter<AvatarGestured>),
    mut spul: ResMut<RoomSpul>,
    mut details: ResMut<PlekDetails>,
    (mut knopen, mut rugzak): (ResMut<MyKnopen>, ResMut<MyRugzak>),
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Welcome { user, .. } => {
                status.0 = format!("Je bent binnen als {}", user.name);
                session.user = Some(user.clone());
                // An account hears its Knopen and rugzak next.
                knopen.0 = None;
                rugzak.0.clear();
                // Our look first, so we enter the plek in it. An account
                // has its own saved look, unless it is brand new.
                if user.guest || std::mem::take(&mut session.bring_look) {
                    outgoing.write(Outgoing(ClientMsg::SetAppearance {
                        appearance: my_look.0,
                    }));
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
                let layout = match RoomLayout::parse(layout) {
                    Ok(layout) => layout,
                    Err(err) => {
                        status.0 = format!("Deze plek kan niet getekend worden ({err}).");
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
                };
                let own = avatars.iter().find(|a| Some(a.user) == me);
                current.own = own.map(|a| a.id.0);
                // An account comes with its saved look: show it in the editor.
                if let Some(own) = own
                    && session.user.as_ref().is_some_and(|u| !u.guest)
                {
                    my_look.set_if_neq(MyLook(own.appearance));
                }
                session.room = Some(room.id);
                // Inside: an old refusal no longer matters.
                if let Some(user) = &session.user {
                    status.0 = format!("Je bent binnen als {}", user.name);
                }
                *spul = RoomSpul::from_items(items);
                appeared.write_batch(avatars.iter().map(appeared_from));
            }
            ServerMsg::AvatarJoined { avatar } => {
                appeared.write(appeared_from(avatar));
            }
            ServerMsg::AvatarLeft { id } => {
                gone.write(AvatarGone(id.0));
            }
            ServerMsg::AvatarMoves { moves } => {
                stepped.write_batch(moves.iter().map(|step| AvatarStepped {
                    id: step.id.0,
                    to: step.pos,
                    z: step.z,
                }));
            }
            ServerMsg::ChatMessage { from, text, mode } => {
                said.write(ChatSaid {
                    from: from.0,
                    text: text.clone(),
                    loud: *mode == ChatMode::Shout,
                    whisper: match mode {
                        ChatMode::Whisper { target } => Some(target.0),
                        _ => None,
                    },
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
                    status.0 = format!("Dagbonus: {bonus} Knopen erbij! Je hebt er nu {k}.");
                }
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
            ServerMsg::RoomUpdated { room } if room.id.0 == current.id => {
                // The same plek with new settings: keep the avatars.
                let plain = current.bypass_change_detection();
                plain.name.clone_from(&room.name);
                plain.may_build = room.may_build;
                details.info = room.clone();
            }
            ServerMsg::RoomRights { names } => details.rights.clone_from(names),
            ServerMsg::RoomUpdated { .. }
            | ServerMsg::RoomList { .. }
            | ServerMsg::RoomCreated { .. }
            | ServerMsg::RoomDeleted { .. }
            | ServerMsg::Doorbell { .. }
            | ServerMsg::DoorbellDone { .. }
            | ServerMsg::BellAnswer { .. }
            // The Buren panel handles these.
            | ServerMsg::Buren { .. }
            | ServerMsg::BuurChanged { .. }
            | ServerMsg::BuurRemoved { .. }
            | ServerMsg::BuurRequested { .. }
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
            // And the Mensen panel these.
            | ServerMsg::Notice { .. }
            | ServerMsg::RoomBans { .. }
            | ServerMsg::Reports { .. }
            | ServerMsg::Kaartje { .. } => {}
            ServerMsg::Error { code, message } => {
                if *code == ErrorCode::BannedEverywhere {
                    session.banned = true;
                }
                if *code == ErrorCode::AccountDeleted
                    && let Some(config) = config.as_mut()
                {
                    // Gone for good: the next connection is a guest's.
                    config.token = None;
                    crate::storage::save_token(None);
                }
                if *code == ErrorCode::BadToken
                    && session.user.is_none()
                    && let Some(config) = config.as_mut()
                {
                    // The session ran out: play on as a guest.
                    config.token = None;
                    crate::storage::save_token(None);
                    outgoing.write(Outgoing(hello(None, &config.guest_name)));
                } else if *code == ErrorCode::BadName
                    && session.user.is_none()
                    && session.name_tries < MAX_NAME_TRIES
                    && let Some(config) = config.as_mut()
                {
                    // Most likely the name is taken: try it with a number.
                    session.name_tries += 1;
                    config.guest_name = numbered_name(&config.guest_name, session.name_tries);
                    outgoing.write(Outgoing(hello(None, &config.guest_name)));
                }
                status.0 = message.clone();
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
    mut status: ResMut<StatusLine>,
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
                status.0 = format!("Er is niemand die {name} heet in deze plek.");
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
/// shouted; one that starts with `@naam` is whispered to the player
/// `find` gives for that name, or is the name back when nobody here has
/// it.
pub fn chat_message(
    line: &str,
    find: impl Fn(&str) -> Option<AvatarId>,
) -> Result<ClientMsg, String> {
    if let Some((name, text)) = whisper_parts(line) {
        let target = find(name).ok_or_else(|| name.to_owned())?;
        return Ok(ClientMsg::Chat {
            text: text.to_owned(),
            mode: ChatMode::Whisper { target },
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

/// The hello message: with the session token of an account if there is
/// one, otherwise as the guest `name`.
pub fn hello(token: Option<&str>, name: &str) -> ClientMsg {
    ClientMsg::Hello {
        version: PROTOCOL_VERSION,
        token: token.map(str::to_owned),
        guest_name: Some(name.to_owned()),
    }
}

/// `wanted` as a name the server accepts: only letters, digits, `_` and
/// `-`, 3 to 16 of them. Falls back to `fallback`.
pub fn clean_name(wanted: &str, fallback: &str) -> String {
    let name: String = wanted
        .chars()
        .map(|c| if c == ' ' { '_' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(16)
        .collect();
    if name.len() >= 3 {
        name
    } else {
        fallback.to_owned()
    }
}

/// `name` with `try_no` after it, cut so the result stays within the
/// server's 16 characters.
pub fn numbered_name(name: &str, try_no: u32) -> String {
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    let base = if base.len() < 3 { "Gast" } else { base };
    let suffix = format!("_{try_no}");
    let keep = 16usize.saturating_sub(suffix.len()).min(base.len());
    format!("{}{suffix}", &base[..keep])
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
        session.name_tries = 0;
        session.banned = false;
        current.own = None;
    }
    if link.socket.is_none() && session.banned {
        status.0 = "Een beheerder heeft je verbannen uit Pixelplein.".to_owned();
        return;
    }
    if link.socket.is_none() {
        if now < link.retry_at {
            let wait = (link.retry_at - now).ceil();
            status.0 = format!("Geen verbinding. Opnieuw proberen over {wait} s...");
            return;
        }
        match ewebsock::connect(config.url.clone(), Options::default()) {
            Ok((sender, receiver)) => {
                status.0 = "Verbinden met de server...".to_owned();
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
                    socket.sender.send(WsMessage::Text(encode(&hello(
                        config.token.as_deref(),
                        &config.guest_name,
                    ))));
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
        session.name_tries = 0;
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

    #[test]
    fn taken_names_get_a_number_and_stay_short() {
        assert_eq!(numbered_name("Gast1234", 1), "Gast_1");
        assert_eq!(numbered_name("Mira", 2), "Mira_2");
        assert_eq!(numbered_name("Mira_2", 3), "Mira_3");
        let long = numbered_name("Abcdefghijklmnop", 12);
        assert_eq!(long, "Abcdefghijklm_12");
        assert!(long.len() <= 16);
        assert_eq!(numbered_name("ab", 1), "Gast_1");
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("Mira", "Gast1"), "Mira");
        assert_eq!(clean_name("Jan Piet!", "Gast1"), "Jan_Piet");
        assert_eq!(clean_name("é", "Gast1"), "Gast1");
        assert_eq!(
            clean_name("abcdefghijklmnopqrst", "Gast1"),
            "abcdefghijklmnop"
        );
    }

    fn nobody(_: &str) -> Option<AvatarId> {
        None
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
