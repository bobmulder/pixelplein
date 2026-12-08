//! One task per WebSocket connection: reads [`ClientMsg`]s, checks them and
//! passes them on to the Plek the player is in.

use std::sync::atomic::Ordering;
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket};
use dashmap::mapref::entry::Entry;
use pixelplein_protocol::rooms::{
    DEFAULT_ROOM_USERS, MAX_LISTED_ROOMS, MAX_OWN_ROOMS, MAX_SEARCH_CHARS, layout,
    settings_problem, valid_room_name,
};
use pixelplein_protocol::{
    Appearance, AvatarId, ChatMode, ClientMsg, DoorMode, ErrorCode, GestureKind, ItemId,
    PROTOCOL_VERSION, RoomId, RoomSettings, RoomSummary, RoomTab, ServerMsg, TilePos, UserId,
    UserInfo, check_version, decode, encode,
};
use tokio::sync::mpsc;

use crate::AppState;
use crate::knopen::{BuyError, today};
use crate::limits::{RateLimit, clean_chat, valid_guest_name};
use crate::plein::{BUILTIN_ROOMS, Entry as Door, builtin_room};
use crate::room::{OUTBOX_CAPACITY, RoomCmd, RoomEvent, RoomGone, RoomHandle, markt};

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
            Event::Room(Some(RoomEvent::Msg(msg))) => Reply::send(msg),
            Event::Room(Some(RoomEvent::MoveTo { room, arrive })) => {
                session.move_to(room, arrive).await
            }
            Event::Room(None) => {
                // The Plek dropped us because we could not keep up.
                session.room = None;
                Reply {
                    msgs: vec![ServerMsg::Error {
                        code: ErrorCode::Internal,
                        message: "Je verbinding kon het niet bijhouden. Probeer het opnieuw."
                            .to_owned(),
                    }],
                    close: true,
                }
            }
        };
        let mut broken = false;
        for msg in &reply.msgs {
            if socket
                .send(Message::Text(encode(msg).into()))
                .await
                .is_err()
            {
                broken = true;
                break;
            }
        }
        if broken {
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
    Room(Option<RoomEvent>),
}

async fn recv_from_room(room: &mut Option<InRoom>) -> Option<RoomEvent> {
    match room {
        Some(room) => room.inbox.recv().await,
        None => std::future::pending().await,
    }
}

/// What to send back directly, and whether to close afterwards.
struct Reply {
    msgs: Vec<ServerMsg>,
    close: bool,
}

impl Reply {
    fn none() -> Self {
        Self {
            msgs: Vec::new(),
            close: false,
        }
    }

