//! One task per WebSocket connection: reads [`ClientMsg`]s, checks them and
//! passes them on to the Plek the player is in.

mod deur;
mod moderatie;

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket};
use dashmap::mapref::entry::Entry;
use pixelplein_protocol::buren::{MAX_PRIVATE_CHARS, clean_private};
use pixelplein_protocol::markt::PAY;
use pixelplein_protocol::rooms::{
    DEFAULT_ROOM_USERS, MAX_LISTED_ROOMS, MAX_OWN_ROOMS, MAX_SEARCH_CHARS, layout,
    settings_problem, valid_room_name,
};
use pixelplein_protocol::ruil::MAX_RUIL_ITEMS;
use pixelplein_protocol::{
    Appearance, AvatarId, BuurPlace, BuurRequest, ChatMode, ClientMsg, DoorMode, ErrorCode,
    GestureKind, ItemId, PROTOCOL_VERSION, PrivateMessage, RoomId, RoomSettings, RoomSummary,
    RoomTab, ServerMsg, TilePos, UserId, UserInfo, check_version, decode, encode,
};
use tokio::sync::mpsc;

use crate::AppState;
use crate::buren::{Asked, DIRECT_CAPACITY};
use crate::knopen::{BuyError, today};
use crate::limits::{RateLimit, Repeats, clean_chat, valid_guest_name};
use crate::plein::{BUILTIN_ROOMS, Entry as Door, builtin_room};
use crate::room::{OUTBOX_CAPACITY, RoomCmd, RoomEvent, RoomGone, RoomHandle, markt};
use crate::ruil::{Ruil, Swap};

/// Times a session tries to enter a Plek whose actor is just stopping.
const JOIN_ATTEMPTS: usize = 3;

/// Runs one connection until the client leaves or breaks the rules badly
/// enough to be closed.
pub async fn run(mut socket: WebSocket, state: AppState) {
    let hello_deadline = tokio::time::Instant::now() + state.config.hello_timeout;
    let mut session = Session::new(state);
    loop {
        let waiting_for_hello = session.user.is_none();
        let pay_due = session.pay_due();
        let event = tokio::select! {
            frame = socket.recv() => Event::Frame(frame),
            msg = recv_from_room(&mut session.room) => Event::Room(msg),
            msg = recv_direct(&mut session.direct) => Event::Direct(msg),
            msg = recv_bell(&mut session.ringing) => Event::Bell(msg),
            () = sleep_until(pay_due) => Event::Pay,
            () = tokio::time::sleep_until(hello_deadline), if waiting_for_hello => {
                Event::HelloTimeout
            }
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
            Event::HelloTimeout => Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::NotLoggedIn,
                    message: "Er kwam geen hello-bericht op tijd.".to_owned(),
                }],
                close: true,
            },
            Event::Room(Some(RoomEvent::Msg(msg))) => {
                session.watch_room(&msg);
                Reply::send_or_close(msg)
            }
            Event::Direct(Some(msg)) => {
                session.watch_direct(&msg);
                Reply::send_or_close(msg)
            }
            Event::Direct(None) => {
                session.direct = None;
                Reply::none()
            }
            Event::Pay => session.pay().await,
            Event::Bell(Some(msg)) => session.bell_answered(msg).await,
            Event::Bell(None) => session.bell_gone(),
            Event::Room(Some(RoomEvent::MoveTo { room, arrive })) => {
                session.move_to(room, arrive).await
            }
            Event::Room(None) => {
                // The Plek dropped us because we could not keep up.
                session.room = None;
                session.set_place(None);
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
    session.stop_ringing().await;
    session.leave_room().await;
    session.go_offline().await;
}

enum Event {
    HelloTimeout,
    /// Time for the pay of an account in a plek.
    Pay,
    Frame(Option<Result<Message, axum::Error>>),
    Room(Option<RoomEvent>),
    Direct(Option<ServerMsg>),
    Bell(Option<ServerMsg>),
}

async fn recv_direct(direct: &mut Option<mpsc::Receiver<ServerMsg>>) -> Option<ServerMsg> {
    match direct {
        Some(direct) => direct.recv().await,
        None => std::future::pending().await,
    }
}

