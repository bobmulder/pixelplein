//! One task per WebSocket connection: reads [`ClientMsg`]s, checks them and
//! passes them on to the Plek the player is in.

mod blokkeren;
mod dagopdracht;
mod deur;
mod dier;
mod flags;
mod gastenboek;
mod kaartje;
mod moderatie;
mod spaarpad;
mod tekening;
mod uitnodigen;
mod verdiensten;

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket};
use dashmap::mapref::entry::Entry;
use pixelplein_protocol::buren::{MAX_PRIVATE_CHARS, clean_private};
use pixelplein_protocol::dagopdracht::OpdrachtKind;
use pixelplein_protocol::markt::PAY;
use pixelplein_protocol::patroon;
use pixelplein_protocol::rooms::{
    DEFAULT_ROOM_USERS, MAX_FAVORITES, MAX_LISTED_ROOMS, MAX_OWN_ROOMS, MAX_REMEMBERED_VISITS,
    MAX_SEARCH_CHARS, MIN_FREQUENT_VISITS, check_drawn_layout, layout, settings_problem,
    valid_room_name,
};
use pixelplein_protocol::ruil::MAX_RUIL_ITEMS;
use pixelplein_protocol::{
    Appearance, AvatarId, BuurPlace, BuurRequest, ChatMode, ClientMsg, DoorMode, ErrorCode,
    GestureKind, ItemId, PLEIN_ID, PROTOCOL_VERSION, PrivateMessage, RoomId, RoomSettings,
    RoomSummary, RoomTab, ServerMsg, TilePos, UserId, UserInfo, check_version, decode, encode,
};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{mpsc, oneshot, watch};

use crate::AppState;
use crate::automod::Strike;
use crate::buren::{Asked, DIRECT_CAPACITY};
use crate::flags::Standen;
use crate::knopen::{BuyError, today};
use crate::limits::{RateLimit, Repeats, clean_chat};
use crate::patronen::KoopFout;
use crate::plein::{BUILTIN_ROOMS, Entry as Door, builtin_room};
use crate::room::{OUTBOX_CAPACITY, RoomCmd, RoomEvent, RoomGone, RoomHandle, markt};
use crate::ruil::{Ruil, Swap};
use crate::store::{AddFavorite, StoredRoom};
use pixelplein_tekst::{Tekst, tekst};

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
            () = recv_kick(&mut session.kicked) => Event::Kicked,
            Ok(()) = session.flags_rx.changed(), if !waiting_for_hello => Event::Flags,
        };
        let reply = match event {
            Event::Frame(Some(Ok(Message::Text(_) | Message::Binary(_))))
                if !session.msg_limit.allow(Instant::now()) =>
            {
                tracing::warn!("verbinding gesloten: te veel berichten");
                Reply {
                    msgs: vec![ServerMsg::Error {
                        code: ErrorCode::RateLimited,
                        message: Tekst::RustigWachtEvenOpnieuw.tekst().to_owned(),
                    }],
                    close: true,
                }
            }
            Event::Frame(Some(Ok(Message::Text(text)))) => {
                match decode::<ClientMsg>(text.as_str()) {
                    Ok(msg) => session.handle(msg).await,
                    Err(err) => {
                        tracing::debug!("onbegrijpelijk bericht: {err}");
                        Reply::error(
                            ErrorCode::BadMessage,
                            Tekst::BerichtBegrijptServer.tekst().to_owned(),
                        )
                    }
                }
            }
            Event::Frame(Some(Ok(Message::Binary(_)))) => Reply::error(
                ErrorCode::BadMessage,
                Tekst::BerichtBegrijptServer.tekst().to_owned(),
            ),
            // axum answers pings itself.
            Event::Frame(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => Reply::none(),
            Event::Frame(Some(Ok(Message::Close(_)) | Err(_)) | None) => break,
            Event::Kicked => Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::BadName,
                    message: Tekst::EldersIngelogdHierUit.tekst().to_owned(),
                }],
                close: true,
            },
            Event::HelloTimeout => Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::NotLoggedIn,
                    message: Tekst::KwamGeenHelloBericht.tekst().to_owned(),
                }],
                close: true,
            },
            Event::Room(Some(RoomEvent::Msg(msg))) => {
                let bezoek = session.watch_room(&msg);
                let mut reply = if session.hides(&msg) {
                    Reply::none()
                } else {
                    Reply::send_or_close(msg)
                };
                if bezoek {
                    let opdracht = session.opdracht(OpdrachtKind::BezoekPlek).await;
                    reply.msgs.extend(opdracht.msgs);
                }
                reply
            }
            Event::Room(Some(RoomEvent::Opdracht(kind))) => session.opdracht(kind).await,
            Event::Direct(Some(msg)) => {
                session.watch_direct(&msg);
                if session.hides(&msg) {
                    Reply::none()
                } else {
                    Reply::send_or_close(msg)
                }
            }
            Event::Direct(None) => {
                session.direct = None;
                Reply::none()
            }
            Event::Pay => session.pay().await,
            Event::Flags => match session.flags_bericht() {
                Some(msg) => Reply::send(msg),
                None => Reply::none(),
            },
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
                        message: Tekst::VerbindingKonBijhoudenProbeer.tekst().to_owned(),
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
    Kicked,
    /// Een beheerder zette een feature flag om.
    Flags,
    Frame(Option<Result<Message, axum::Error>>),
    Room(Option<RoomEvent>),
    Direct(Option<ServerMsg>),
    Bell(Option<ServerMsg>),
}

