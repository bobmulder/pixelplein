//! One task per WebSocket connection: reads [`ClientMsg`]s, checks them and
//! passes them on to the Plek the player is in.

use std::sync::atomic::Ordering;
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket};
use dashmap::mapref::entry::Entry;
use pixelplein_protocol::{
    Appearance, AvatarId, ChatMode, ClientMsg, ErrorCode, GestureKind, PROTOCOL_VERSION, RoomId,
    ServerMsg, TilePos, UserId, UserInfo, check_version, decode, encode,
};
use tokio::sync::mpsc;

use crate::AppState;
use crate::limits::{RateLimit, clean_chat, valid_guest_name};
use crate::room::{OUTBOX_CAPACITY, RoomCmd, RoomGone, RoomHandle};

/// Times a session tries to enter a Plek whose actor is just stopping.
const JOIN_ATTEMPTS: usize = 3;

/// Runs one connection until the client leaves or breaks the rules badly
/// enough to be closed.
pub async fn run(mut socket: WebSocket, state: AppState) {
    let mut session = Session::new(state);
    loop {
        let event = tokio::select! {
            frame = socket.recv() => Event::Frame(frame),
            msg = recv_from_room(&mut session.room) => Event::Room(msg),
        };
        let reply = match event {
            Event::Frame(Some(Ok(Message::Text(text)))) => {
                match decode::<ClientMsg>(text.as_str()) {
                    Ok(msg) => session.handle(msg).await,
                    Err(err) => Reply::error(
                        ErrorCode::BadMessage,
                        format!("Dat bericht begrijpt de server niet ({err})."),
                    ),
                }
            }
            Event::Frame(Some(Ok(Message::Binary(_)))) => Reply::error(
                ErrorCode::BadMessage,
                "De server verwacht tekstberichten.".to_owned(),
            ),
            // axum answers pings itself.
            Event::Frame(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => Reply::none(),
            Event::Frame(Some(Ok(Message::Close(_)) | Err(_)) | None) => break,
            Event::Room(Some(msg)) => Reply::send(msg),
            Event::Room(None) => {
                // The Plek dropped us because we could not keep up.
                session.room = None;
                Reply {
                    msg: Some(ServerMsg::Error {
                        code: ErrorCode::Internal,
                        message: "Je verbinding kon het niet bijhouden. Probeer het opnieuw."
                            .to_owned(),
                    }),
                    close: true,
                }
            }
        };
        if let Some(msg) = reply.msg
            && socket
                .send(Message::Text(encode(&msg).into()))
                .await
                .is_err()
        {
            break;
        }
        if reply.close {
            let _ = socket.send(Message::Close(None)).await;
            break;
        }
    }
    session.leave_room().await;
}

enum Event {
    Frame(Option<Result<Message, axum::Error>>),
    Room(Option<ServerMsg>),
}

async fn recv_from_room(room: &mut Option<InRoom>) -> Option<ServerMsg> {
    match room {
        Some(room) => room.inbox.recv().await,
        None => std::future::pending().await,
    }
}

/// What to send back directly, and whether to close afterwards.
struct Reply {
    msg: Option<ServerMsg>,
    close: bool,
}

impl Reply {
    fn none() -> Self {
        Self {
            msg: None,
            close: false,
        }
    }

    fn send(msg: ServerMsg) -> Self {
        Self {
            msg: Some(msg),
            close: false,
        }
    }

    fn error(code: ErrorCode, message: String) -> Self {
        Self::send(ServerMsg::Error { code, message })
    }
}

struct Session {
    state: AppState,
    user: Option<LoggedIn>,
    room: Option<InRoom>,
    chat_limit: RateLimit,
    walk_limit: RateLimit,
    look_limit: RateLimit,
    build_limit: RateLimit,
}

struct LoggedIn {
    info: UserInfo,
    appearance: Appearance,
    _name: NameGuard,
}

struct InRoom {
    handle: RoomHandle,
    avatar: AvatarId,
    inbox: mpsc::Receiver<ServerMsg>,
}

impl Session {
    fn new(state: AppState) -> Self {
        Self {
            state,
            user: None,
            room: None,
            chat_limit: RateLimit::chat(),
            walk_limit: RateLimit::walk(),
            look_limit: RateLimit::appearance(),
            build_limit: RateLimit::build(),
        }
    }

    async fn handle(&mut self, msg: ClientMsg) -> Reply {
        match msg {
            ClientMsg::Hello {
                version,
                token,
                guest_name,
            } => self.hello(version, token, guest_name).await,
            ClientMsg::Ping { nonce } => Reply::send(ServerMsg::Pong { nonce }),
            _ if self.user.is_none() => Reply::error(
                ErrorCode::NotLoggedIn,
                "Stuur eerst een hello-bericht.".to_owned(),
            ),
            ClientMsg::JoinRoom { room_id, .. } => self.join_room(room_id).await,
            ClientMsg::LeaveRoom => {
                self.leave_room().await;
                Reply::none()
            }
            ClientMsg::WalkTo { pos } => self.walk_to(pos).await,
            ClientMsg::Chat { text, mode } => self.chat(&text, mode).await,
            ClientMsg::Gesture { kind } => self.gesture(kind).await,
            ClientMsg::SetAppearance { appearance } => self.set_appearance(appearance).await,
            ClientMsg::PlaceItem { def, pos, rot } => {
                self.build(|avatar| RoomCmd::PlaceItem {
                    avatar,
                    def,
                    pos,
                    rot,
                })
                .await
            }
            ClientMsg::MoveItem { id, pos, rot } => {
                self.build(|avatar| RoomCmd::MoveItem {
                    avatar,
                    id,
                    pos,
                    rot,
                })
                .await
            }
            ClientMsg::RotateItem { id } => {
                self.build(|avatar| RoomCmd::RotateItem { avatar, id })
                    .await
            }
            ClientMsg::PickupItem { id } => {
                self.build(|avatar| RoomCmd::PickupItem { avatar, id })
                    .await
            }
        }
    }

    /// Passes a spul change on to the Plek, which checks the rights and
    /// the placement rules.
    async fn build(&mut self, cmd: impl FnOnce(AvatarId) -> RoomCmd) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(cmd).await
    }

    async fn hello(
        &mut self,
        version: u32,
        token: Option<String>,
        guest_name: Option<String>,
    ) -> Reply {
        if let Err(mismatch) = check_version(version) {
            return Reply {
                msg: Some(mismatch.into()),
                close: true,
            };
        }
        if self.user.is_some() {
            return Reply::error(
                ErrorCode::NotLoggedIn,
                "Je bent al binnen; hello mag maar één keer.".to_owned(),
            );
        }
        if let Some(token) = token {
            return self.hello_account(&token).await;
        }
        let Some(name) = guest_name.filter(|n| valid_guest_name(n)) else {
            return Reply::error(
                ErrorCode::BadName,
                "Kies een naam van 3 tot 16 tekens: letters, cijfers, _ of -.".to_owned(),
            );
        };
        match self.state.db.name_taken(&name).await {
            Ok(false) => {}
            Ok(true) => {
                return Reply::error(
                    ErrorCode::BadName,
                    format!("De naam {name} hoort bij een account. Kies een andere."),
                );
            }
            Err(err) => {
                tracing::error!(%err, "namen opzoeken mislukt");
                return internal();
            }
        }
        let Some(guard) = NameGuard::reserve(&self.state, &name) else {
            return Reply::error(
                ErrorCode::BadName,
                format!("De naam {name} is al in gebruik."),
            );
        };
        let info = UserInfo {
            id: UserId(self.state.next_user.fetch_add(1, Ordering::Relaxed)),
            name,
            guest: true,
        };
        tracing::info!(user = %info.id, name = %info.name, "gast binnen");
        self.user = Some(LoggedIn {
            info: info.clone(),
            appearance: Appearance::from_seed(info.id.0),
            _name: guard,
        });
        Reply::send(ServerMsg::Welcome {
            user: info,
            protocol: PROTOCOL_VERSION,
        })
    }

    /// Logs in with the session token of an account.
    async fn hello_account(&mut self, token: &str) -> Reply {
        let account = match self.state.db.account_for_token(token).await {
            Ok(Some(account)) => account,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::BadToken,
                    "Je sessie is verlopen. Log opnieuw in.".to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "token opzoeken mislukt");
                return internal();
            }
        };
        let Some(guard) = NameGuard::reserve(&self.state, &account.name) else {
            return Reply::error(
                ErrorCode::BadName,
                "Je bent al ergens anders ingelogd.".to_owned(),
            );
        };
        let info = account.info();
        tracing::info!(user = %info.id, name = %info.name, "speler binnen");
        self.user = Some(LoggedIn {
            info: info.clone(),
            appearance: account
                .appearance
                .unwrap_or_else(|| Appearance::from_seed(info.id.0)),
            _name: guard,
        });
        Reply::send(ServerMsg::Welcome {
            user: info,
            protocol: PROTOCOL_VERSION,
        })
    }

    async fn join_room(&mut self, room_id: RoomId) -> Reply {
        let Some((user, appearance)) = self.user.as_ref().map(|u| (u.info.clone(), u.appearance))
        else {
            return Reply::none();
        };
        self.leave_room().await;
        for _ in 0..JOIN_ATTEMPTS {
            let handle = match self.state.registry.get_or_start(room_id) {
                Ok(handle) => handle,
                Err(code) => return Reply::error(code, room_error_text(code)),
            };
            let (out, inbox) = mpsc::channel(OUTBOX_CAPACITY);
            match handle.join(user.clone(), appearance, out).await {
                Ok(Ok(avatar)) => {
                    self.room = Some(InRoom {
                        handle,
                        avatar,
                        inbox,
                    });
                    return Reply::none();
                }
                Ok(Err(code)) => return Reply::error(code, room_error_text(code)),
                Err(RoomGone) => continue,
            }
        }
        Reply::error(ErrorCode::Internal, room_error_text(ErrorCode::Internal))
    }

    async fn leave_room(&mut self) {
        if let Some(room) = self.room.take() {
            let _ = room
                .handle
                .send(RoomCmd::Leave {
                    avatar: room.avatar,
                })
                .await;
        }
    }

    async fn walk_to(&mut self, pos: TilePos) -> Reply {
        if !self.walk_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::WalkTo { avatar, pos })
            .await
    }

    async fn chat(&mut self, text: &str, mode: ChatMode) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        let Some(text) = clean_chat(text) else {
            return Reply::error(
                ErrorCode::BadChat,
                format!(
                    "Een chatbericht heeft 1 tot {} tekens.",
                    pixelplein_protocol::MAX_CHAT_CHARS
                ),
            );
        };
        if !self.chat_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::Chat { avatar, text, mode })
            .await
    }

    async fn gesture(&mut self, kind: GestureKind) -> Reply {
        self.send_to_room(|avatar| RoomCmd::Gesture { avatar, kind })
            .await
    }

    async fn set_appearance(&mut self, appearance: Appearance) -> Reply {
        if !appearance.is_valid() {
            return Reply::error(
                ErrorCode::BadAppearance,
                "Dat uiterlijk bestaat niet.".to_owned(),
            );
        }
        if !self.look_limit.allow(Instant::now()) {
            return too_fast();
        }
        if let Some(user) = self.user.as_mut() {
            user.appearance = appearance;
            if !user.info.guest {
                // Kept for the next visit; the game does not wait for it.
                let db = self.state.db.clone();
                let id = user.info.id;
                tokio::spawn(async move {
                    if let Err(err) = db.save_appearance(id, &appearance).await {
                        tracing::warn!(%err, "uiterlijk opslaan mislukt");
                    }
                });
            }
        }
        if self.room.is_none() {
            // Kept for the next plek.
            return Reply::none();
        }
        self.send_to_room(|avatar| RoomCmd::SetAppearance { avatar, appearance })
            .await
    }

    async fn send_to_room(&mut self, cmd: impl FnOnce(AvatarId) -> RoomCmd) -> Reply {
        let Some(room) = &self.room else {
            return not_in_room();
        };
        if room.handle.send(cmd(room.avatar)).await.is_err() {
            self.room = None;
            return not_in_room();
        }
        Reply::none()
    }
}