async fn sleep_until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn recv_bell(ringing: &mut Option<deur::Ringing>) -> Option<ServerMsg> {
    match ringing {
        Some(ringing) => ringing.answers.recv().await,
        None => std::future::pending().await,
    }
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

    /// Passes a message on, and closes the connection after it if it says
    /// a beheerder banned the player or the account is gone.
    fn send_or_close(msg: ServerMsg) -> Self {
        let close = matches!(
            msg,
            ServerMsg::Error {
                code: ErrorCode::BannedEverywhere | ErrorCode::AccountDeleted,
                ..
            }
        );
        Self {
            msgs: vec![msg],
            close,
        }
    }
}

struct Session {
    state: AppState,
    user: Option<LoggedIn>,
    room: Option<InRoom>,
    /// Messages from other sessions, for players with an account.
    direct: Option<mpsc::Receiver<ServerMsg>>,
    /// The door we rang at, while we wait for it to open.
    ringing: Option<deur::Ringing>,
    /// Our Buren, to tell them when we come, go or move.
    buren: HashSet<UserId>,
    chat_limit: RateLimit,
    walk_limit: RateLimit,
    look_limit: RateLimit,
    build_limit: RateLimit,
    list_limit: RateLimit,
    slow_limit: RateLimit,
    report_limit: RateLimit,
    repeats: Repeats,
    /// When an account in a plek earns its next pay.
    pay_at: tokio::time::Instant,
}