/// Waits until another login takes this account over; never without one.
async fn recv_kick(kicked: &mut Option<oneshot::Receiver<()>>) {
    match kicked {
        Some(rx) => {
            // A dropped sender also means: someone else has the name now.
            let _ = rx.await;
            *kicked = None;
        }
        None => std::future::pending().await,
    }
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
    /// Wie we hebben geblokkeerd: hun chat, berichten en verzoeken laten
    /// we weg.
    blocked: HashSet<UserId>,
    /// Bij welk account elke avatar in onze plek hoort.
    room_users: HashMap<AvatarId, UserId>,
    chat_limit: RateLimit,
    walk_limit: RateLimit,
    look_limit: RateLimit,
    build_limit: RateLimit,
    buy_limit: RateLimit,
    list_limit: RateLimit,
    slow_limit: RateLimit,
    report_limit: RateLimit,
    read_limit: RateLimit,
    draw_limit: RateLimit,
    gesture_limit: RateLimit,
    join_limit: RateLimit,
    invite_limit: RateLimit,
    /// All messages of this connection.
    msg_limit: RateLimit,
    repeats: Repeats,
    /// When an account in a plek earns its next pay.
    pay_at: tokio::time::Instant,
    /// Fires when the same account logs in somewhere else: the newest
    /// login wins, so a reloaded page never waits for its old self.
    kicked: Option<oneshot::Receiver<()>>,
    /// Dagopdrachten die al gehaald zijn of niet meetellen, per dag: die
    /// hoeven niet opnieuw naar de database.
    gehaald: HashSet<(i64, OpdrachtKind)>,
    /// Hoort wanneer een feature flag verandert.
    flags_rx: watch::Receiver<Standen>,
    /// Wat we de client het laatst over de flags vertelden.
    flags_gestuurd: Option<pixelplein_protocol::ActieveFlags>,
    /// Tellers die op een pad niet (meer) verder kunnen: niet op dat pad,
    /// of het laatste niveau al gehaald. Die hoeven niet naar de database.
    pad_vol: HashSet<(pixelplein_protocol::Pad, pixelplein_protocol::Teller)>,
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
        let flags_rx = state.flags.subscribe();
        Self {
            flags_rx,
            flags_gestuurd: None,
            state,
            user: None,
            room: None,
            direct: None,
            ringing: None,
            buren: HashSet::new(),
            blocked: HashSet::new(),
            room_users: HashMap::new(),
            chat_limit: RateLimit::chat(),
            walk_limit: RateLimit::walk(),
            look_limit: RateLimit::appearance(),
            build_limit: RateLimit::build(),
            buy_limit: RateLimit::buy(),
            list_limit: RateLimit::list(),
            slow_limit: RateLimit::slow(),
            report_limit: RateLimit::report(),
            read_limit: RateLimit::read(),
            draw_limit: RateLimit::draw(),
            gesture_limit: RateLimit::gesture(),
            join_limit: RateLimit::join(),
            invite_limit: RateLimit::invite(),
            msg_limit: RateLimit::messages(),
            repeats: Repeats::default(),
            pay_at: tokio::time::Instant::now(),
            kicked: None,
            gehaald: HashSet::new(),
            pad_vol: HashSet::new(),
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
                        text: tekst!(BedanktBezoekKnopenErbij, pay = PAY, knopen),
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
        crate::inzicht::count_message();
        // Een functie die uit staat, weigeren we voor alles.
        if self.user.is_some()
            && let Some(flag) = flags::flag_voor(&msg)
            && !self.flag_aan(flag)
        {
            return flags::staat_uit(flag);
        }
        match msg {
            ClientMsg::Hello { version, token } => self.hello(version, token).await,
            ClientMsg::Ping { nonce } => Reply::send(ServerMsg::Pong { nonce }),
            _ if self.user.is_none() => Reply::error(
                ErrorCode::NotLoggedIn,
                Tekst::StuurEerstHelloBericht.tekst().to_owned(),
            ),
            ClientMsg::Flag { flag, stand } => self.zet_flag(&flag, stand).await,
            ClientMsg::JoinRoom { room_id, password } => {
                if !self.join_limit.allow(Instant::now()) {
                    return too_fast();
                }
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
            ClientMsg::PickupAll => self.build(|avatar| RoomCmd::PickupAll { avatar }).await,
            ClientMsg::ListRooms { tab } => self.list_rooms(tab).await,
            ClientMsg::SetFavorite { room_id, favorite } => {
                self.set_favorite(room_id, favorite).await
            }
            ClientMsg::RandomRoom => {
                if !self.join_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.stop_ringing().await;
                self.random_room().await
            }
            ClientMsg::CreateRoom { name, layout } => self.create_room(name, &layout).await,
            ClientMsg::UpdateRoom { settings } => self.update_room(settings).await,
            ClientMsg::SaveLayout { layout } => self.save_layout(&layout).await,
            ClientMsg::GiveRights { name } => self.set_rights(&name, true).await,
            ClientMsg::TakeRights { name } => self.set_rights(&name, false).await,
            ClientMsg::AddGuest { name } => self.set_guest(&name, true).await,
            ClientMsg::RemoveGuest { name } => self.set_guest(&name, false).await,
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
            ClientMsg::BotBewaar { item, instellingen } => {
                self.bot_bewaar(item, instellingen).await
            }
            ClientMsg::Graveer { item, tekst } => self.graveer(item, &tekst).await,
            ClientMsg::SetItemTarget { id, room_id } => self.set_item_target(id, room_id).await,
            ClientMsg::Draw { id, dots } => self.draw(id, dots).await,
            ClientMsg::WipeDrawing { id } => self.wipe_drawing(id).await,
            ClientMsg::ReportDrawing { id } => self.report_drawing(id).await,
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
            ClientMsg::KoopPatroon { patroon, key } => self.koop_patroon(&patroon, key).await,
            ClientMsg::Aantrekken { item } => self.aantrekken(item).await,
            ClientMsg::ListRugzak => self.list_rugzak().await,
            ClientMsg::ListDagopdrachten => self.list_dagopdrachten().await,
            ClientMsg::ListVerdiensten => self.list_verdiensten().await,
            ClientMsg::ListSpaarpad => self.list_spaarpad().await,
            ClientMsg::AskBuur { name } => self.ask_buur(&name).await,
            ClientMsg::AnswerBuur { user, accept } => self.answer_buur(user, accept).await,
            ClientMsg::RemoveBuur { user } => self.remove_buur(user).await,
            ClientMsg::FollowBuur { user } => self.follow_buur(user).await,
            ClientMsg::Invite { user } => self.invite(user).await,
            ClientMsg::SendPrivate { to, text } => self.send_private(to, &text).await,
            ClientMsg::ChatHistory { with, before } => self.chat_history(with, before).await,
            ClientMsg::ChatRead { with, upto } => self.chat_read(with, upto).await,
            ClientMsg::ReportChat { with, reason } => self.report_chat(with, reason).await,
            ClientMsg::Block { user } => self.block(user).await,
            ClientMsg::Unblock { user } => self.unblock(user).await,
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
            ClientMsg::Kaartje { user } => self.kaartje(user).await,
            ClientMsg::SetZin { zin } => self.set_zin(&zin).await,
            ClientMsg::GeefPluim { user } => self.geef_pluim(user).await,
            ClientMsg::Gastenboek => self.gastenboek().await,
            ClientMsg::WriteGastenboek { text } => self.write_gastenboek(&text).await,
            ClientMsg::WipeGastenboek { id } => self.wipe_gastenboek(id).await,
            ClientMsg::ReportGastenboek { id, reason } => self.report_gastenboek(id, reason).await,
            ClientMsg::BuyDier { look, naam, key } => self.buy_dier(look, &naam, key).await,
            ClientMsg::ListDieren => self.list_dieren().await,
            ClientMsg::TakeDier { id } => self.take_dier(id).await,
            ClientMsg::CommandDier { id, commando } => self.command_dier(id, commando).await,
            ClientMsg::StrokeDier { id } => self.stroke_dier(id).await,
            ClientMsg::RijDier { id } => self.rij_dier(id).await,
            ClientMsg::FeedDier { id, voer } => self.feed_dier(id, voer).await,
            ClientMsg::BuyVoer { voer, key } => self.buy_voer(voer, key).await,
            ClientMsg::ZetDier { id } => self.zet_dier(id).await,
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
            ClientMsg::StoelendansStart => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::StoelendansStart { avatar })
                    .await
            }
            ClientMsg::QuizStart => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::QuizStart { avatar })
                    .await
            }
            ClientMsg::DiveQueue { join } => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::DiveQueue { avatar, join })
                    .await
            }
            ClientMsg::Dive { moves } => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::Dive { avatar, moves })
                    .await
            }
            ClientMsg::DiveScore { score } => {
                if self.room.is_none() {
                    return not_in_room();
                }
                if !self.build_limit.allow(Instant::now()) {
                    return too_fast();
                }
                self.send_to_room(|avatar| RoomCmd::DiveScore { avatar, score })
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

    async fn hello(&mut self, version: u32, token: Option<String>) -> Reply {
        if let Err(mismatch) = check_version(version) {
            return Reply {
                msgs: vec![mismatch.into()],
                close: true,
            };
        }
        if self.user.is_some() {
            return Reply::error(
                ErrorCode::NotLoggedIn,
                Tekst::BentAlBinnenHello.tekst().to_owned(),
            );
        }
        match token {
            Some(token) => self.hello_account(&token).await,
            // Only players with an account come in.
            None => Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::NotLoggedIn,
                    message: Tekst::LogInOfMaakAccount.tekst().to_owned(),
                }],
                close: true,
            },
        }
    }

    /// Logs in with the session token of an account.
    async fn hello_account(&mut self, token: &str) -> Reply {
        let account = match self.state.db.account_for_token(token).await {
            Ok(Some(account)) => account,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::BadToken,
                    Tekst::SessieVerlopenLogOpnieuw.tekst().to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "token opzoeken mislukt");
                return internal();
            }
        };
        let Some((guard, kicked)) = NameGuard::take_over(&self.state, &account.name).await else {
            return Reply {
                msgs: vec![ServerMsg::Error {
                    code: ErrorCode::BadName,
                    message: Tekst::BentAlErgensAnders.tekst().to_owned(),
                }],
                close: true,
            };
        };
        self.kicked = Some(kicked);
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
        reply.msgs.extend(self.flags_bericht());
        match self.state.db.day_bonus(info.id, today()).await {
            Ok((knopen, bonus)) => reply.msgs.push(ServerMsg::Wallet { knopen, bonus }),
            Err(err) => tracing::error!(%err, "dagbonus mislukt"),
        }
        reply.msgs.extend(self.dagopdrachten_lijst().await);
        reply.msgs.extend(self.spaarpad_lijst().await);
        match self.state.db.rugzak(info.id).await {
            Ok(items) => reply.msgs.push(ServerMsg::Rugzak { items }),
            Err(err) => tracing::error!(%err, "rugzak opzoeken mislukt"),
        }
        match self.state.db.patronen(info.id).await {
            Ok(patronen) => reply.msgs.push(ServerMsg::Patronen { patronen }),
            Err(err) => tracing::error!(%err, "patronen opzoeken mislukt"),
        }
        match self.state.db.kledingkast(info.id).await {
            Ok(stukken) => reply.msgs.push(ServerMsg::Kledingkast { stukken }),
            Err(err) => tracing::error!(%err, "kledingkast opzoeken mislukt"),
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
        let block_list = self.load_blocked().await;
        // Verzoeken van wie we blokkeerden, zijn al weg; voor de zekerheid.
        let requests = requests
            .into_iter()
            .filter(|r| !self.blocked.contains(&r.user))
            .collect();
        reply.msgs.push(ServerMsg::Buren { buren, requests });
        reply.msgs.push(block_list);
        match self.state.db.chats(info.id).await {
            Ok(mut chats) => {
                chats.retain(|c| !self.blocked.contains(&c.with));
                reply.msgs.push(ServerMsg::Chats { chats });
            }
            Err(err) => tracing::error!(%err, "gesprekken opzoeken mislukt"),
        }
        match self.state.db.take_waiting(info.id).await {
            Ok(waiting) => reply.msgs.extend(
                waiting
                    .into_iter()
                    .filter(|msg| !self.blocked.contains(&msg.from))
                    .map(|msg| ServerMsg::PrivateMsg { msg }),
            ),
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
                        reason: tekst!(WegRuilGestopt, name),
                    },
                );
            }
            self.state.presence.leave(user);
            self.tell_buren();
        }
    }

    /// Asks `other`, a player with an account in the same Plek, to ruil.
    async fn ruil_ask(&mut self, other: UserId) -> Reply {
        let Some((me, name)) = self.account_name() else {
            return needs_account();
        };
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        if other == me {
            return Reply::error(
                ErrorCode::NoRuil,
                Tekst::RuilenNietMetJezelf.tekst().to_owned(),
            );
        }
        if let Some(problem) = self.not_together(other).or_else(|| self.no_trade_here()) {
            return problem;
        }
        if self.blocked.contains(&other) {
            return Reply::error(
                ErrorCode::NoRuil,
                Tekst::EerstDeblokkeren.tekst().to_owned(),
            );
        }
        // Wie ons blokkeerde, hoort de vraag niet; wij merken daar niets van.
        if self.blocked_by(other).await {
            return Reply::none();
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

    /// Refuses when the owner of the Plek we are in turned ruilen off.
    fn no_trade_here(&self) -> Option<Reply> {
        let off = self
            .room
            .as_ref()
            .is_some_and(|room| !room.handle.trade_allowed());
        off.then(|| {
            Reply::error(
                ErrorCode::NoRuil,
                Tekst::RuilenKanHierNiet.tekst().to_owned(),
            )
        })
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
                Tekst::RuilenAlleenDezelfdePlek.tekst().to_owned(),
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
                Tekst::VerzoekRuilenMeer.tekst().to_owned(),
            );
        }
        let presence = &self.state.presence;
        if !accept {
            presence.send(
                other,
                ServerMsg::RuilClosed {
                    reason: tekst!(WilNuRuilen, name),
                },
            );
            return Reply::none();
        }
        if book.busy(me) || book.busy(other) {
            return ruil_busy();
        }
        if let Some(problem) = self.not_together(other).or_else(|| self.no_trade_here()) {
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
                tekst!(KuntHoogstensDingenTegelijk, MAX_RUIL_ITEMS),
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
                        Tekst::ZitRugzak.tekst().to_owned(),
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
                let reason = Tekst::SpulRuilVerdwenenNiets.tekst().to_owned();
                [
                    ServerMsg::RuilClosed {
                        reason: reason.clone(),
                    },
                    ServerMsg::RuilClosed { reason },
                ]
            }
            Ok(Swap::Full) => {
                let reason = Tekst::RugzakZouVolWorden.tekst().to_owned();
                [
                    ServerMsg::RuilClosed {
                        reason: reason.clone(),
                    },
                    ServerMsg::RuilClosed { reason },
                ]
            }
            Err(err) => {
                tracing::error!(%err, "ruilen mislukt");
                let reason = Tekst::RuilenMisluktNietsGeruild.tekst().to_owned();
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
                reason: tekst!(StopteRuil, name),
            },
        );
        Reply::send(ServerMsg::RuilClosed {
            reason: Tekst::JeStopteRuil.tekst().to_owned(),
        })
    }

    /// Tells our Buren who are online how we are now: online or not, and
    /// where.
    fn tell_buren(&self) {
        let Some(me) = self.user.as_ref() else {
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
    /// Returns whether we just came into a plek of another player, which
    /// can be a dagopdracht.
    fn watch_room(&mut self, msg: &ServerMsg) -> bool {
        self.track_avatars(msg);
        if let ServerMsg::RoomSnapshot { room, .. } | ServerMsg::RoomUpdated { room } = msg {
            self.set_place(Some(BuurPlace {
                id: room.id,
                name: room.name.clone(),
            }));
        }
        matches!(msg, ServerMsg::RoomSnapshot { room, .. } if room.owner.is_some() && !room.is_owner)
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
        self.user.as_ref().map(|u| (u.info.id, u.info.name.clone()))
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
                    tekst!(GeenSpelerAccountHeet, name),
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
                Tekst::KuntEigenVriendZijn.tekst().to_owned(),
            );
        }
        if self.blocked.contains(&other) {
            return Reply::error(
                ErrorCode::NotBuren,
                Tekst::EerstDeblokkeren.tekst().to_owned(),
            );
        }
        // Wie ons blokkeerde, krijgt geen verzoek; wij zien wat we altijd zien.
        if self.blocked_by(other).await {
            return Reply::send(ServerMsg::BuurAsked { name });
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
            Ok(Asked::TooMany) => {
                Reply::error(ErrorCode::TooManyBuren, tekst!(JijHeeftAlZoveel, name))
            }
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
            None => Reply::error(ErrorCode::NotBuren, Tekst::VerzoekMeer.tekst().to_owned()),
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
                Tekst::JijAnderHeeftAl.tekst().to_owned(),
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
            return Reply::error(ErrorCode::BuurAway, Tekst::VriendNuPlek.tekst().to_owned());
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
                tekst!(BerichtTotTekensLang, MAX_PRIVATE_CHARS),
            );
        };
        if let Some(muted) = self.auto_muted() {
            return muted;
        }
        if let Some(refused) = self.spam_check(&text).await {
            return refused;
        }
        if let Some(muted) = self.filter_check(&text).await {
            return muted;
        }
        let text = self.state.filter.censor(&text);
        let mut msg = PrivateMessage {
            from: me,
            to,
            text,
            sent_at: crate::db::unix_now(),
            id: 0,
        };
        // Kept first, so the message carries its number; kept as delivered
        // when they are online, and set waiting again if it did not reach
        // them after all.
        let online = self.state.presence.is_online(to);
        match self.state.db.store_private(&msg, online).await {
            Ok(Some(id)) => msg.id = id,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::BuurAway,
                    Tekst::WachtenAlVeelBerichten.tekst().to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "bericht bewaren mislukt");
                if !online {
                    return internal();
                }
            }
        }
        let delivered = self
            .state
            .presence
            .send(to, ServerMsg::PrivateMsg { msg: msg.clone() });
        if online
            && !delivered
            && msg.id != 0
            && let Err(err) = self.state.db.undeliver(msg.id).await
        {
            tracing::error!(%err, "bericht terugzetten mislukt");
        }
        Reply::send(ServerMsg::PrivateMsg { msg })
    }

    /// A page of the kept conversation with `with`. Also after you stopped
    /// being Vrienden: it is your own conversation.
    async fn chat_history(&mut self, with: UserId, before: Option<u64>) -> Reply {
        let Some((me, _)) = self.account_name() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.chat_history(me, with, before).await {
            Ok((messages, more)) => Reply::send(ServerMsg::ChatHistory {
                with,
                messages,
                more,
            }),
            Err(err) => {
                tracing::error!(%err, "gesprek lezen mislukt");
                internal()
            }
        }
    }

    async fn chat_read(&mut self, with: UserId, upto: u64) -> Reply {
        let Some((me, _)) = self.account_name() else {
            return needs_account();
        };
        // Each mark is a write; a flood of them is dropped without a word,
        // the next mark covers what was read.
        if with == me || !self.read_limit.allow(Instant::now()) {
            return Reply::none();
        }
        if let Err(err) = self.state.db.mark_read(me, with, upto).await {
            tracing::error!(%err, "gelezen bewaren mislukt");
        }
        Reply::none()
    }

    /// The account the player is logged in with; `None` before `Hello`.
    fn account(&self) -> Option<UserId> {
        self.user.as_ref().map(|u| u.info.id)
    }

    async fn buy(&mut self, def: &str, key: u32) -> Reply {
        let Some(user) = self.account() else {
            return needs_account();
        };
        // A colour the item does not come in is not for sale either.
        let price = markt()
            .price(def)
            .filter(|_| crate::room::catalogue().get(def).is_some());
        let Some(price) = price else {
            return Reply::error(ErrorCode::NotForSale, Tekst::KoopMarkt.tekst().to_owned());
        };
        // Kopen heeft een eigen limiet, zodat snel kopen het bouwen niet
        // ophoudt. Het saldo controleert de database bij elke aankoop.
        if !self.buy_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.buy(user, def, price, key).await {
            Ok(purchase) => {
                let mut msgs = vec![
                    ServerMsg::Bought {
                        key,
                        item: purchase.item,
                    },
                    ServerMsg::Wallet {
                        knopen: purchase.knopen,
                        bonus: 0,
                    },
                ];
                if let Some(item) = purchase.pair {
                    msgs.insert(1, ServerMsg::RugzakAdded { item });
                }
                msgs.extend(self.opdracht(OpdrachtKind::Markt).await.msgs);
                Reply { msgs, close: false }
            }
            Err(BuyError::NotEnoughKnopen) => Reply::error(
                ErrorCode::NotEnoughKnopen,
                Tekst::DaarvoorHebGenoegKnopen.tekst().to_owned(),
            ),
            Err(BuyError::RugzakFull) => Reply::error(
                ErrorCode::NotForSale,
                Tekst::RugzakVolZetEerst.tekst().to_owned(),
            ),
            Err(BuyError::Db(err)) => {
                tracing::error!(%err, "kopen mislukt");
                internal()
            }
        }
    }

    /// Koopt een patroon voor muur of vloer, of een uitzicht.
    async fn koop_patroon(&mut self, sleutel: &str, key: u32) -> Reply {
        let Some(user) = self.account() else {
            return needs_account();
        };
        let Some(patroon) = patroon::met_key(sleutel).filter(|p| !p.gratis()) else {
            return Reply::error(ErrorCode::NotForSale, Tekst::KoopMarkt.tekst().to_owned());
        };
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.koop_patroon(user, patroon, key).await {
            Ok(knopen) => {
                let mut msgs = vec![
                    ServerMsg::PatroonGekocht {
                        key,
                        patroon: patroon.key(),
                    },
                    ServerMsg::Wallet { knopen, bonus: 0 },
                ];
                msgs.extend(self.opdracht(OpdrachtKind::Markt).await.msgs);
                Reply { msgs, close: false }
            }
            Err(KoopFout::NietGenoegKnopen) => Reply::error(
                ErrorCode::NotEnoughKnopen,
                Tekst::DaarvoorHebGenoegKnopen.tekst().to_owned(),
            ),
            Err(KoopFout::HebJeAl) => Reply::error(
                ErrorCode::NotForSale,
                Tekst::PatroonHebJeAl.tekst().to_owned(),
            ),
            Err(KoopFout::Db(err)) => {
                tracing::error!(%err, "patroon kopen mislukt");
                internal()
            }
        }
    }

    /// Trekt een kledingstuk uit de rugzak aan: het gaat naar de
    /// kledingkast. De client zet het daarna zelf aan met `SetAppearance`.
    async fn aantrekken(&mut self, item: ItemId) -> Reply {
        let Some(user) = self.account() else {
            return needs_account();
        };
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.trek_aan(item.0, user, None).await {
            Ok(Some(stuk)) => Reply::send(ServerMsg::KledingErbij {
                stuk,
                item: Some(item),
            }),
            Ok(None) => Reply::error(
                ErrorCode::CannotUse,
                Tekst::AlleenEigenKledingAan.tekst().to_owned(),
            ),
            Err(err) => {
                tracing::error!(%err, "aantrekken mislukt");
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
                code:
                    code @ (ErrorCode::RoomLocked | ErrorCode::RoomPrivate | ErrorCode::PasswordNeeded),
                ..
            }) => Reply::error(code, Tekst::DeurAndereKantSlot.tekst().to_owned()),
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
                    Tekst::EigenaarHeeftDezePlek.tekst().to_owned(),
                );
            }
            Door::Locked => {
                return Reply::error(
                    ErrorCode::RoomLocked,
                    room_error_text(ErrorCode::RoomLocked),
                );
            }
            Door::Private => {
                return Reply::error(
                    ErrorCode::RoomPrivate,
                    room_error_text(ErrorCode::RoomPrivate),
                );
            }
            Door::Password(hash) => {
                let Some(given) = password else {
                    return Reply::error(
                        ErrorCode::PasswordNeeded,
                        Tekst::DezePlekHeeftWachtwoord.tekst().to_owned(),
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
                        Tekst::WachtwoordKlopt.tekst().to_owned(),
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
                    // For the tabs Net bezocht and Vaak hier; going in
                    // does not wait for it.
                    let db = self.state.db.clone();
                    let user_id = user.id;
                    tokio::spawn(async move {
                        if let Err(err) = db
                            .record_visit(user_id, room_id, MAX_REMEMBERED_VISITS)
                            .await
                        {
                            tracing::error!(%err, "bezoek bewaren mislukt");
                        }
                    });
                    self.dier_meebrengen().await;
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
        // The stars of the player, to show on every line.
        let favorites = match self.user.as_ref() {
            Some(user) => match db.favorite_order(user.info.id).await {
                Ok(ids) => ids,
                Err(err) => {
                    tracing::error!(%err, "favorieten opzoeken mislukt");
                    return internal();
                }
            },
            None => Vec::new(),
        };
        let builtin_summary = |id: RoomId| {
            builtin_room(id).map(|def| RoomSummary {
                id: def.info.id,
                users: registry.users(def.info.id),
                name: def.info.name,
                owner: None,
                max_users: def.info.max_users,
                door: DoorMode::Open,
                favorite: favorites.contains(&id),
                buren: Vec::new(),
            })
        };
        if let Some(order) = self.personal_order(&tab).await {
            let order = match order {
                Ok(order) => order,
                Err(err) => {
                    tracing::error!(%err, "plekken opzoeken mislukt");
                    return internal();
                }
            };
            let Some(me) = self.account() else {
                return Reply::send(ServerMsg::RoomList {
                    tab,
                    rooms: Vec::new(),
                });
            };
            let ids: Vec<RoomId> = order
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| !BUILTIN_ROOMS.contains(id))
                .collect();
            let mut players: HashMap<RoomId, StoredRoom> = match db.listed_rooms_for(me, &ids).await
            {
                Ok(rooms) => rooms.into_iter().map(|r| (r.id, r)).collect(),
                Err(err) => {
                    tracing::error!(%err, "plekken opzoeken mislukt");
                    return internal();
                }
            };
            // Pixelplein's own Plekken between the players', in the
            // order of the list.
            let rooms = order
                .into_iter()
                .filter_map(|(id, buren)| {
                    let summary = if BUILTIN_ROOMS.contains(&id) {
                        builtin_summary(id)?
                    } else {
                        let room = players.remove(&id)?;
                        RoomSummary {
                            favorite: favorites.contains(&id),
                            ..room.summary(registry.users(id))
                        }
                    };
                    Some(RoomSummary { buren, ..summary })
                })
                .take(MAX_LISTED_ROOMS)
                .collect();
            return Reply::send(ServerMsg::RoomList { tab, rooms });
        }
        let stored = match &tab {
            RoomTab::Plein => {
                let rooms = BUILTIN_ROOMS
                    .iter()
                    .filter_map(|&id| builtin_summary(id))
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
                Some(user) => {
                    let id = user.info.id;
                    match db.rooms_of(id, MAX_LISTED_ROOMS).await {
                        Ok(mut own) => {
                            let room_left = MAX_LISTED_ROOMS.saturating_sub(own.len());
                            db.rooms_welcome(id, room_left).await.map(|welcome| {
                                own.extend(welcome);
                                own
                            })
                        }
                        Err(err) => Err(err),
                    }
                }
                _ => Ok(Vec::new()),
            },
            RoomTab::Search { query } => {
                let query: String = query.trim().chars().take(MAX_SEARCH_CHARS).collect();
                db.search_rooms(&query, MAX_LISTED_ROOMS).await
            }
            // Leaves out private Plekken where the player is not welcome
            // (any more) itself.
            RoomTab::Favorites => match self.user.as_ref() {
                Some(user) => db.favorite_rooms(user.info.id, MAX_FAVORITES).await,
                None => Ok(Vec::new()),
            },
            // Answered above by `personal_order`.
            RoomTab::Recent | RoomTab::Frequent | RoomTab::Buren => Ok(Vec::new()),
        };
        let stored = match stored {
            Ok(rooms) => rooms,
            Err(err) => {
                tracing::error!(%err, "plekken opzoeken mislukt");
                return internal();
            }
        };
        // A private Plek is only in the list of its owner and of who is
        // welcome there.
        let listed = |room: &&StoredRoom| {
            matches!(tab, RoomTab::Mine | RoomTab::Favorites) || room.door != DoorMode::Private
        };
        let mut rooms: Vec<RoomSummary> = stored
            .iter()
            .filter(listed)
            .map(|room| RoomSummary {
                favorite: favorites.contains(&room.id),
                ..room.summary(registry.users(room.id))
            })
            .collect();
        if tab == RoomTab::Favorites {
            // Pixelplein's own Plekken between the players', in the order
            // of the stars.
            let mut players: HashMap<RoomId, RoomSummary> =
                rooms.into_iter().map(|r| (r.id, r)).collect();
            rooms = favorites
                .iter()
                .filter_map(|&id| {
                    if BUILTIN_ROOMS.contains(&id) {
                        builtin_summary(id)
                    } else {
                        players.remove(&id)
                    }
                })
                .take(MAX_FAVORITES)
                .collect();
        }
        if tab == RoomTab::Popular {
            rooms.sort_by(|a, b| b.users.cmp(&a.users).then(a.id.cmp(&b.id)));
        }
        Reply::send(ServerMsg::RoomList { tab, rooms })
    }

    /// For the tabs that are about the player: Net bezocht, Vaak hier and
    /// Buren. The Plekken in the order of the list, each with the names
    /// of the Buren who are there. `None` for the other tabs.
    async fn personal_order(
        &self,
        tab: &RoomTab,
    ) -> Option<Result<Vec<(RoomId, Vec<String>)>, crate::db::DbError>> {
        let me = self.account();
        let here = self.room.as_ref().map(|r| r.handle.id());
        let db = &self.state.db;
        let visits = |min_times, by_times| async move {
            match me {
                Some(me) => db
                    .visits(me, min_times, by_times, MAX_LISTED_ROOMS + 1)
                    .await
                    .map(|visits| visits.into_iter().map(|(id, _)| (id, Vec::new())).collect()),
                None => Ok(Vec::new()),
            }
        };
        Some(match tab {
            // Where we are now is no visit of the past.
            RoomTab::Recent => visits(1, false)
                .await
                .map(|order: Vec<(RoomId, Vec<String>)>| {
                    order
                        .into_iter()
                        .filter(|(id, _)| Some(*id) != here)
                        .collect()
                }),
            RoomTab::Frequent => visits(MIN_FREQUENT_VISITS, true).await,
            RoomTab::Buren => Ok(self.buren_places()),
            _ => return None,
        })
    }

    /// The Plekken where our Buren are right now, with their names: the
    /// most Buren first.
    fn buren_places(&self) -> Vec<(RoomId, Vec<String>)> {
        let presence = &self.state.presence;
        let mut places: HashMap<RoomId, Vec<String>> = HashMap::new();
        for &other in &self.buren {
            let buur = presence.buur(other, String::new());
            if let Some(place) = buur.place.filter(|_| buur.online) {
                places.entry(place.id).or_default().push(buur.name);
            }
        }
        let mut places: Vec<(RoomId, Vec<String>)> = places
            .into_iter()
            .map(|(id, mut names)| {
                names.sort_by_key(|name| name.to_lowercase());
                (id, names)
            })
            .collect();
        places.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        places
    }

    /// "Zomaar ergens heen": into a Plek with people, open to everyone and
    /// not full, chosen at random. Without one, to Het Plein.
    async fn random_room(&mut self) -> Reply {
        let Some(me) = self.account() else {
            return Reply::none();
        };
        let here = self.room.as_ref().map(|r| r.handle.id());
        let registry = &self.state.registry;
        let busy: Vec<(RoomId, u16)> = registry
            .busiest()
            .into_iter()
            .filter(|&(id, _)| Some(id) != here)
            .collect();
        let players: Vec<RoomId> = busy
            .iter()
            .map(|&(id, _)| id)
            .filter(|id| !BUILTIN_ROOMS.contains(id))
            .collect();
        let stored: HashMap<RoomId, StoredRoom> = match self.state.db.rooms_by_ids(&players).await {
            Ok(rooms) => rooms.into_iter().map(|r| (r.id, r)).collect(),
            Err(err) => {
                tracing::error!(%err, "plekken opzoeken mislukt");
                return internal();
            }
        };
        let candidates: Vec<RoomId> = busy
            .iter()
            .filter(|&&(id, users)| {
                let (door, max_users) = match builtin_room(id) {
                    Some(def) => (DoorMode::Open, def.info.max_users),
                    None => match stored.get(&id) {
                        Some(room) => (room.door, room.max_users),
                        None => return false,
                    },
                };
                door == DoorMode::Open
                    && users < max_users
                    && registry
                        .running_handle(id)
                        .is_some_and(|h| matches!(h.entry(me), Door::Free))
            })
            .map(|&(id, _)| id)
            .collect();
        let pick = if candidates.is_empty() {
            None
        } else {
            let n = getrandom::u32().unwrap_or(0) as usize;
            candidates.get(n % candidates.len()).copied()
        };
        let pick = pick.or_else(|| (here != Some(PLEIN_ID)).then_some(PLEIN_ID));
        match pick {
            Some(id) => self.enter(id, None, None).await,
            None => Reply::error(
                ErrorCode::RoomNotFound,
                Tekst::NergensAndersIemand.tekst().to_owned(),
            ),
        }
    }

    /// Puts a star on a players' Plek, or takes it off.
    async fn set_favorite(&mut self, room_id: RoomId, favorite: bool) -> Reply {
        let Some(user) = self.user.as_ref().map(|u| u.info.id) else {
            return Reply::error(
                ErrorCode::NotLoggedIn,
                Tekst::LogInFavorieten.tekst().to_owned(),
            );
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let db = &self.state.db;
        if !favorite {
            return match db.remove_favorite(user, room_id).await {
                Ok(()) => Reply::send(ServerMsg::Favorite { room_id, favorite }),
                Err(err) => {
                    tracing::error!(%err, "ster weghalen mislukt");
                    internal()
                }
            };
        }
        // Pixelplein's own Plekken are not in the database.
        let builtin = BUILTIN_ROOMS.contains(&room_id);
        match db.add_favorite(user, room_id, builtin, MAX_FAVORITES).await {
            Ok(AddFavorite::Added) => Reply::send(ServerMsg::Favorite { room_id, favorite }),
            Ok(AddFavorite::NoRoom) => Reply::error(
                ErrorCode::RoomNotFound,
                room_error_text(ErrorCode::RoomNotFound),
            ),
            Ok(AddFavorite::Full) => Reply::error(
                ErrorCode::TooManyFavorites,
                tekst!(ZoveelFavorieten, max = MAX_FAVORITES),
            ),
            Err(err) => {
                tracing::error!(%err, "ster zetten mislukt");
                internal()
            }
        }
    }

    async fn create_room(&mut self, name: String, layout_key: &str) -> Reply {
        let Some(owner) = self.user.as_ref().map(|u| u.info.id) else {
            return Reply::error(
                ErrorCode::NotLoggedIn,
                Tekst::MaakEerstAccountEigen.tekst().to_owned(),
            );
        };
        let name = name.trim().to_owned();
        if !valid_room_name(&name) {
            return Reply::error(
                ErrorCode::BadSettings,
                Tekst::PlekHeetTotTekens.tekst().to_owned(),
            );
        }
        if self.state.filter.catches_name(&name) {
            return bad_room_name();
        }
        if layout(layout_key).is_none() {
            return Reply::error(
                ErrorCode::BadSettings,
                Tekst::PlattegrondBestaat.tekst().to_owned(),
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
                    tekst!(HebtAlPlekkenMeer, MAX_OWN_ROOMS),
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

    /// Bewaart de naam en zinnen van een bot: opgeschoond en door het
    /// woordfilter, en een naam die het filter tegenhoudt mag niet.
    async fn bot_bewaar(
        &mut self,
        item: u64,
        instellingen: pixelplein_protocol::BotInstellingen,
    ) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        // Gedempt is gedempt: ook niet via de zinnen van een bot.
        if let Some(muted) = self.auto_muted() {
            return muted;
        }
        let Some(mut instellingen) = instellingen.opgeschoond() else {
            return Reply::error(ErrorCode::BadName, Tekst::BotNaamLeeg.tekst().to_owned());
        };
        if self.state.filter.catches_name(&instellingen.naam) {
            return Reply::error(ErrorCode::BadName, Tekst::BotAndereNaam.tekst().to_owned());
        }
        for zin in &mut instellingen.zinnen {
            *zin = self.state.filter.censor(zin);
        }
        // Een trefwoord dat het filter tegenhoudt, valt weg: een bot
        // reageert niet op scheldwoorden.
        let filter = &self.state.filter;
        instellingen
            .antwoorden
            .retain(|a| filter.censor(&a.woord) == a.woord);
        for a in &mut instellingen.antwoorden {
            a.antwoord = filter.censor(&a.antwoord);
        }
        // Een quizantwoord dat het filter tegenhoudt, valt weg met zijn vraag.
        instellingen
            .vragen
            .retain(|v| filter.censor(&v.antwoord) == v.antwoord);
        for v in &mut instellingen.vragen {
            v.vraag = filter.censor(&v.vraag);
        }
        // Regels: een woord dat het filter tegenhoudt, laat de regel
        // wegvallen; wat hij zegt, gaat door het filter.
        instellingen.regels.retain(|r| match &r.als {
            pixelplein_protocol::BotAls::Woord { woord } => filter.censor(woord) == *woord,
            _ => true,
        });
        for r in &mut instellingen.regels {
            for d in &mut r.dan {
                if let pixelplein_protocol::BotDoe::Zeg { zin } = d {
                    *zin = filter.censor(zin);
                }
            }
        }
        // Met de flag uit blijven de trefwoorden die er al waren.
        let trefwoorden = self.flag_aan(pixelplein_protocol::Flag::BotTrefwoorden);
        let ober = self.flag_aan(pixelplein_protocol::Flag::BotOber);
        let spelleider = self.flag_aan(pixelplein_protocol::Flag::BotSpelleider);
        let blokjes = self.flag_aan(pixelplein_protocol::Flag::BotBlokjes);
        self.send_to_room(|avatar| RoomCmd::BotBewaar {
            avatar,
            item,
            instellingen,
            mag: crate::room::BotFlags {
                trefwoorden,
                ober,
                spelleider,
                blokjes,
            },
        })
        .await
    }

    /// Graveert een tekst op een beker: opgeschoond en door het woordfilter.
    async fn graveer(&mut self, item: u64, tekst: &str) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        // Gedempt is gedempt: ook niet op een beker.
        if let Some(muted) = self.auto_muted() {
            return muted;
        }
        let Some(tekst) = pixelplein_protocol::beker::opgeschoond(tekst) else {
            return Reply::error(ErrorCode::BadName, Tekst::BekerTekstLeeg.tekst().to_owned());
        };
        let tekst = self.state.filter.censor(&tekst);
        self.send_to_room(|avatar| RoomCmd::Graveer {
            avatar,
            item,
            tekst,
        })
        .await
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
        // Alleen de eigenaar mag de instellingen bewaren (dat kijkt de plek
        // na), dus wat deze speler kocht is wat de eigenaar kocht.
        if settings.wall_pattern != 0 || settings.floor_pattern != 0 || settings.view != 0 {
            let Some(user) = self.account() else {
                return needs_account();
            };
            let eigen = match self.state.db.patronen(user).await {
                Ok(eigen) => eigen,
                Err(err) => {
                    tracing::error!(%err, "patronen opzoeken mislukt");
                    return internal();
                }
            };
            let mag = [
                (patroon::Soort::Behang, settings.wall_pattern),
                (patroon::Soort::Vloer, settings.floor_pattern),
                (patroon::Soort::Uitzicht, settings.view),
            ]
            .into_iter()
            .all(|(soort, nr)| patroon::mag_kiezen(soort, nr, &eigen));
            if !mag {
                return Reply::error(
                    ErrorCode::BadSettings,
                    Tekst::PatroonEerstKopen.tekst().to_owned(),
                );
            }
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

    async fn save_layout(&mut self, text: &str) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        let layout = match check_drawn_layout(text) {
            Ok(layout) => layout,
            Err(problem) => return Reply::error(ErrorCode::BadSettings, problem),
        };
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::SaveLayout { avatar, layout })
            .await
    }

    /// The account with this name, for rights or the guest list.
    async fn player_named(&mut self, name: &str) -> Result<(UserId, String), Reply> {
        if self.room.is_none() {
            return Err(not_in_room());
        }
        if !self.list_limit.allow(Instant::now()) {
            return Err(too_fast());
        }
        match self.state.db.user_by_name(name.trim()).await {
            Ok(Some(found)) => Ok(found),
            Ok(None) => Err(Reply::error(
                ErrorCode::UnknownPlayer,
                tekst!(GeenSpelerAccountHeet, name = name.trim()),
            )),
            Err(err) => {
                tracing::error!(%err, "speler opzoeken mislukt");
                Err(internal())
            }
        }
    }

    async fn set_guest(&mut self, name: &str, add: bool) -> Reply {
        let (user, name) = match self.player_named(name).await {
            Ok(found) => found,
            Err(reply) => return reply,
        };
        self.send_to_room(|avatar| RoomCmd::SetGuest {
            avatar,
            user,
            name,
            add,
        })
        .await
    }

    async fn set_rights(&mut self, name: &str, give: bool) -> Reply {
        let (user, name) = match self.player_named(name).await {
            Ok(found) => found,
            Err(reply) => return reply,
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
        if mode == ChatMode::Announce && !self.is_admin() {
            return Reply::error(
                ErrorCode::NoRights,
                Tekst::AlleenBeheerdersOmroepen.tekst().to_owned(),
            );
        }
        let Some(text) = clean_chat(text) else {
            return Reply::error(
                ErrorCode::BadChat,
                tekst!(
                    ChatberichtHeeftTotTekens,
                    max = pixelplein_protocol::MAX_CHAT_CHARS
                ),
            );
        };
        // Checked here and not in the Plek, so a message sent before the
        // mute still arrives.
        if let Some(muted) = self.auto_muted() {
            return muted;
        }
        if let Some(refused) = self.spam_check(&text).await {
            return refused;
        }
        if let Some(muted) = self.filter_check(&text).await {
            return muted;
        }
        let censored = self.state.filter.censor(&text);
        // Wat de speler echt typte, voor de beheerders, als het filter er
        // iets uit weghaalde.
        let raw = (censored != text).then_some(text);
        let text = censored;
        self.send_to_room(|avatar| RoomCmd::Chat {
            avatar,
            text,
            raw,
            mode,
        })
        .await
    }

    /// An error if the server muted us by itself and the mute still holds.
    fn auto_muted(&self) -> Option<Reply> {
        let me = self.account()?;
        let left = self
            .state
            .registry
            .automod()
            .muted(me, std::time::Instant::now())?;
        let minutes = left.as_secs().div_ceil(60).max(1);
        Some(Reply::error(
            ErrorCode::Muted,
            tekst!(NogAutomatischGedempt, minutes),
        ))
    }

    /// Refuses a message sent too fast or said too often; each refusal
    /// counts towards an automatic mute.
    async fn spam_check(&mut self, text: &str) -> Option<Reply> {
        let now = Instant::now();
        let refused = if !self.chat_limit.allow(now) {
            too_fast()
        } else if !self.repeats.allow(now, text) {
            Reply::error(
                ErrorCode::RateLimited,
                Tekst::ZeiNetAlZeg.tekst().to_owned(),
            )
        } else {
            return None;
        };
        Some(self.strike(Strike::Spam).await.unwrap_or(refused))
    }

    /// Counts a word from the filter towards an automatic mute. Returns
    /// a reply only if that mute came now: the message is not sent.
    async fn filter_check(&mut self, text: &str) -> Option<Reply> {
        if !self.state.filter.catches(text) {
            return None;
        }
        self.strike(Strike::Filter).await
    }

    /// Counts `strike` against us. If it mutes us, the Plek tells us and
    /// keeps a report; outside a Plek we hear it here. Returns the reply
    /// for a mute, if one came.
    async fn strike(&mut self, strike: Strike) -> Option<Reply> {
        let me = self.account()?;
        let mute = self
            .state
            .registry
            .automod()
            .strike(me, strike, std::time::Instant::now())?;
        if self.room.is_some() {
            let reply = self
                .send_to_room(|avatar| RoomCmd::AutoMuted { avatar, mute })
                .await;
            return Some(reply);
        }
        let name = self.account_name().map(|(_, n)| n).unwrap_or_default();
        self.state
            .db
            .log_moderation(&crate::moderatie::LogEntry {
                target: Some(me),
                target_name: name,
                action: "demp",
                reason: mute.reason.key(),
                minutes: Some(mute.minutes()),
                room_name: String::new(),
                by: None,
            })
            .await;
        let minutes = mute.minutes();
        Some(Reply::error(
            ErrorCode::Muted,
            tekst!(NogAutomatischGedempt, minutes),
        ))
    }

    async fn gesture(&mut self, kind: GestureKind) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.gesture_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::Gesture { avatar, kind })
            .await
    }

    async fn set_appearance(&mut self, appearance: Appearance) -> Reply {
        if !appearance.is_valid() {
            return Reply::error(
                ErrorCode::BadAppearance,
                Tekst::UiterlijkBestaat.tekst().to_owned(),
            );
        }
        if !self.look_limit.allow(Instant::now()) {
            return too_fast();
        }
        // Alleen kleding uit de eigen kledingkast.
        if let Some(id) = self.account()
            && !appearance.kleding.is_leeg()
        {
            match self
                .state
                .db
                .alleen_eigen_kleding(id, appearance.kleding)
                .await
            {
                Ok(eigen) if eigen == appearance.kleding => {}
                Ok(_) => {
                    return Reply::error(
                        ErrorCode::BadAppearance,
                        Tekst::KledingNietInKast.tekst().to_owned(),
                    );
                }
                Err(err) => {
                    tracing::error!(%err, "kledingkast opzoeken mislukt");
                    return internal();
                }
            }
        }
        if let Some(user) = self.user.as_mut() {
            user.appearance = appearance;
            // Kept for the next visit; the game does not wait for it.
            let db = self.state.db.clone();
            let id = user.info.id;
            tokio::spawn(async move {
                if let Err(err) = db.save_appearance(id, &appearance).await {
                    tracing::warn!(%err, "uiterlijk opslaan mislukt");
                }
            });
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
        Tekst::GingIetsMisProbeerLater.tekst().to_owned(),
    )
}

fn needs_account() -> Reply {
    Reply::error(
        ErrorCode::NotLoggedIn,
        Tekst::DaarvoorHebAccountNodig.tekst().to_owned(),
    )
}

fn no_ruil() -> Reply {
    Reply::error(ErrorCode::NoRuil, Tekst::BentRuilen.tekst().to_owned())
}

fn ruil_busy() -> Reply {
    Reply::error(ErrorCode::NoRuil, Tekst::JullieAlRuilen.tekst().to_owned())
}

fn not_buren() -> Reply {
    Reply::error(ErrorCode::NotBuren, Tekst::NietJeVriend.tekst().to_owned())
}

fn not_in_room() -> Reply {
    Reply::error(ErrorCode::NotInRoom, Tekst::BentPlek.tekst().to_owned())
}

fn bad_room_name() -> Reply {
    Reply::error(
        ErrorCode::BadSettings,
        Tekst::NaamPixelpleinKiesAndere.tekst().to_owned(),
    )
}

fn too_fast() -> Reply {
    Reply::error(
        ErrorCode::RateLimited,
        Tekst::RustigWachtEvenOpnieuw.tekst().to_owned(),
    )
}

fn room_error_text(code: ErrorCode) -> String {
    match code {
        ErrorCode::RoomNotFound => Tekst::PlekBestaat.tekst(),
        ErrorCode::RoomFull => Tekst::DezePlekVol.tekst(),
        ErrorCode::RoomLocked => Tekst::DezePlekSlot.tekst(),
        ErrorCode::RoomPrivate => Tekst::DezePlekPrive.tekst(),
        ErrorCode::PasswordNeeded => Tekst::DezePlekHeeftWachtwoord.tekst(),
        _ => Tekst::GingIetsMisServer.tekst(),
    }
    .to_owned()
}

/// Keeps an account's name taken while the session lives, so it plays
/// in one place at a time. Names are unique
/// without regard to case.
struct NameGuard {
    state: AppState,
    key: String,
    id: u64,
}

/// Who holds a name: the session's number, and how to send it away.
#[derive(Debug)]
pub(crate) struct NameSlot {
    id: u64,
    kick: Option<oneshot::Sender<()>>,
}

/// How long a new login waits for the old session to let go of the name.
const TAKE_OVER_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

impl NameGuard {
    fn reserve(state: &AppState, name: &str) -> Option<(Self, oneshot::Receiver<()>)> {
        let key = name.to_ascii_lowercase();
        match state.names.entry(key.clone()) {
            Entry::Occupied(_) => None,
            Entry::Vacant(e) => {
                let id = NEXT_NAME_ID.fetch_add(1, Ordering::Relaxed);
                let (tx, rx) = oneshot::channel();
                e.insert(NameSlot { id, kick: Some(tx) });
                Some((
                    Self {
                        state: state.clone(),
                        key,
                        id,
                    },
                    rx,
                ))
            }
        }
    }

    /// Takes the name, sending away a session that still holds it: the
    /// newest login wins. `None` if the old session does not let go.
    async fn take_over(state: &AppState, name: &str) -> Option<(Self, oneshot::Receiver<()>)> {
        if let Some(taken) = Self::reserve(state, name) {
            return Some(taken);
        }
        let key = name.to_ascii_lowercase();
        if let Some(mut slot) = state.names.get_mut(&key)
            && let Some(kick) = slot.kick.take()
        {
            let _ = kick.send(());
        }
        let deadline = tokio::time::Instant::now() + TAKE_OVER_WAIT;
        while tokio::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            if let Some(taken) = Self::reserve(state, name) {
                return Some(taken);
            }
        }
        None
    }
}

static NEXT_NAME_ID: AtomicU64 = AtomicU64::new(1);

impl Drop for NameGuard {
    fn drop(&mut self) {
        let id = self.id;
        self.state
            .names
            .remove_if(&self.key, |_, slot| slot.id == id);
    }
}