fn internal() -> Reply {
    Reply::error(
        ErrorCode::Internal,
        "Er ging iets mis op de server. Probeer het later opnieuw.".to_owned(),
    )
}

fn not_in_room() -> Reply {
    Reply::error(ErrorCode::NotInRoom, "Je bent niet in een plek.".to_owned())
}

fn too_fast() -> Reply {
    Reply::error(
        ErrorCode::RateLimited,
        "Rustig aan! Wacht even voor je opnieuw iets doet.".to_owned(),
    )
}

fn room_error_text(code: ErrorCode) -> String {
    match code {
        ErrorCode::RoomNotFound => "Die plek bestaat niet.",
        ErrorCode::RoomFull => "Deze plek is vol.",
        ErrorCode::RoomLocked => "Deze plek is op slot.",
        _ => "Er ging iets mis op de server.",
    }
    .to_owned()
}

/// Keeps a guest name taken while the session lives. Names are unique
/// without regard to case.
struct NameGuard {
    state: AppState,
    key: String,
}

impl NameGuard {
    fn reserve(state: &AppState, name: &str) -> Option<Self> {
        let key = name.to_ascii_lowercase();
        match state.names.entry(key.clone()) {
            Entry::Occupied(_) => None,
            Entry::Vacant(e) => {
                e.insert(());
                Some(Self {
                    state: state.clone(),
                    key,
                })
            }
        }
    }
}

impl Drop for NameGuard {
    fn drop(&mut self) {
        self.state.names.remove(&self.key);
    }
}