struct LoggedIn {
    info: UserInfo,
    /// A beheerder.
    admin: bool,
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
            direct: None,
            ringing: None,
            buren: HashSet::new(),
            chat_limit: RateLimit::chat(),
            walk_limit: RateLimit::walk(),
            look_limit: RateLimit::appearance(),
            build_limit: RateLimit::build(),
            list_limit: RateLimit::list(),
            slow_limit: RateLimit::slow(),
            report_limit: RateLimit::report(),
            repeats: Repeats::default(),
            pay_at: tokio::time::Instant::now(),
        }
    }

    /// When the next pay is due: only for an account that is in a plek.
    fn pay_due(&self) -> Option<tokio::time::Instant> {
        (self.account().is_some() && self.room.is_some()).then_some(self.pay_at)
    }

    /// Starts counting towards the next pay again if the last count ran
    /// out while we were not in a plek.
    fn count_pay_from_now(&mut self) {
        let now = tokio::time::Instant::now();
        if self.pay_at <= now {
            self.pay_at = now + self.state.config.pay_interval;
        }
    }

    /// Pays an account for its time in a plek, a few times a day.
    async fn pay(&mut self) -> Reply {
        self.pay_at = tokio::time::Instant::now() + self.state.config.pay_interval;
        let Some(user) = self.account() else {
            return Reply::none();
        };
        match self.state.db.pay(user, today()).await {
            Ok(Some(knopen)) => Reply {
                msgs: vec![
                    ServerMsg::Wallet { knopen, bonus: 0 },
                    ServerMsg::Notice {
                        text: format!(
                            "Bedankt voor je bezoek: {PAY} Knopen erbij! Je hebt er nu {knopen}."
                        ),
                    },
                ],
                close: false,
            },
            Ok(None) => Reply::none(),
            Err(err) => {
                tracing::error!(%err, "aanwezigheidsloon mislukt");
                Reply::none()
            }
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
            ClientMsg::JoinRoom { room_id, password } => {
                // Going somewhere else: stop waiting at a door.
                self.stop_ringing().await;
                self.join_room(room_id, password).await
            }
            ClientMsg::LeaveRoom => {
                self.leave_room().await;
                self.set_place(None);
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
            ClientMsg::DeleteRoom { room_id } => self.delete_room(room_id).await,
            ClientMsg::RingBell { room_id } => self.ring_bell(room_id).await,
            ClientMsg::AnswerBell { user, open } => self.answer_bell(user, open).await,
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
            ClientMsg::AskBuur { name } => self.ask_buur(&name).await,
            ClientMsg::AnswerBuur { user, accept } => self.answer_buur(user, accept).await,
            ClientMsg::RemoveBuur { user } => self.remove_buur(user).await,
            ClientMsg::FollowBuur { user } => self.follow_buur(user).await,
            ClientMsg::SendPrivate { to, text } => self.send_private(to, &text).await,
            ClientMsg::RuilAsk { user } => self.ruil_ask(user).await,
            ClientMsg::RuilAnswer { user, accept } => self.ruil_answer(user, accept).await,
            ClientMsg::RuilOffer { items } => self.ruil_offer(items).await,
            ClientMsg::RuilAgree => self.ruil_agree().await,
            ClientMsg::RuilStop => self.ruil_stop().await,
            ClientMsg::Moderate { avatar, action } => self.moderate(avatar, action).await,
            ClientMsg::LiftBan { name } => self.lift_ban(&name).await,
            ClientMsg::Report { avatar, reason } => self.report(avatar, reason).await,
            ClientMsg::GlobalBan { user, days } => self.global_ban(user, days).await,
            ClientMsg::ListReports => self.list_reports().await,
            ClientMsg::HandleReport { id } => self.handle_report(id).await,
            ClientMsg::KleurvlakStart => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::KleurvlakStart { avatar })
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
        if !self.state.config.guests {
            return Reply::error(
                ErrorCode::NotLoggedIn,
                "Op deze server speel je alleen met een account: klik op Inloggen.".to_owned(),
            );
        }
        let Some(name) = guest_name.filter(|n| valid_guest_name(n)) else {
            return Reply::error(
                ErrorCode::BadName,
                "Kies een naam van 3 tot 16 tekens: letters, cijfers, _ of -.".to_owned(),
            );
        };
        if self.state.filter.catches_name(&name) {
            return Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::BadName,
                    message: "Die naam mag niet op Pixelplein. Kies een andere.".to_owned(),
                }],
                // A number behind it does not make it better: stop here.
                close: true,
            };
        }
        if self.state.guest_name_banned(&name) {
            return Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::BannedEverywhere,
                    message: "Een beheerder heeft je verbannen uit Pixelplein.".to_owned(),
                }],
                close: true,
            };
        }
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
            admin: false,
            appearance: Appearance::from_seed(info.id.0),
            _name: guard,
        });
        Reply::send(ServerMsg::Welcome {
            user: info,
            protocol: PROTOCOL_VERSION,
            admin: false,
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
        let admin = account.admin;
        self.user = Some(LoggedIn {
            info: info.clone(),
            admin,
            appearance: account
                .appearance
                .unwrap_or_else(|| Appearance::from_seed(info.id.0)),
            _name: guard,
        });
        let mut reply = Reply::send(ServerMsg::Welcome {
            user: info.clone(),
            protocol: PROTOCOL_VERSION,
            admin,
        });
        match self.state.db.day_bonus(info.id, today()).await {
            Ok((knopen, bonus)) => reply.msgs.push(ServerMsg::Wallet { knopen, bonus }),
            Err(err) => tracing::error!(%err, "dagbonus mislukt"),
        }
        match self.state.db.rugzak(info.id).await {
            Ok(items) => reply.msgs.push(ServerMsg::Rugzak { items }),
            Err(err) => tracing::error!(%err, "rugzak opzoeken mislukt"),
        }
        self.go_online(&info, &mut reply).await;
        reply
    }

    /// Comes online for our Buren: our list of Buren and requests, the
    /// messages that waited for us, and the Buren hear that we are here.
    async fn go_online(&mut self, info: &UserInfo, reply: &mut Reply) {
        let (tx, rx) = mpsc::channel(DIRECT_CAPACITY);
        self.state.presence.arrive(info.id, &info.name, tx);
        self.direct = Some(rx);
        let presence = &self.state.presence;
        let buren = match self.state.db.buren(info.id).await {
            Ok(buren) => buren,
            Err(err) => {
                tracing::error!(%err, "buren opzoeken mislukt");
                Vec::new()
            }
        };
        self.buren = buren.iter().map(|(id, _)| *id).collect();
        let buren = buren
            .into_iter()
            .map(|(id, name)| presence.buur(id, name))
            .collect();
        let requests = match self.state.db.buur_requests(info.id).await {
            Ok(requests) => requests,
            Err(err) => {
                tracing::error!(%err, "burenverzoeken opzoeken mislukt");
                Vec::new()
            }
        };
        reply.msgs.push(ServerMsg::Buren { buren, requests });
        match self.state.db.take_waiting(info.id).await {
            Ok(waiting) => reply
                .msgs
                .extend(waiting.into_iter().map(|msg| ServerMsg::PrivateMsg { msg })),
            Err(err) => tracing::error!(%err, "wachtende berichten opzoeken mislukt"),
        }
        self.tell_buren();
    }

    /// Goes offline for our Buren, and stops our ruil.
    async fn go_offline(&mut self) {
        if let Some((user, name)) = self.account_name() {
            if let Some(ruil) = self.state.ruilen.lock().await.forget(user) {
                let other = ruil.users[1 - ruil.side(user)];
                self.state.presence.send(
                    other,
                    ServerMsg::RuilClosed {
                        reason: format!("{name} is weg. De ruil is gestopt."),
                    },
                );
            }
            self.state.presence.leave(user);
            self.tell_buren();
        }
    }

    /// Asks Buur `other`, in the same Plek, to ruil.
    async fn ruil_ask(&mut self, other: UserId) -> Reply {
        let Some((me, name)) = self.account_name() else {
            return needs_account();
        };
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        if !self.buren.contains(&other) {
            return Reply::error(
                ErrorCode::NoRuil,
                "Je kunt alleen ruilen met een Buur.".to_owned(),
            );
        }
        if let Some(problem) = self.not_together(other) {
            return problem;
        }
        let mut book = self.state.ruilen.lock().await;
        if book.busy(me) || book.busy(other) {
            return ruil_busy();
        }
        book.ask(me, other);
        self.state
            .presence
            .send(other, ServerMsg::RuilAsked { user: me, name });
        Reply::none()
    }

    /// Refuses when `other` is not in the same Plek as we are.
    fn not_together(&self, other: UserId) -> Option<Reply> {
        let presence = &self.state.presence;
        let here = self.account().and_then(|me| presence.place(me));
        let together =
            here.is_some_and(|here| presence.place(other).is_some_and(|p| p.id == here.id));
        (!together).then(|| {
            Reply::error(
                ErrorCode::NoRuil,
                "Ruilen kan alleen met een Buur in dezelfde plek.".to_owned(),
            )
        })
    }

    async fn ruil_answer(&mut self, other: UserId, accept: bool) -> Reply {
        let Some((me, name)) = self.account_name() else {
            return needs_account();
        };
        let mut book = self.state.ruilen.lock().await;
        if !book.take_ask(other, me) {
            return Reply::error(
                ErrorCode::NoRuil,
                "Dat verzoek om te ruilen is er niet meer.".to_owned(),
            );
        }
        let presence = &self.state.presence;
        if !accept {
            presence.send(
                other,
                ServerMsg::RuilClosed {
                    reason: format!("{name} wil nu niet ruilen."),
                },
            );
            return Reply::none();
        }
        if book.busy(me) || book.busy(other) {
            return ruil_busy();
        }
        if let Some(problem) = self.not_together(other) {
            return problem;
        }
        let other_name = match self.state.db.name_of(other).await {
            Ok(Some(name)) => name,
            Ok(None) => return Reply::none(),
            Err(err) => {
                tracing::error!(%err, "naam opzoeken mislukt");
                return internal();
            }
        };
        let ruil = Ruil::new((other, other_name), (me, name));
        presence.send(other, ServerMsg::RuilState { ruil: ruil.view(0) });
        let mine = ruil.view(1);
        book.open(ruil);
        Reply::send(ServerMsg::RuilState { ruil: mine })
    }

    async fn ruil_offer(&mut self, items: Vec<ItemId>) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        let mut wanted = Vec::new();
        for id in items {
            if !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        if wanted.len() > MAX_RUIL_ITEMS {
            return Reply::error(
                ErrorCode::NotForSale,
                format!("Je kunt hoogstens {MAX_RUIL_ITEMS} dingen tegelijk ruilen."),
            );
        }
        let mut book = self.state.ruilen.lock().await;
        if book.of(me).is_none() {
            return no_ruil();
        }
        let rugzak = match self.state.db.rugzak(me).await {
            Ok(rugzak) => rugzak,
            Err(err) => {
                tracing::error!(%err, "rugzak opzoeken mislukt");
                return internal();
            }
        };
        let mut offer = Vec::new();
        for id in wanted {
            match rugzak.iter().find(|item| item.id == id) {
                Some(item) => offer.push(item.clone()),
                None => {
                    return Reply::error(
                        ErrorCode::NotForSale,
                        "Dat zit niet in je rugzak.".to_owned(),
                    );
                }
            }
        }
        let Some(ruil) = book.of(me) else {
            return no_ruil();
        };
        let side = ruil.side(me);
        ruil.offer(side, offer);
        self.state.presence.send(
            ruil.users[1 - side],
            ServerMsg::RuilState {
                ruil: ruil.view(1 - side),
            },
        );
        Reply::send(ServerMsg::RuilState {
            ruil: ruil.view(side),
        })
    }

    async fn ruil_agree(&mut self) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        let mut book = self.state.ruilen.lock().await;
        let Some(ruil) = book.of(me) else {
            return no_ruil();
        };
        let side = ruil.side(me);
        let other = ruil.users[1 - side];
        if !ruil.agree(side) {
            self.state.presence.send(
                other,
                ServerMsg::RuilState {
                    ruil: ruil.view(1 - side),
                },
            );
            return Reply::send(ServerMsg::RuilState {
                ruil: ruil.view(side),
            });
        }
        // Both confirmed: swap, and the ruil is over either way.
        let Some(ruil) = book.close(me) else {
            return no_ruil();
        };
        let ids = |side: usize| -> Vec<ItemId> { ruil.offers[side].iter().map(|i| i.id).collect() };
        let (a_items, b_items) = (ids(0), ids(1));
        let swap = self
            .state
            .db
            .ruil_swap(ruil.users[0], &a_items, ruil.users[1], &b_items)
            .await;
        let outcome = match swap {
            Ok(Swap::Done { a_got, b_got }) => {
                tracing::info!(a = %ruil.users[0], b = %ruil.users[1], "geruild");
                [
                    ServerMsg::RuilDone {
                        gave: a_items,
                        got: a_got,
                    },
                    ServerMsg::RuilDone {
                        gave: b_items,
                        got: b_got,
                    },
                ]
            }
            Ok(Swap::Vanished) => {
                let reason = "Er is spul uit de ruil verdwenen. Er is niets geruild.".to_owned();
                [
                    ServerMsg::RuilClosed {
                        reason: reason.clone(),
                    },
                    ServerMsg::RuilClosed { reason },
                ]
            }
            Ok(Swap::Full) => {
                let reason = "Een rugzak zou te vol worden. Er is niets geruild.".to_owned();
                [
                    ServerMsg::RuilClosed {
                        reason: reason.clone(),
                    },
                    ServerMsg::RuilClosed { reason },
                ]
            }
            Err(err) => {
                tracing::error!(%err, "ruilen mislukt");
                let reason = "Het ruilen is mislukt. Er is niets geruild.".to_owned();
                [
                    ServerMsg::RuilClosed {
                        reason: reason.clone(),
                    },
                    ServerMsg::RuilClosed { reason },
                ]
            }
        };
        let [for_a, for_b] = outcome;
        let (mine, theirs) = if side == 0 {
            (for_a, for_b)
        } else {
            (for_b, for_a)
        };
        self.state.presence.send(other, theirs);
        Reply::send(mine)
    }

    async fn ruil_stop(&mut self) -> Reply {
        let Some((me, name)) = self.account_name() else {
            return needs_account();
        };
        let Some(ruil) = self.state.ruilen.lock().await.close(me) else {
            return no_ruil();
        };
        self.state.presence.send(
            ruil.users[1 - ruil.side(me)],
            ServerMsg::RuilClosed {
                reason: format!("{name} stopte de ruil."),
            },
        );
        Reply::send(ServerMsg::RuilClosed {
            reason: "Je stopte de ruil.".to_owned(),
        })
    }

    /// Tells our Buren who are online how we are now: online or not, and
    /// where.
    fn tell_buren(&self) {
        let Some(me) = self.user.as_ref().filter(|u| !u.info.guest) else {
            return;
        };
        let presence = &self.state.presence;
        let buur = presence.buur(me.info.id, me.info.name.clone());
        for &other in &self.buren {
            presence.send(other, ServerMsg::BuurChanged { buur: buur.clone() });
        }
    }

    /// We are in another Plek now, or in none.
    fn set_place(&mut self, place: Option<BuurPlace>) {
        if let Some(user) = self.account()
            && self.state.presence.set_place(user, place)
        {
            self.tell_buren();
        }
    }

    /// Notices from the Plek's messages where we are.
    fn watch_room(&mut self, msg: &ServerMsg) {
        if let ServerMsg::RoomSnapshot { room, .. } | ServerMsg::RoomUpdated { room } = msg {
            self.set_place(Some(BuurPlace {
                id: room.id,
                name: room.name.clone(),
            }));
        }
    }

    /// Keeps our list of Buren up to date with what other sessions tell.
    fn watch_direct(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::BuurChanged { buur } => {
                self.buren.insert(buur.user);
            }
            ServerMsg::BuurRemoved { user } => {
                self.buren.remove(user);
            }
            _ => {}
        }
    }

    /// Our name, for players with an account.
    fn account_name(&self) -> Option<(UserId, String)> {
        self.user
            .as_ref()
            .filter(|u| !u.info.guest)
            .map(|u| (u.info.id, u.info.name.clone()))
    }

    /// We and `other` are Buren now: both sides hear it.
    fn became_buren(&mut self, other: UserId, name: String) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return Reply::none();
        };
        self.buren.insert(other);
        let presence = &self.state.presence;
        presence.send(
            other,
            ServerMsg::BuurChanged {
                buur: presence.buur(me, my_name),
            },
        );
        Reply::send(ServerMsg::BuurChanged {
            buur: presence.buur(other, name),
        })
    }

    async fn ask_buur(&mut self, name: &str) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let (other, name) = match self.state.db.user_by_name(name).await {
            Ok(Some(found)) => found,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::UnknownPlayer,
                    format!("Er is geen speler met een account die {name} heet."),
                );
            }
            Err(err) => {
                tracing::error!(%err, "speler opzoeken mislukt");
                return internal();
            }
        };
        if other == me {
            return Reply::error(
                ErrorCode::NotBuren,
                "Je kunt niet je eigen Buur zijn.".to_owned(),
            );
        }
        match self.state.db.ask_buur(me, other).await {
            Ok(Asked::Waiting) => {
                self.state.presence.send(
                    other,
                    ServerMsg::BuurRequested {
                        request: BuurRequest {
                            user: me,
                            name: my_name,
                        },
                    },
                );
                Reply::send(ServerMsg::BuurAsked { name })
            }
            Ok(Asked::Buren | Asked::AlreadyBuren) => self.became_buren(other, name),
            Ok(Asked::TooMany) => Reply::error(
                ErrorCode::TooManyBuren,
                format!("Jij of {name} heeft al zoveel Buren of verzoeken als mag."),
            ),
            Err(err) => {
                tracing::error!(%err, "burenverzoek mislukt");
                internal()
            }
        }
    }

    async fn answer_buur(&mut self, other: UserId, accept: bool) -> Reply {
        let Some((me, _)) = self.account_name() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let answered = match self.state.db.answer_buur(me, other, accept).await {
            Ok(answered) => answered,
            Err(err) => {
                tracing::error!(%err, "burenverzoek beantwoorden mislukt");
                return internal();
            }
        };
        match answered {
            None => Reply::error(
                ErrorCode::NotBuren,
                "Dat verzoek is er niet meer.".to_owned(),
            ),
            Some(true) => {
                let name = match self.state.db.name_of(other).await {
                    Ok(Some(name)) => name,
                    Ok(None) => return Reply::none(),
                    Err(err) => {
                        tracing::error!(%err, "naam opzoeken mislukt");
                        return internal();
                    }
                };
                self.became_buren(other, name)
            }
            Some(false) if accept => Reply::error(
                ErrorCode::TooManyBuren,
                "Jij of de ander heeft al zoveel Buren als mag.".to_owned(),
            ),
            Some(false) => Reply::none(),
        }
    }

    async fn remove_buur(&mut self, other: UserId) -> Reply {
        let Some((me, _)) = self.account_name() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.remove_buur(me, other).await {
            Ok(true) => {
                self.buren.remove(&other);
                self.state
                    .presence
                    .send(other, ServerMsg::BuurRemoved { user: me });
                Reply::send(ServerMsg::BuurRemoved { user: other })
            }
            Ok(false) => not_buren(),
            Err(err) => {
                tracing::error!(%err, "buur weghalen mislukt");
                internal()
            }
        }
    }

    async fn follow_buur(&mut self, other: UserId) -> Reply {
        if !self.buren.contains(&other) {
            return not_buren();
        }
        let Some(place) = self.state.presence.place(other) else {
            return Reply::error(
                ErrorCode::BuurAway,
                "Je Buur is nu niet in een plek.".to_owned(),
            );
        };
        let Some(me) = self.account() else {
            return needs_account();
        };
        if self.room.is_some()
            && self
                .state
                .presence
                .place(me)
                .is_some_and(|p| p.id == place.id)
        {
            return Reply::none();
        }
        self.enter(place.id, None, None).await
    }

    async fn send_private(&mut self, to: UserId, text: &str) -> Reply {
        let Some((me, _)) = self.account_name() else {
            return needs_account();
        };
        if !self.buren.contains(&to) {
            return not_buren();
        }
        let Some(text) = clean_private(text) else {
            return Reply::error(
                ErrorCode::BadChat,
                format!("Een bericht is 1 tot {MAX_PRIVATE_CHARS} tekens lang."),
            );
        };
        if !self.chat_limit.allow(Instant::now()) {
            return too_fast();
        }
        if !self.repeats.allow(Instant::now(), &text) {
            return Reply::error(
                ErrorCode::RateLimited,
                "Dat zei je net al. Zeg eens iets anders.".to_owned(),
            );
        }
        let text = self.state.filter.censor(&text);
        let msg = PrivateMessage {
            from: me,
            to,
            text,
            sent_at: crate::db::unix_now(),
        };
        let delivered = self
            .state
            .presence
            .send(to, ServerMsg::PrivateMsg { msg: msg.clone() });
        match self.state.db.store_private(&msg, delivered).await {
            Ok(true) => Reply::send(ServerMsg::PrivateMsg { msg }),
            Ok(false) => Reply::error(
                ErrorCode::BuurAway,
                "Er wachten al te veel berichten op je Buur. Probeer het later nog eens."
                    .to_owned(),
            ),
            Err(err) => {
                tracing::error!(%err, "bericht bewaren mislukt");
                if delivered {
                    Reply::send(ServerMsg::PrivateMsg { msg })
                } else {
                    internal()
                }
            }
        }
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
            Door::Banned => {
                return Reply::error(
                    ErrorCode::Banned,
                    "De eigenaar heeft je uit deze plek verbannen.".to_owned(),
                );
            }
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
                    self.count_pay_from_now();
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
        if self.state.filter.catches_name(&name) {
            return bad_room_name();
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
        if self.state.filter.catches_name(&settings.name) {
            return bad_room_name();
        }
        settings.description = self.state.filter.censor(&settings.description);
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
        if !self.repeats.allow(Instant::now(), &text) {
            return Reply::error(
                ErrorCode::RateLimited,
                "Dat zei je net al. Zeg eens iets anders.".to_owned(),
            );
        }
        let text = self.state.filter.censor(&text);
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

fn no_ruil() -> Reply {
    Reply::error(ErrorCode::NoRuil, "Je bent niet aan het ruilen.".to_owned())
}

fn ruil_busy() -> Reply {
    Reply::error(
        ErrorCode::NoRuil,
        "Een van jullie is al aan het ruilen.".to_owned(),
    )
}

fn not_buren() -> Reply {
    Reply::error(ErrorCode::NotBuren, "Dat is niet je Buur.".to_owned())
}

fn not_in_room() -> Reply {
    Reply::error(ErrorCode::NotInRoom, "Je bent niet in een plek.".to_owned())
}

fn bad_room_name() -> Reply {
    Reply::error(
        ErrorCode::BadSettings,
        "Die naam mag niet op Pixelplein. Kies een andere.".to_owned(),
    )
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