    fn send(msg: ServerMsg) -> Self {
        Self {
            msgs: vec![msg],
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
    list_limit: RateLimit,
    slow_limit: RateLimit,
}

struct LoggedIn {
    info: UserInfo,
    appearance: Appearance,
    _name: NameGuard,
}

struct InRoom {
    handle: RoomHandle,
    avatar: AvatarId,
    inbox: mpsc::Receiver<RoomEvent>,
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
            list_limit: RateLimit::list(),
            slow_limit: RateLimit::slow(),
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
            ClientMsg::JoinRoom { room_id, password } => self.join_room(room_id, password).await,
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
            ClientMsg::ListRooms { tab } => self.list_rooms(tab).await,
            ClientMsg::CreateRoom { name, layout } => self.create_room(name, &layout).await,
            ClientMsg::UpdateRoom { settings } => self.update_room(settings).await,
            ClientMsg::GiveRights { name } => self.set_rights(&name, true).await,
            ClientMsg::TakeRights { name } => self.set_rights(&name, false).await,
            ClientMsg::UseItem { id } => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::UseItem { avatar, id })
                    .await
            }
            ClientMsg::SetItemTarget { id, room_id } => self.set_item_target(id, room_id).await,
            ClientMsg::PlaceOwned { id, pos, rot } => {
                let Some(owner) = self.account() else {
                    return needs_account();
                };
                self.build(|avatar| RoomCmd::PlaceOwned {
                    avatar,
                    owner,
                    id,
                    pos,
                    rot,
                })
                .await
            }
            ClientMsg::Buy { def, key } => self.buy(&def, key).await,
            ClientMsg::ListRugzak => self.list_rugzak().await,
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
                msgs: vec![mismatch.into()],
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
        let mut reply = Reply::send(ServerMsg::Welcome {
            user: info.clone(),
            protocol: PROTOCOL_VERSION,
        });
        match self.state.db.day_bonus(info.id, today()).await {
            Ok((knopen, bonus)) => reply.msgs.push(ServerMsg::Wallet { knopen, bonus }),
            Err(err) => tracing::error!(%err, "dagbonus mislukt"),
        }
        match self.state.db.rugzak(info.id).await {
            Ok(items) => reply.msgs.push(ServerMsg::Rugzak { items }),
            Err(err) => tracing::error!(%err, "rugzak opzoeken mislukt"),
        }
        reply
    }

    /// The account the player is logged in with; `None` for guests.
    fn account(&self) -> Option<UserId> {
        self.user
            .as_ref()
            .filter(|u| !u.info.guest)
            .map(|u| u.info.id)
    }

    async fn buy(&mut self, def: &str, key: u32) -> Reply {
        let Some(user) = self.account() else {
            return needs_account();
        };
        let Some(price) = markt().price(def) else {
            return Reply::error(
                ErrorCode::NotForSale,
                "Dat is niet te koop in de Markt.".to_owned(),
            );
        };
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.buy(user, def, price, key).await {
            Ok(purchase) => Reply {
                msgs: vec![
                    ServerMsg::Bought {
                        key,
                        item: purchase.item,
                    },
                    ServerMsg::Wallet {
                        knopen: purchase.knopen,
                        bonus: 0,
                    },
                ],
                close: false,
            },
            Err(BuyError::NotEnoughKnopen) => Reply::error(
                ErrorCode::NotEnoughKnopen,
                "Daarvoor heb je niet genoeg Knopen.".to_owned(),
            ),
            Err(BuyError::RugzakFull) => Reply::error(
                ErrorCode::NotForSale,
                "Je rugzak is vol. Zet eerst wat spul neer.".to_owned(),
            ),
            Err(BuyError::Db(err)) => {
                tracing::error!(%err, "kopen mislukt");
                internal()
            }
        }
    }

    async fn list_rugzak(&mut self) -> Reply {
        let Some(user) = self.account() else {
            return Reply::send(ServerMsg::Rugzak { items: Vec::new() });
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.rugzak(user).await {
            Ok(items) => Reply::send(ServerMsg::Rugzak { items }),
            Err(err) => {
                tracing::error!(%err, "rugzak opzoeken mislukt");
                internal()
            }
        }
    }

    async fn join_room(&mut self, room_id: RoomId, password: Option<String>) -> Reply {
        self.enter(room_id, password, None).await
    }

    /// Follows a teleport or deurmat to `room_id`. A closed door on the
    /// other side keeps the player where they are.
    async fn move_to(&mut self, room_id: RoomId, arrive: Option<u64>) -> Reply {
        let reply = self.enter(room_id, None, arrive).await;
        match reply.msgs.first() {
            Some(&ServerMsg::Error {
                code: code @ (ErrorCode::RoomLocked | ErrorCode::PasswordNeeded),
                ..
            }) => Reply::error(code, "De deur aan de andere kant is op slot.".to_owned()),
            _ => reply,
        }
    }

    async fn enter(
        &mut self,
        room_id: RoomId,
        password: Option<String>,
        arrive: Option<u64>,
    ) -> Reply {
        let Some((user, appearance)) = self.user.as_ref().map(|u| (u.info.clone(), u.appearance))
        else {
            return Reply::none();
        };
        // The door first: a refused player stays where they are.
        let handle = match self
            .state
            .registry
            .get_or_start(room_id, &self.state.db)
            .await
        {
            Ok(handle) => handle,
            Err(code) => return Reply::error(code, room_error_text(code)),
        };
        match handle.entry(user.id) {
            Door::Free => {}
            Door::Locked => {
                return Reply::error(
                    ErrorCode::RoomLocked,
                    room_error_text(ErrorCode::RoomLocked),
                );
            }
            Door::Password(hash) => {
                let Some(given) = password else {
                    return Reply::error(
                        ErrorCode::PasswordNeeded,
                        "Deze plek heeft een wachtwoord.".to_owned(),
                    );
                };
                if !self.slow_limit.allow(Instant::now()) {
                    return too_fast();
                }
                let right = match hash {
                    Some(hash) => crate::db::verify_password(given, hash)
                        .await
                        .unwrap_or(false),
                    None => false,
                };
                if !right {
                    return Reply::error(
                        ErrorCode::PasswordNeeded,
                        "Dat wachtwoord klopt niet.".to_owned(),
                    );
                }
            }
        }
        self.leave_room().await;
        for _ in 0..JOIN_ATTEMPTS {
            let handle = match self
                .state
                .registry
                .get_or_start(room_id, &self.state.db)
                .await
            {
                Ok(handle) => handle,
                Err(code) => return Reply::error(code, room_error_text(code)),
            };
            let (out, inbox) = mpsc::channel(OUTBOX_CAPACITY);
            match handle.join(user.clone(), appearance, arrive, out).await {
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

    async fn list_rooms(&mut self, tab: RoomTab) -> Reply {
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let registry = &self.state.registry;
        let db = &self.state.db;
        let stored = match &tab {
            RoomTab::Plein => {
                let rooms = BUILTIN_ROOMS
                    .iter()
                    .filter_map(|&id| builtin_room(id))
                    .map(|def| RoomSummary {
                        id: def.info.id,
                        users: registry.users(def.info.id),
                        name: def.info.name,
                        owner: None,
                        max_users: def.info.max_users,
                        door: DoorMode::Open,
                    })
                    .collect();
                return Reply::send(ServerMsg::RoomList { tab, rooms });
            }
            RoomTab::Popular => {
                let busy: Vec<RoomId> = registry
                    .busiest()
                    .into_iter()
                    .map(|(id, _)| id)
                    .filter(|id| !BUILTIN_ROOMS.contains(id))
                    .take(MAX_LISTED_ROOMS)
                    .collect();
                db.rooms_by_ids(&busy).await
            }
            RoomTab::Mine => match self.user.as_ref() {
                Some(user) if !user.info.guest => db.rooms_of(user.info.id, MAX_LISTED_ROOMS).await,
                _ => Ok(Vec::new()),
            },
            RoomTab::Search { query } => {
                let query: String = query.trim().chars().take(MAX_SEARCH_CHARS).collect();
                db.search_rooms(&query, MAX_LISTED_ROOMS).await
            }
        };
        let stored = match stored {
            Ok(rooms) => rooms,
            Err(err) => {
                tracing::error!(%err, "plekken opzoeken mislukt");
                return internal();
            }
        };
        let mut rooms: Vec<RoomSummary> = stored
            .iter()
            .map(|room| room.summary(registry.users(room.id)))
            .collect();
        if tab == RoomTab::Popular {
            rooms.sort_by(|a, b| b.users.cmp(&a.users).then(a.id.cmp(&b.id)));
        }
        Reply::send(ServerMsg::RoomList { tab, rooms })
    }

    async fn create_room(&mut self, name: String, layout_key: &str) -> Reply {
        let Some(owner) = self
            .user
            .as_ref()
            .filter(|u| !u.info.guest)
            .map(|u| u.info.id)
        else {
            return Reply::error(
                ErrorCode::NotLoggedIn,
                "Maak eerst een account om een eigen plek te hebben.".to_owned(),
            );
        };
        let name = name.trim().to_owned();
        if !valid_room_name(&name) {
            return Reply::error(
                ErrorCode::BadSettings,
                "Een plek heet 3 tot 30 tekens.".to_owned(),
            );
        }
        if layout(layout_key).is_none() {
            return Reply::error(
                ErrorCode::BadSettings,
                "Die plattegrond bestaat niet.".to_owned(),
            );
        }
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        let db = &self.state.db;
        match db.count_rooms(owner).await {
            Ok(count) if count >= MAX_OWN_ROOMS => {
                return Reply::error(
                    ErrorCode::TooManyRooms,
                    format!("Je hebt al {MAX_OWN_ROOMS} plekken. Meer kan niet."),
                );
            }
            Ok(_) => {}
            Err(err) => {
                tracing::error!(%err, "plekken tellen mislukt");
                return internal();
            }
        }
        match db
            .create_room(owner, &name, layout_key, DEFAULT_ROOM_USERS)
            .await
        {
            Ok(room) => {
                tracing::info!(room_id = %room.id, owner = %owner, "plek gemaakt");
                Reply::send(ServerMsg::RoomCreated {
                    room: room.summary(0),
                })
            }
            Err(err) => {
                tracing::error!(%err, "plek maken mislukt");
                internal()
            }
        }
    }

    async fn update_room(&mut self, mut settings: RoomSettings) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        settings.name = settings.name.trim().to_owned();
        if let Some(problem) = settings_problem(&settings) {
            return Reply::error(ErrorCode::BadSettings, problem.to_owned());
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let password_hash = match settings.password.take() {
            Some(password) => {
                if !self.slow_limit.allow(Instant::now()) {
                    return too_fast();
                }
                match crate::db::hash_password(password).await {
                    Ok(hash) => Some(hash),
                    Err(err) => {
                        tracing::error!(%err, "wachtwoord hashen mislukt");
                        return internal();
                    }
                }
            }
            None => None,
        };
        self.send_to_room(|avatar| RoomCmd::UpdateSettings {
            avatar,
            settings,
            password_hash,
        })
        .await
    }

    async fn set_rights(&mut self, name: &str, give: bool) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let (user, name) = match self.state.db.user_by_name(name.trim()).await {
            Ok(Some(found)) => found,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::UnknownPlayer,
                    format!(
                        "Er is geen speler met een account die {} heet.",
                        name.trim()
                    ),
                );
            }
            Err(err) => {
                tracing::error!(%err, "speler opzoeken mislukt");
                return internal();
            }
        };
        self.send_to_room(|avatar| RoomCmd::SetRights {
            avatar,
            user,
            name,
            give,
        })
        .await
    }

    async fn set_item_target(&mut self, id: ItemId, target: RoomId) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        let exists = builtin_room(target).is_some()
            || match self.state.db.room(target).await {
                Ok(room) => room.is_some(),
                Err(err) => {
                    tracing::error!(%err, "plek opzoeken mislukt");
                    return internal();
                }
            };
        if !exists {
            return Reply::error(
                ErrorCode::RoomNotFound,
                room_error_text(ErrorCode::RoomNotFound),
            );
        }
        self.send_to_room(|avatar| RoomCmd::SetItemTarget { avatar, id, target })
            .await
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

fn needs_account() -> Reply {
    Reply::error(
        ErrorCode::NotLoggedIn,
        "Daarvoor heb je een account nodig: klik op Inloggen.".to_owned(),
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
        ErrorCode::PasswordNeeded => "Deze plek heeft een wachtwoord.",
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
