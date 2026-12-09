//! Vrienden and chats (design M11, chosen look "lade + gespreksvensters"):
//!
//! - The button "Vrienden" opens a lade on the right, over the full height:
//!   your Vrienden, online first with the plek they are in, and on a second
//!   tab the requests to you. From a row you go to their plek, ruil when
//!   they are here, or open a chat.
//! - The button "Chats" opens the list of your conversations, newest
//!   first, with how many messages you have not read.
//! - Every conversation opens in a small window of its own at the bottom
//!   right, in the colour of that Vriend. Minimised ones become tiles with
//!   a counter. The server keeps the conversations, so they come back
//!   after logging in; older messages load on request.
//!
//! Under the requests, on the same tab, stand the players you blocked,
//! each with a button to unblock them. Blocking itself happens on the
//! visitekaartje or in the menu of a chat window.
//!
//! Online only, and only with an account. The code still says Buur and
//! Buren where the protocol does; players see Vriend and Vrienden.

use std::collections::HashMap;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pixelplein_protocol::auth::{MAX_NAME_CHARS, valid_name};
use pixelplein_protocol::buren::{MAX_PRIVATE_CHARS, clean_private};
use pixelplein_protocol::{
    BlockedPlayer, Buur, BuurPlace, BuurRequest, ClientMsg, ErrorCode, PrivateMessage,
    ReportReason, ServerMsg, UserId,
};

use crate::account::AccountForm;
use crate::markt::MarktUi;
use crate::melding::Melding;
use crate::net::{Incoming, Outgoing, Session};
use crate::palette;
use crate::plekken::Plekken;
use crate::room::{self, CurrentRoom, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use crate::uikit::{Look, On};
use pixelplein_tekst::{Tekst, tekst};

/// Vrienden shown in the lade at once.
pub const MAX_ROWS: usize = 10;

/// Requests shown at once.
pub const MAX_REQUESTS: usize = 6;

/// Geblokkeerde spelers die tegelijk in de lade staan.
pub const MAX_BLOCKED_ROWS: usize = 6;

/// Conversations in the Chats list.
pub const MAX_INBOX: usize = 8;

/// Chat windows open at once, on a wide screen.
pub const MAX_WINDOWS: usize = 2;

/// Minimised conversations shown as tiles.
pub const MAX_TILES: usize = 3;

/// Invitations kept at once; the newest shows, the oldest goes first.
pub const MAX_INVITES: usize = 3;

/// Messages shown in a chat window.
pub const SHOWN_LINES: usize = 8;

/// Messages kept per conversation in the client.
const KEPT_LINES: usize = 200;

/// Width of the lade.
const LADE_WIDTH: f32 = 330.0;
/// Width of a chat window.
const CHAT_WIDTH: f32 = 290.0;
const GAP: f32 = 10.0;
/// Below this screen width only one chat window fits.
const NARROW: f32 = 760.0;

/// Which field gets the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    None,
    /// The name field in the lade.
    Name,
    /// The line in the chat window with this Vriend.
    Line(u64),
}

/// The tabs of the lade.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Vrienden,
    Verzoeken,
}

/// One conversation as the client knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gesprek {
    pub name: String,
    /// Oldest first.
    pub messages: Vec<PrivateMessage>,
    /// Older messages are kept on the server.
    pub more: bool,
    /// The newest page came from the server.
    pub loaded: bool,
    pub unread: u32,
    /// What is being typed in its window.
    pub line: String,
    /// The menu with Melden and Geen vrienden meer is open.
    pub menu: bool,
}

impl Gesprek {
    fn newest_id(&self) -> u64 {
        self.messages.iter().map(|m| m.id).max().unwrap_or(0)
    }

    fn sent_at(&self) -> i64 {
        self.messages.last().map_or(0, |m| m.sent_at)
    }
}

/// The lade, the Chats list, the chat windows and everything they show.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct BurenUi {
    /// The lade is open.
    pub open: bool,
    pub tab: Tab,
    /// The Chats list is open.
    pub inbox: bool,
    /// Our own id, to tell our messages from theirs.
    pub me: Option<u64>,
    pub member: bool,
    /// Online first, then by name.
    pub list: Vec<Buur>,
    pub requests: Vec<BuurRequest>,
    /// Wie we hebben geblokkeerd, op naam.
    pub blocked: Vec<BlockedPlayer>,
    pub chats: HashMap<u64, Gesprek>,
    /// Open chat windows, the newest first (rightmost).
    pub windows: Vec<u64>,
    /// Minimised conversations, the newest first.
    pub tiles: Vec<u64>,
    /// How many windows fit on this screen.
    pub room_for: usize,
    pub focus: Focus,
    /// The name to ask.
    pub name: String,
    /// A note in the lade.
    pub message: String,
    /// Messages for the server that came from taking in others.
    pub outbox: Vec<ClientMsg>,
    /// Invitations from Vrienden to their plek, the newest last.
    pub invites: Vec<Uitnodiging>,
    /// We invited someone and wait for the answer, to show it in the lade.
    pub inviting: bool,
}

/// A Vriend invites you to the plek they are in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uitnodiging {
    pub user: UserId,
    pub name: String,
    pub room: BuurPlace,
}

/// What a key press asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurenKey {
    Submit,
    Escape,
    Typed,
}

fn sort(list: &mut [Buur]) {
    list.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

impl BurenUi {
    fn windows_fit(&self) -> usize {
        if self.room_for == 0 {
            MAX_WINDOWS
        } else {
            self.room_for.min(MAX_WINDOWS)
        }
    }

    /// Whether typing goes into one of our fields.
    pub fn typing(&self) -> bool {
        self.member
            && match self.focus {
                Focus::None => false,
                Focus::Name => self.open && self.tab == Tab::Vrienden,
                Focus::Line(user) => self.windows.contains(&user),
            }
    }

    /// Open requests, for the Vrienden button.
    pub fn waiting(&self) -> usize {
        self.requests.len()
    }

    /// Unread messages, for the Chats button.
    pub fn unread(&self) -> u32 {
        self.chats.values().map(|c| c.unread).sum()
    }

    pub fn buur(&self, user: u64) -> Option<&Buur> {
        self.list.iter().find(|b| b.user.0 == user)
    }

    pub fn is_buur(&self, user: u64) -> bool {
        self.buur(user).is_some()
    }

    /// Of we `user` hebben geblokkeerd.
    pub fn is_blocked(&self, user: UserId) -> bool {
        self.blocked.iter().any(|b| b.user == user)
    }

    /// We blokkeerden `user`: diens gesprek, venster en verzoek gaan weg.
    fn forget(&mut self, user: u64) {
        self.chats.remove(&user);
        self.windows.retain(|u| *u != user);
        self.tiles.retain(|u| *u != user);
        self.requests.retain(|r| r.user.0 != user);
        if self.focus == Focus::Line(user) {
            self.focus = Focus::None;
        }
    }

    /// Conversations, the newest first.
    pub fn inbox_order(&self) -> Vec<u64> {
        let mut order: Vec<(i64, u64, u64)> = self
            .chats
            .iter()
            .filter(|(_, c)| !c.messages.is_empty())
            .map(|(user, c)| (c.sent_at(), c.newest_id(), *user))
            .collect();
        order.sort_by(|a, b| b.cmp(a));
        order.into_iter().map(|(_, _, user)| user).collect()
    }

    fn name_of(&self, user: u64) -> String {
        self.buur(user)
            .map(|b| b.name.clone())
            .or_else(|| {
                self.chats
                    .get(&user)
                    .map(|c| c.name.clone())
                    .filter(|n| !n.is_empty())
            })
            .unwrap_or_else(|| Tekst::EenVriend.tekst().to_owned())
    }

    /// A window with `user` is open and not minimised.
    pub fn reading(&self, user: u64) -> bool {
        self.windows.contains(&user)
    }

    /// Marks the conversation with `user` read, telling the server.
    fn read(&mut self, user: u64) {
        if let Some(chat) = self.chats.get_mut(&user)
            && chat.unread > 0
        {
            chat.unread = 0;
            let upto = chat.newest_id();
            if upto > 0 {
                self.outbox.push(ClientMsg::ChatRead {
                    with: UserId(user),
                    upto,
                });
            }
        }
    }

    /// Opens the chat window with `user`: in front, read, its newest
    /// messages asked from the server the first time.
    pub fn open_chat(&mut self, user: u64) {
        let name = self.name_of(user);
        let chat = self.chats.entry(user).or_default();
        if chat.name.is_empty() || self.list.iter().any(|b| b.user.0 == user) {
            chat.name = name;
        }
        if !chat.loaded {
            chat.loaded = true;
            self.outbox.push(ClientMsg::ChatHistory {
                with: UserId(user),
                before: None,
            });
        }
        self.tiles.retain(|u| *u != user);
        self.windows.retain(|u| *u != user);
        self.windows.insert(0, user);
        let fit = self.windows_fit();
        while self.windows.len() > fit {
            if let Some(last) = self.windows.pop() {
                self.tiles.insert(0, last);
            }
        }
        self.tiles.truncate(MAX_TILES);
        self.focus = Focus::Line(user);
        self.inbox = false;
        self.read(user);
    }

    /// Kept for the visitekaartje: opens the chat with `user`.
    pub fn talk(&mut self, user: u64) {
        self.open_chat(user);
    }

    /// Minimises window `slot` to a tile.
    pub fn minimise(&mut self, slot: usize) {
        if slot < self.windows.len() {
            let user = self.windows.remove(slot);
            self.tiles.insert(0, user);
            self.tiles.truncate(MAX_TILES);
            if self.focus == Focus::Line(user) {
                self.focus = Focus::None;
            }
        }
    }

    /// Closes window `slot`.
    pub fn close_window(&mut self, slot: usize) {
        if slot < self.windows.len() {
            let user = self.windows.remove(slot);
            if self.focus == Focus::Line(user) {
                self.focus = Focus::None;
            }
        }
    }

    /// The screen has room for `n` windows now.
    pub fn fit(&mut self, n: usize) {
        self.room_for = n.max(1);
        let fit = self.windows_fit();
        while self.windows.len() > fit {
            self.minimise(self.windows.len() - 1);
        }
    }

    /// Adds `msg` to its conversation, unless it is there already.
    /// `true` if it is new.
    fn add(&mut self, other: u64, msg: &PrivateMessage) -> bool {
        let name = self.name_of(other);
        let chat = self.chats.entry(other).or_default();
        if chat.name.is_empty() {
            chat.name = name;
        }
        if msg.id != 0 && chat.messages.iter().any(|m| m.id == msg.id) {
            return false;
        }
        // Already counted in the summary from the server.
        if msg.id != 0 && msg.id <= chat.newest_id() {
            return false;
        }
        chat.messages.push(msg.clone());
        if chat.messages.len() > KEPT_LINES {
            chat.messages.remove(0);
            chat.more = true;
        }
        true
    }

    /// Takes in a message from the server. A private message from someone
    /// whose window is not open counts as unread; the status line says who
    /// wrote.
    pub fn receive(&mut self, msg: &ServerMsg) -> Option<String> {
        match msg {
            ServerMsg::Welcome { user, .. } => {
                *self = Self {
                    open: self.open,
                    room_for: self.room_for,
                    me: Some(user.id.0),
                    member: true,
                    ..Self::default()
                };
            }
            ServerMsg::Buren { buren, requests } => {
                self.list.clone_from(buren);
                sort(&mut self.list);
                self.requests.clone_from(requests);
            }
            ServerMsg::Chats { chats } => {
                for summary in chats {
                    let chat = self.chats.entry(summary.with.0).or_default();
                    chat.name.clone_from(&summary.name);
                    if !chat.messages.iter().any(|m| m.id == summary.last.id) {
                        chat.messages.push(summary.last.clone());
                        chat.more = true;
                    }
                    chat.unread = summary.unread;
                }
            }
            ServerMsg::ChatHistory {
                with,
                messages,
                more,
            } => {
                let chat = self.chats.entry(with.0).or_default();
                let mut merged: Vec<PrivateMessage> = messages.clone();
                for kept in chat.messages.drain(..) {
                    if kept.id == 0 || !merged.iter().any(|m| m.id == kept.id) {
                        merged.push(kept);
                    }
                }
                merged.sort_by_key(|m| (m.id == 0, m.id));
                chat.messages = merged;
                chat.more = *more;
                chat.loaded = true;
            }
            ServerMsg::BuurChanged { buur } => {
                self.requests.retain(|r| r.user != buur.user);
                match self.list.iter_mut().find(|b| b.user == buur.user) {
                    Some(known) => *known = buur.clone(),
                    None => {
                        self.list.push(buur.clone());
                        self.message = tekst!(NuVriend, name = buur.name);
                    }
                }
                if let Some(chat) = self.chats.get_mut(&buur.user.0) {
                    chat.name.clone_from(&buur.name);
                }
                sort(&mut self.list);
            }
            ServerMsg::BuurRemoved { user } => {
                self.list.retain(|b| b.user != *user);
                self.invites.retain(|i| i.user != *user);
            }
            ServerMsg::Invited { user, .. } if self.is_blocked(*user) => {}
            ServerMsg::Invited { user, name, room } => {
                self.invites.retain(|i| i.user != *user);
                self.invites.push(Uitnodiging {
                    user: *user,
                    name: name.clone(),
                    room: room.clone(),
                });
                if self.invites.len() > MAX_INVITES {
                    self.invites.remove(0);
                }
                return Some(tekst!(NodigtJeUit, name, room = room.name));
            }
            ServerMsg::RoomSnapshot { room, .. } => {
                // Wherever we are invited to, there we are now.
                self.invites.retain(|i| i.room.id != room.id);
            }
            ServerMsg::Notice { text } if self.inviting => {
                self.inviting = false;
                self.message.clone_from(text);
            }
            ServerMsg::Error { code, message }
                if self.inviting
                    && matches!(
                        code,
                        ErrorCode::NoRights
                            | ErrorCode::BadTarget
                            | ErrorCode::Banned
                            | ErrorCode::NotInRoom
                            | ErrorCode::RateLimited
                            | ErrorCode::BuurAway
                            | ErrorCode::NotBuren
                    ) =>
            {
                self.inviting = false;
                self.message.clone_from(message);
                return Some(message.clone());
            }
            ServerMsg::BlockList { players } => {
                self.blocked.clone_from(players);
                for player in players {
                    self.forget(player.user.0);
                }
            }
            ServerMsg::BuurRequested { request } => {
                if !self.is_blocked(request.user)
                    && !self.requests.iter().any(|r| r.user == request.user)
                {
                    self.requests.push(request.clone());
                    return Some(tekst!(WilVriendZijn, name = request.name));
                }
            }
            ServerMsg::BuurAsked { name } => {
                self.message = tekst!(VerzoekGestuurd, name);
            }
            ServerMsg::PrivateMsg { msg } => {
                let mine = self.me == Some(msg.from.0);
                let other = if mine { msg.to.0 } else { msg.from.0 };
                if self.is_blocked(UserId(other)) {
                    return None;
                }
                if !self.add(other, msg) || mine {
                    return None;
                }
                if self.reading(other) {
                    if msg.id > 0 {
                        self.outbox.push(ClientMsg::ChatRead {
                            with: UserId(other),
                            upto: msg.id,
                        });
                    }
                } else {
                    if let Some(chat) = self.chats.get_mut(&other) {
                        chat.unread += 1;
                    }
                    return Some(tekst!(NieuwBericht, name = self.name_of(other)));
                }
            }
            ServerMsg::Error { code, message }
                if matches!(
                    code,
                    ErrorCode::NotBuren
                        | ErrorCode::TooManyBuren
                        | ErrorCode::BuurAway
                        | ErrorCode::UnknownPlayer
                        | ErrorCode::BadChat
                ) && (self.open || !self.windows.is_empty()) =>
            {
                self.message.clone_from(message);
                return Some(message.clone());
            }
            _ => {}
        }
        None
    }

    /// Applies one key press to the field that has the keys.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> BurenKey {
        let (field, max) = match self.focus {
            Focus::Line(user) => (
                &mut self.chats.entry(user).or_default().line,
                MAX_PRIVATE_CHARS,
            ),
            _ => (&mut self.name, MAX_NAME_CHARS),
        };
        match key {
            Key::Enter => return BurenKey::Submit,
            Key::Escape => return BurenKey::Escape,
            Key::Backspace => {
                field.pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && field.chars().count() < max {
                        field.push(c);
                    }
                }
            }
        }
        BurenKey::Typed
    }

    /// Invites Vriend `n` of the list to the plek we are in.
    pub fn invite(&mut self, n: usize) -> Option<ClientMsg> {
        let buur = self.list.get(n).filter(|b| b.online)?;
        self.inviting = true;
        Some(ClientMsg::Invite { user: buur.user })
    }

    /// The invitation on screen: the newest.
    pub fn shown_invite(&self) -> Option<&Uitnodiging> {
        self.invites.last()
    }

    /// Answers the invitation on screen: going there enters its plek.
    pub fn answer_invite(&mut self, go: bool) -> Option<ClientMsg> {
        let invite = self.invites.pop()?;
        if !go {
            return None;
        }
        self.invites.retain(|i| i.room.id != invite.room.id);
        Some(ClientMsg::JoinRoom {
            room_id: invite.room.id,
            password: None,
        })
    }

    /// The request for the name in the field, if it is a valid name.
    pub fn ask(&mut self) -> Option<ClientMsg> {
        let name = self.name.trim().to_owned();
        if !valid_name(&name) {
            self.message = Tekst::TypNaamSpelerAccount.tekst().to_owned();
            return None;
        }
        self.name.clear();
        self.message = tekst!(Vragen, name);
        Some(ClientMsg::AskBuur { name })
    }

    /// The typed message in the window with `user`. Only to a Vriend.
    pub fn send_line(&mut self, user: u64) -> Option<ClientMsg> {
        if !self.is_buur(user) {
            return None;
        }
        let chat = self.chats.get_mut(&user)?;
        let text = clean_private(&chat.line)?;
        chat.line.clear();
        Some(ClientMsg::SendPrivate {
            to: UserId(user),
            text,
        })
    }

    /// The question for older messages with `user`.
    pub fn older(&self, user: u64) -> Option<ClientMsg> {
        let chat = self.chats.get(&user).filter(|c| c.more)?;
        let before = chat
            .messages
            .iter()
            .map(|m| m.id)
            .filter(|id| *id > 0)
            .min();
        Some(ClientMsg::ChatHistory {
            with: UserId(user),
            before,
        })
    }
}

/// The plek or state under a name in the lade.
pub fn place_text(buur: &Buur) -> String {
    match (&buur.place, buur.online) {
        (Some(place), _) => place.name.clone(),
        (None, true) => tekst!(RijOnline, name = "")
            .trim_start_matches(" | ")
            .to_owned(),
        (None, false) => tekst!(RijOffline, name = "")
            .trim_start_matches(" | ")
            .to_owned(),
    }
}

/// The text of a row in the list, name and where.
pub fn row_text(buur: &Buur) -> String {
    match (&buur.place, buur.online) {
        (Some(place), _) => format!("{} | {}", buur.name, place.name),
        (None, true) => tekst!(RijOnline, name = buur.name),
        (None, false) => tekst!(RijOffline, name = buur.name),
    }
}

/// When a message was sent, as a player reads it: the time today, else
/// "Gisteren" or the day, then the time. `offset` is the local time
/// zone in seconds east of UTC.
pub fn when(sent_at: i64, now: i64, offset: i64) -> String {
    const DAY: i64 = 24 * 60 * 60;
    let local = sent_at + offset;
    let day = local.div_euclid(DAY);
    let today = (now + offset).div_euclid(DAY);
    let secs = local.rem_euclid(DAY);
    let clock = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
    match today - day {
        0 => clock,
        1 => format!("{} {clock}", Tekst::Gisteren.tekst().to_lowercase()),
        _ => {
            // Day and month from the days since 1970 (civil from days).
            let z = day + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            format!("{d}-{m} {clock}")
        }
    }
}

/// Seconds since 1970 and the local offset in seconds.
pub(crate) fn clock_now() -> (i64, i64) {
    #[cfg(target_arch = "wasm32")]
    {
        let date = js_sys::Date::new_0();
        let now = (js_sys::Date::now() / 1000.0) as i64;
        let offset = -(date.get_timezone_offset() as i64) * 60;
        (now, offset)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        (now, 0)
    }
}

/// The colour of a Vriend: one of the clothes colours, the same each time.
pub fn friend_colour(user: u64) -> Color {
    let n = palette::BODY_COLOURS.len() as u64;
    palette::BODY_COLOURS[usize::try_from(user % n).unwrap_or(0)]
}

/// What a button does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurenButton {
    /// The Vrienden button: opens and closes the lade.
    Toggle,
    /// The Chats button: opens and closes the list of conversations.
    ToggleInbox,
    Close,
    TabVrienden,
    TabVerzoeken,
    /// Go to the plek of Vriend `n` in the list.
    Follow(usize),
    /// Ask Vriend `n`, in the same plek, to ruil.
    Ruil(usize),
    /// Invite Vriend `n` to the plek we are in.
    Invite(usize),
    /// Answer the invitation on screen: go there, or not.
    AnswerInvite(bool),
    /// Open the chat with Vriend `n` in the list.
    Talk(usize),
    Accept(usize),
    Decline(usize),
    FocusName,
    Ask,
    /// Open conversation `n` of the Chats list.
    Inbox(usize),
    /// In chat window `slot`.
    FocusLine(usize),
    Send(usize),
    Older(usize),
    Menu(usize),
    Minimise(usize),
    CloseWindow(usize),
    Report(usize, usize),
    Remove(usize),
    /// Blokkeer wie in chatvenster `slot` staat.
    Block(usize),
    /// Deblokkeer speler `n` uit de lijst van geblokkeerden.
    Unblock(usize),
    /// Open the conversation of tile `n`.
    Tile(usize),
}

/// Parts that show or hide.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Lade,
    TabVrienden,
    TabVerzoeken,
    Row(usize),
    Request(usize),
    Blocked(usize),
    Inbox,
    InboxRow(usize),
    Window(usize),
    Strip(usize),
    Menu(usize),
    Bubble(usize, usize),
    Tiles,
    Tile(usize),
    TileUnread(usize),
    Badge,
    InboxBadge,
    /// The card with an invitation.
    Invite,
    Dot(usize),
    Face(usize),
    InboxFace(usize),
    InboxUnread(usize),
}

/// Texts that change.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Invite,
    Badge,
    InboxBadge,
    TabVrienden,
    TabVerzoeken,
    Empty,
    RowName(usize),
    RowPlace(usize),
    RowInitial(usize),
    Request(usize),
    BlockedHead,
    Blocked(usize),
    Name,
    Message,
    InboxEmpty,
    InboxName(usize),
    InboxLast(usize),
    InboxWhen(usize),
    InboxInitial(usize),
    InboxUnread(usize),
    WinName(usize),
    WinPlace(usize),
    WinNote(usize),
    Bubble(usize, usize),
    When(usize, usize),
    Typed(usize),
    Tile(usize),
    TileUnread(usize),
}

// The light "Speelblok" look of the visitekaartje: cream faces, a 2 px ink
// rim, a coloured strip on top.
const FACE: Color = Color::srgb(0.965, 0.949, 0.918);
const WHITE: Color = Color::srgb(1.0, 1.0, 1.0);
const HINT: Color = Color::srgb(0.353, 0.329, 0.439);
const PINK: Color = Color::srgb(1.0, 0.416, 0.541);
const PINK_BODY: Color = Color::srgb(1.0, 0.941, 0.953);
const CYAN: Color = Color::srgb(0.541, 0.863, 0.941);
const CYAN_BODY: Color = Color::srgb(0.933, 0.980, 0.992);
const GREEN: Color = Color::srgb(0.290, 0.753, 0.478);
const MINE: Color = Color::srgb(0.867, 0.953, 0.894);
const REQUEST: Color = Color::srgb(1.0, 0.965, 0.839);
const SHADOW: Color = Color::srgba(0.169, 0.137, 0.251, 0.45);
const ONLINE_TEXT: Color = Color::srgb(0.180, 0.420, 0.278);

/// The Vrienden lade, the Chats list and the chat windows. Online only.
pub struct BurenPlugin;

impl Plugin for BurenPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<BurenUi>()
            .add_systems(Startup, spawn_panels)
            .add_systems(
                Update,
                (
                    receive,
                    fit_windows,
                    press_buttons,
                    type_in_fields,
                    close_for_other_panels,
                    send_outbox,
                )
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panels, colour_buttons).in_set(room::RoomSystems::Views),
            );
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

/// A block button: ink rim, thicker at the bottom, like a block you can
/// press.
fn face(action: BurenButton, width: Val, height: f32) -> impl Bundle {
    face_as(action, width, height, look_of(action))
}

/// The kit look of a button.
fn look_of(action: BurenButton) -> Look {
    match action {
        BurenButton::Close | BurenButton::CloseWindow(_) => Look::Close,
        BurenButton::Remove(_) | BurenButton::Block(_) => Look::Danger,
        BurenButton::Talk(_) | BurenButton::Accept(_) | BurenButton::Send(_) => Look::Primary,
        BurenButton::TabVrienden | BurenButton::TabVerzoeken => Look::Tab,
        _ => Look::Button,
    }
}

fn face_as(action: BurenButton, width: Val, height: f32, look: Look) -> impl Bundle {
    (
        ClickButton,
        action,
        look,
        Node {
            width,
            height: Val::Px(height),
            padding: UiRect::horizontal(Val::Px(8.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::new(Val::Px(2.0), Val::Px(2.0), Val::Px(2.0), Val::Px(4.0)),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

fn button(label: &str, action: BurenButton, width: Val) -> impl Bundle {
    (
        face(action, width, 30.0),
        children![(text(label, 13.0, palette::INK), crate::uikit::Label)],
    )
}

fn labelled(action: BurenButton, label: Label, width: Val, height: f32) -> impl Bundle {
    (
        face(action, width, height),
        children![(
            label,
            text("", 13.0, palette::INK),
            TextLayout::no_wrap(),
            crate::uikit::Label
        )],
    )
}

fn field(action: BurenButton, label: Label) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            flex_grow: 1.0,
            height: Val::Px(32.0),
            padding: UiRect::horizontal(Val::Px(8.0)),
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            ..default()
        },
        Look::Field,
        children![(label, text("", 13.0, palette::INK), TextLayout::no_wrap())],
    )
}

/// A small counter, top right of its button.
fn badge(part: Part, label: Label) -> impl Bundle {
    (
        part,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            top: Val::Px(-9.0),
            right: Val::Px(-9.0),
            min_width: Val::Px(20.0),
            height: Val::Px(20.0),
            padding: UiRect::horizontal(Val::Px(4.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        Look::Badge,
        children![(label, text("", 11.0, palette::INK), crate::uikit::Label)],
    )
}

/// A square head in the colour of the Vriend, with their first letter.
fn head(part: Part, label: Label, size: f32) -> impl Bundle {
    (
        part,
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(2.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(palette::INK),
        BackgroundColor(FACE),
        children![(label, text("", size * 0.5, palette::INK))],
    )
}

fn row() -> Node {
    Node {
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A window: ink rim, a coloured strip with the title and buttons.
fn window_node(part: Part, width: f32, top: Option<f32>) -> impl Bundle {
    (
        part,
        Solid,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            top: top.map_or(Val::Auto, Val::Px),
            bottom: if top.is_some() {
                Val::Auto
            } else {
                Val::Px(12.0)
            },
            right: Val::Px(12.0),
            width: Val::Px(width),
            max_width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        Look::Panel,
    )
}

fn strip(colour: Color) -> impl Bundle {
    (
        Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            padding: UiRect::new(Val::Px(10.0), Val::Px(5.0), Val::Px(5.0), Val::Px(6.0)),
            border: UiRect::bottom(Val::Px(2.0)),
            ..default()
        },
        BorderColor::all(palette::INK),
        BackgroundColor(colour),
    )
}

fn small(label: &str, action: BurenButton, look: Look) -> impl Bundle {
    (
        face_as(action, Val::Px(28.0), 28.0, look),
        children![(text(label, 13.0, palette::INK), crate::uikit::Label)],
    )
}

fn spawn_panels(mut commands: Commands, bars: Option<Res<crate::uikit::Toolbars>>) {
    use crate::uikit::{Bar, PixelIcon, slot, spawn_tool};
    // The two tools in the werkbalk, each with a counter.
    let vrienden = spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Bottom,
        slot::VRIENDEN,
        PixelIcon::Buren,
        BurenButton::Toggle,
    );
    commands.entity(vrienden).with_children(|b| {
        b.spawn(text(Tekst::Vrienden.tekst(), 13.0, palette::INK));
        b.spawn(badge(Part::Badge, Label::Badge));
    });
    let chats = spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Bottom,
        slot::CHATS,
        PixelIcon::Chats,
        BurenButton::ToggleInbox,
    );
    commands.entity(chats).with_children(|b| {
        b.spawn(text(Tekst::Chats.tekst(), 13.0, palette::INK));
        b.spawn(badge(Part::InboxBadge, Label::InboxBadge));
    });

    spawn_lade(&mut commands);
    spawn_inbox(&mut commands);
    spawn_invite(&mut commands);
    for slot in 0..MAX_WINDOWS {
        spawn_window(&mut commands, slot);
    }
    // The tiles of minimised conversations.
    commands
        .spawn((
            Part::Tiles,
            Solid,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.0),
                right: Val::Px(12.0),
                flex_direction: FlexDirection::ColumnReverse,
                row_gap: Val::Px(8.0),
                ..default()
            },
        ))
        .with_children(|tiles| {
            for t in 0..MAX_TILES {
                tiles
                    .spawn((
                        Part::Tile(t),
                        labelled(BurenButton::Tile(t), Label::Tile(t), Val::Px(130.0), 38.0),
                    ))
                    .with_children(|tile| {
                        tile.spawn(badge(Part::TileUnread(t), Label::TileUnread(t)));
                    });
            }
        });
}

/// The card with an invitation, at the top in the middle, under the
/// doorbell question.
fn spawn_invite(commands: &mut Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(104.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|centre| {
            centre
                .spawn((
                    Part::Invite,
                    Solid,
                    Node {
                        display: Display::None,
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        padding: UiRect::new(
                            Val::Px(12.0),
                            Val::Px(8.0),
                            Val::Px(7.0),
                            Val::Px(9.0),
                        ),
                        border: UiRect::all(Val::Px(2.0)),
                        max_width: Val::Px(440.0),
                        ..default()
                    },
                    BorderColor::all(palette::INK),
                    BackgroundColor(REQUEST),
                ))
                .with_children(|card| {
                    card.spawn((
                        Label::Invite,
                        text("", 14.0, palette::INK),
                        Node {
                            flex_shrink: 1.0,
                            ..default()
                        },
                    ));
                    card.spawn((
                        face(BurenButton::AnswerInvite(true), Val::Auto, 30.0),
                        children![text(Tekst::GaErheen.tekst(), 13.0, palette::INK)],
                    ));
                    card.spawn(button(
                        Tekst::Nee.tekst(),
                        BurenButton::AnswerInvite(false),
                        Val::Auto,
                    ));
                });
        });
}

fn spawn_lade(commands: &mut Commands) {
    commands
        .spawn((
            Part::Lade,
            Solid,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                right: Val::Px(0.0),
                width: Val::Px(LADE_WIDTH),
                max_width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                border: UiRect::left(Val::Px(2.0)),
                ..default()
            },
            BorderColor::all(palette::INK),
            BackgroundColor(PINK_BODY),
            BoxShadow::new(
                SHADOW,
                Val::Px(-6.0),
                Val::Px(0.0),
                Val::Px(0.0),
                Val::Px(0.0),
            ),
        ))
        .with_children(|lade| {
            crate::uikit::spawn_drawer_bar(
                lade,
                crate::uikit::Accent::Pink,
                crate::uikit::PixelIcon::Buren,
                Tekst::Vrienden.tekst(),
                (),
                BurenButton::Close,
            );
            // Veel vrienden: de lijst scrolt (wiel of vinger).
            lade.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(7.0),
                padding: UiRect::all(Val::Px(10.0)),
                overflow: Overflow::scroll_y(),
                flex_grow: 1.0,
                ..default()
            })
            .with_children(|body| {
                body.spawn(row()).with_children(|tabs| {
                    tabs.spawn(labelled(
                        BurenButton::TabVrienden,
                        Label::TabVrienden,
                        Val::Auto,
                        30.0,
                    ));
                    tabs.spawn(labelled(
                        BurenButton::TabVerzoeken,
                        Label::TabVerzoeken,
                        Val::Auto,
                        30.0,
                    ));
                });
                // Tab Vrienden.
                body.spawn((
                    Part::TabVrienden,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                ))
                .with_children(|tab| {
                    tab.spawn(row()).with_children(|r| {
                        r.spawn(field(BurenButton::FocusName, Label::Name));
                        r.spawn(button(
                            Tekst::Vraag.tekst(),
                            BurenButton::Ask,
                            Val::Px(64.0),
                        ));
                    });
                    tab.spawn((
                        Label::Empty,
                        text("", 13.0, HINT),
                        Node {
                            max_width: Val::Px(LADE_WIDTH - 24.0),
                            ..default()
                        },
                    ));
                    for i in 0..MAX_ROWS {
                        tab.spawn((
                            Part::Row(i),
                            Node {
                                column_gap: Val::Px(8.0),
                                align_items: AlignItems::Center,
                                padding: UiRect::new(
                                    Val::Px(6.0),
                                    Val::Px(6.0),
                                    Val::Px(5.0),
                                    Val::Px(7.0),
                                ),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(palette::INK),
                            BackgroundColor(WHITE),
                        ))
                        .with_children(|r| {
                            r.spawn(head(Part::Face(i), Label::RowInitial(i), 32.0))
                                .with_children(|h| {
                                    h.spawn((
                                        Part::Dot(i),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            right: Val::Px(-5.0),
                                            bottom: Val::Px(-5.0),
                                            width: Val::Px(10.0),
                                            height: Val::Px(10.0),
                                            border: UiRect::all(Val::Px(2.0)),
                                            ..default()
                                        },
                                        BorderColor::all(palette::INK),
                                        BackgroundColor(GREEN),
                                    ));
                                });
                            r.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                overflow: Overflow::clip(),
                                ..default()
                            })
                            .with_children(|names| {
                                names.spawn((
                                    Label::RowName(i),
                                    text("", 14.0, palette::INK),
                                    TextLayout::no_wrap(),
                                ));
                                names.spawn((
                                    Label::RowPlace(i),
                                    text("", 12.0, HINT),
                                    TextLayout::no_wrap(),
                                ));
                            });
                            r.spawn(button(
                                Tekst::GaNaar.tekst(),
                                BurenButton::Follow(i),
                                Val::Auto,
                            ));
                            r.spawn(button(
                                Tekst::NodigUit.tekst(),
                                BurenButton::Invite(i),
                                Val::Auto,
                            ));
                            r.spawn(button(Tekst::Ruil.tekst(), BurenButton::Ruil(i), Val::Auto));
                            r.spawn((
                                face(BurenButton::Talk(i), Val::Auto, 30.0),
                                children![text(Tekst::Chat.tekst(), 13.0, palette::INK)],
                            ));
                        });
                    }
                });
                // Tab Verzoeken.
                body.spawn((
                    Part::TabVerzoeken,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                ))
                .with_children(|tab| {
                    for i in 0..MAX_REQUESTS {
                        tab.spawn((
                            Part::Request(i),
                            Node {
                                column_gap: Val::Px(6.0),
                                align_items: AlignItems::Center,
                                padding: UiRect::new(
                                    Val::Px(8.0),
                                    Val::Px(6.0),
                                    Val::Px(5.0),
                                    Val::Px(7.0),
                                ),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(palette::INK),
                            BackgroundColor(REQUEST),
                        ))
                        .with_children(|r| {
                            r.spawn((
                                Node {
                                    flex_grow: 1.0,
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                children![(
                                    Label::Request(i),
                                    text("", 13.0, palette::INK),
                                    TextLayout::no_wrap()
                                )],
                            ));
                            r.spawn((
                                face(BurenButton::Accept(i), Val::Auto, 30.0),
                                children![text(Tekst::Ja.tekst(), 13.0, palette::INK)],
                            ));
                            r.spawn(button(
                                Tekst::Nee.tekst(),
                                BurenButton::Decline(i),
                                Val::Auto,
                            ));
                        });
                    }
                    tab.spawn((Label::BlockedHead, text("", 14.0, palette::INK)));
                    for i in 0..MAX_BLOCKED_ROWS {
                        tab.spawn((
                            Part::Blocked(i),
                            Node {
                                column_gap: Val::Px(6.0),
                                align_items: AlignItems::Center,
                                padding: UiRect::new(
                                    Val::Px(8.0),
                                    Val::Px(6.0),
                                    Val::Px(5.0),
                                    Val::Px(7.0),
                                ),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(palette::INK),
                            BackgroundColor(WHITE),
                        ))
                        .with_children(|r| {
                            r.spawn((
                                Node {
                                    flex_grow: 1.0,
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                children![(
                                    Label::Blocked(i),
                                    text("", 13.0, palette::INK),
                                    TextLayout::no_wrap()
                                )],
                            ));
                            r.spawn(button(
                                Tekst::Deblokkeer.tekst(),
                                BurenButton::Unblock(i),
                                Val::Auto,
                            ));
                        });
                    }
                });
                body.spawn((
                    Label::Message,
                    text("", 13.0, HINT),
                    Node {
                        max_width: Val::Px(LADE_WIDTH - 24.0),
                        ..default()
                    },
                ));
            });
        });
}

fn spawn_inbox(commands: &mut Commands) {
    commands
        .spawn(window_node(Part::Inbox, 290.0, Some(84.0)))
        .with_children(|inbox| {
            crate::uikit::spawn_flush_bar(
                inbox,
                crate::uikit::Accent::Sky,
                crate::uikit::PixelIcon::Chats,
                Tekst::Chats.tekst(),
                (),
                BurenButton::ToggleInbox,
            );
            inbox
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        padding: UiRect::all(Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(CYAN_BODY),
                ))
                .with_children(|list| {
                    list.spawn((
                        Label::InboxEmpty,
                        text("", 13.0, HINT),
                        Node {
                            max_width: Val::Px(260.0),
                            ..default()
                        },
                    ));
                    for i in 0..MAX_INBOX {
                        list.spawn((
                            Part::InboxRow(i),
                            ClickButton,
                            BurenButton::Inbox(i),
                            Node {
                                column_gap: Val::Px(8.0),
                                align_items: AlignItems::Center,
                                padding: UiRect::new(
                                    Val::Px(6.0),
                                    Val::Px(6.0),
                                    Val::Px(4.0),
                                    Val::Px(6.0),
                                ),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(palette::INK),
                            BackgroundColor(WHITE),
                        ))
                        .with_children(|r| {
                            r.spawn(head(Part::InboxFace(i), Label::InboxInitial(i), 30.0));
                            r.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                overflow: Overflow::clip(),
                                ..default()
                            })
                            .with_children(|t| {
                                t.spawn(Node {
                                    justify_content: JustifyContent::SpaceBetween,
                                    column_gap: Val::Px(6.0),
                                    ..default()
                                })
                                .with_children(|top| {
                                    top.spawn((
                                        Label::InboxName(i),
                                        text("", 14.0, palette::INK),
                                        TextLayout::no_wrap(),
                                    ));
                                    top.spawn((
                                        Label::InboxWhen(i),
                                        text("", 11.0, HINT),
                                        TextLayout::no_wrap(),
                                    ));
                                });
                                t.spawn((
                                    Label::InboxLast(i),
                                    text("", 12.0, HINT),
                                    TextLayout::no_wrap(),
                                ));
                            });
                            r.spawn((
                                Part::InboxUnread(i),
                                Node {
                                    min_width: Val::Px(20.0),
                                    height: Val::Px(20.0),
                                    padding: UiRect::horizontal(Val::Px(4.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BorderColor::all(palette::INK),
                                BackgroundColor(PINK),
                                children![(Label::InboxUnread(i), text("", 11.0, palette::INK))],
                            ));
                        });
                    }
                });
        });
}

fn spawn_window(commands: &mut Commands, slot: usize) {
    commands
        .spawn(window_node(Part::Window(slot), CHAT_WIDTH, None))
        .with_children(|win| {
            win.spawn((Part::Strip(slot), strip(CYAN)))
                .with_children(|s| {
                    s.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        overflow: Overflow::clip(),
                        ..default()
                    })
                    .with_children(|names| {
                        names.spawn((
                            Label::WinName(slot),
                            text("", 16.0, palette::INK),
                            TextLayout::no_wrap(),
                        ));
                        names.spawn((
                            Label::WinPlace(slot),
                            text("", 11.0, palette::INK),
                            TextLayout::no_wrap(),
                        ));
                    });
                    s.spawn(small("...", BurenButton::Menu(slot), Look::Button));
                    s.spawn(small("_", BurenButton::Minimise(slot), Look::Button));
                    s.spawn((crate::uikit::close_button(), BurenButton::CloseWindow(slot)));
                });
            // The menu: report the conversation, or stop being Vrienden.
            win.spawn((
                Part::Menu(slot),
                Node {
                    display: Display::None,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(5.0),
                    row_gap: Val::Px(5.0),
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(8.0)),
                    border: UiRect::bottom(Val::Px(2.0)),
                    ..default()
                },
                BorderColor::all(palette::INK),
                BackgroundColor(REQUEST),
            ))
            .with_children(|menu| {
                menu.spawn(text(Tekst::MeldGesprek.tekst(), 13.0, palette::INK));
                for (k, reason) in ReportReason::ALL.iter().enumerate() {
                    menu.spawn(button(
                        reason.label(),
                        BurenButton::Report(slot, k),
                        Val::Auto,
                    ));
                }
                menu.spawn((
                    face(BurenButton::Remove(slot), Val::Auto, 30.0),
                    children![text(Tekst::GeenVriendenMeer.tekst(), 13.0, palette::INK)],
                ));
                menu.spawn((
                    face(BurenButton::Block(slot), Val::Auto, 30.0),
                    children![text(Tekst::Blokkeer.tekst(), 13.0, palette::INK)],
                ));
            });
            win.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(5.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    min_height: Val::Px(120.0),
                    justify_content: JustifyContent::FlexEnd,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.969, 0.953, 0.980)),
            ))
            .with_children(|lines| {
                lines.spawn((
                    ClickButton,
                    BurenButton::Older(slot),
                    Node {
                        align_self: AlignSelf::Center,
                        height: Val::Px(26.0),
                        padding: UiRect::horizontal(Val::Px(8.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::new(Val::Px(2.0), Val::Px(2.0), Val::Px(2.0), Val::Px(4.0)),
                        ..default()
                    },
                    BorderColor::all(palette::INK),
                    BackgroundColor(FACE),
                    children![text(Tekst::OudereBerichten.tekst(), 12.0, palette::INK)],
                ));
                for i in 0..SHOWN_LINES {
                    lines
                        .spawn((
                            Part::Bubble(slot, i),
                            Node {
                                max_width: Val::Px(CHAT_WIDTH - 50.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::new(
                                    Val::Px(8.0),
                                    Val::Px(8.0),
                                    Val::Px(3.0),
                                    Val::Px(5.0),
                                ),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(palette::INK),
                            BackgroundColor(WHITE),
                        ))
                        .with_children(|b| {
                            b.spawn((Label::Bubble(slot, i), text("", 13.0, palette::INK)));
                            b.spawn((Label::When(slot, i), text("", 10.0, HINT)));
                        });
                }
                lines.spawn((
                    Label::WinNote(slot),
                    text("", 12.0, HINT),
                    Node {
                        max_width: Val::Px(CHAT_WIDTH - 20.0),
                        ..default()
                    },
                ));
            });
            win.spawn((
                Node {
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(7.0)),
                    border: UiRect::top(Val::Px(2.0)),
                    ..default()
                },
                BorderColor::all(palette::INK),
                BackgroundColor(WHITE),
            ))
            .with_children(|bar| {
                bar.spawn(field(BurenButton::FocusLine(slot), Label::Typed(slot)));
                bar.spawn((
                    face(BurenButton::Send(slot), Val::Auto, 32.0),
                    children![text(Tekst::Stuur.tekst(), 13.0, palette::INK)],
                ));
            });
        });
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut ui: ResMut<BurenUi>,
    mut meldingen: MessageWriter<Melding>,
) {
    for Incoming(msg) in incoming.read() {
        if let Some(note) = ui.receive(msg) {
            meldingen.write(Melding::info(note));
        }
    }
}

/// One chat window on a narrow screen, two on a wide one.
fn fit_windows(windows: Query<&Window, With<PrimaryWindow>>, mut ui: ResMut<BurenUi>) {
    let Ok(window) = windows.single() else {
        return;
    };
    let n = if window.width() < NARROW {
        1
    } else {
        MAX_WINDOWS
    };
    if ui.room_for != n {
        ui.fit(n);
    }
}

fn send_outbox(mut ui: ResMut<BurenUi>, mut outgoing: MessageWriter<Outgoing>) {
    if ui.outbox.is_empty() {
        return;
    }
    for msg in std::mem::take(&mut ui.outbox) {
        outgoing.write(Outgoing(msg));
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&BurenButton>,
    mut ui: ResMut<BurenUi>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        let window = |ui: &BurenUi, slot: usize| ui.windows.get(slot).copied();
        match *action {
            BurenButton::Toggle => {
                ui.open = !ui.open;
                ui.inbox = false;
                ui.message.clear();
                if ui.open && !ui.requests.is_empty() && ui.list.is_empty() {
                    ui.tab = Tab::Verzoeken;
                }
            }
            BurenButton::ToggleInbox => {
                ui.inbox = !ui.inbox;
                if ui.inbox {
                    ui.open = false;
                }
            }
            BurenButton::Close => ui.open = false,
            BurenButton::TabVrienden => ui.tab = Tab::Vrienden,
            BurenButton::TabVerzoeken => {
                ui.tab = Tab::Verzoeken;
                if ui.focus == Focus::Name {
                    ui.focus = Focus::None;
                }
            }
            BurenButton::Follow(i) => {
                if let Some(buur) = ui.list.get(i).filter(|b| b.place.is_some()) {
                    outgoing.write(Outgoing(ClientMsg::FollowBuur { user: buur.user }));
                    ui.open = false;
                }
            }
            BurenButton::Ruil(i) => {
                if let Some(buur) = ui.list.get(i) {
                    let (user, name) = (buur.user, buur.name.clone());
                    outgoing.write(Outgoing(ClientMsg::RuilAsk { user }));
                    ui.message = tekst!(GevraagdWilRuilen, name);
                }
            }
            BurenButton::Invite(i) => {
                if let Some(msg) = ui.invite(i) {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::AnswerInvite(go) => {
                if let Some(msg) = ui.answer_invite(go) {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::Talk(i) => {
                if let Some(user) = ui.list.get(i).map(|b| b.user.0) {
                    ui.open_chat(user);
                }
            }
            BurenButton::Accept(i) | BurenButton::Decline(i) => {
                if let Some(request) = ui.requests.get(i).cloned() {
                    ui.requests.remove(i);
                    outgoing.write(Outgoing(ClientMsg::AnswerBuur {
                        user: request.user,
                        accept: matches!(action, BurenButton::Accept(_)),
                    }));
                    if ui.requests.is_empty() {
                        ui.tab = Tab::Vrienden;
                    }
                }
            }
            BurenButton::FocusName => ui.focus = Focus::Name,
            BurenButton::Ask => {
                if let Some(msg) = ui.ask() {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::Inbox(i) => {
                if let Some(user) = ui.inbox_order().get(i).copied() {
                    ui.open_chat(user);
                }
            }
            BurenButton::FocusLine(slot) => {
                if let Some(user) = window(&ui, slot) {
                    ui.focus = Focus::Line(user);
                    ui.read(user);
                }
            }
            BurenButton::Send(slot) => {
                if let Some(msg) = window(&ui, slot).and_then(|user| ui.send_line(user)) {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::Older(slot) => {
                if let Some(msg) = window(&ui, slot).and_then(|user| ui.older(user)) {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::Menu(slot) => {
                if let Some(chat) = window(&ui, slot).and_then(|user| ui.chats.get_mut(&user)) {
                    chat.menu = !chat.menu;
                }
            }
            BurenButton::Minimise(slot) => ui.minimise(slot),
            BurenButton::CloseWindow(slot) => ui.close_window(slot),
            BurenButton::Report(slot, k) => {
                if let (Some(user), Some(reason)) = (window(&ui, slot), ReportReason::ALL.get(k)) {
                    outgoing.write(Outgoing(ClientMsg::ReportChat {
                        with: UserId(user),
                        reason: *reason,
                    }));
                    if let Some(chat) = ui.chats.get_mut(&user) {
                        chat.menu = false;
                    }
                }
            }
            BurenButton::Remove(slot) => {
                if let Some(user) = window(&ui, slot) {
                    if ui.is_buur(user) {
                        outgoing.write(Outgoing(ClientMsg::RemoveBuur { user: UserId(user) }));
                    }
                    if let Some(chat) = ui.chats.get_mut(&user) {
                        chat.menu = false;
                    }
                }
            }
            BurenButton::Block(slot) => {
                if let Some(user) = window(&ui, slot) {
                    outgoing.write(Outgoing(ClientMsg::Block { user: UserId(user) }));
                    ui.close_window(slot);
                }
            }
            BurenButton::Unblock(i) => {
                if let Some(player) = ui.blocked.get(i).cloned() {
                    ui.blocked.remove(i);
                    outgoing.write(Outgoing(ClientMsg::Unblock { user: player.user }));
                    ui.message = tekst!(GedeblokkeerdNaam, name = player.name);
                }
            }
            BurenButton::Tile(t) => {
                if let Some(user) = ui.tiles.get(t).copied() {
                    ui.open_chat(user);
                }
            }
        }
    }
}

fn type_in_fields(
    mut keys: MessageReader<KeyboardInput>,
    mut ui: ResMut<BurenUi>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let typing = ui.typing();
    if taken.buren != typing {
        taken.buren = typing;
    }
    if !typing {
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match ui.key(&key.logical_key, key.text.as_deref()) {
            BurenKey::Submit => {
                let msg = match ui.focus {
                    Focus::Line(user) => ui.send_line(user),
                    _ => ui.ask(),
                };
                if let Some(msg) = msg {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenKey::Escape => {
                if let Focus::Line(user) = ui.focus
                    && let Some(slot) = ui.windows.iter().position(|u| *u == user)
                {
                    ui.minimise(slot);
                } else {
                    ui.open = false;
                }
                ui.focus = Focus::None;
            }
            BurenKey::Typed => {}
        }
    }
}

/// The Markt, the Plattegrond, the plek settings and the login form take
/// the same place on screen as the lade and the Chats list: one at a time.
fn close_for_other_panels(
    mut ui: ResMut<BurenUi>,
    mut markt: Option<ResMut<MarktUi>>,
    mut plekken: Option<ResMut<Plekken>>,
    mut account: Option<ResMut<AccountForm>>,
) {
    let others_opened = markt.as_ref().is_some_and(|m| m.is_changed() && m.open)
        || plekken
            .as_ref()
            .is_some_and(|p| p.is_changed() && (p.map_open || p.settings_open))
        || account.as_ref().is_some_and(|a| a.is_changed() && a.open);
    let ours = ui.open || ui.inbox;
    if ui.is_changed() && ours {
        if let Some(markt) = markt.as_mut().filter(|m| m.open) {
            markt.open = false;
        }
        if let Some(plekken) = plekken.as_mut().filter(|p| p.map_open || p.settings_open) {
            plekken.map_open = false;
            plekken.settings_open = false;
        }
        if let Some(account) = account.as_mut().filter(|a| a.open) {
            account.open = false;
        }
    } else if others_opened && ours {
        ui.open = false;
        ui.inbox = false;
    }
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

fn last_line(text: &str) -> String {
    const MAX: usize = 30;
    if text.chars().count() > MAX {
        let cut: String = text.chars().take(MAX - 1).collect();
        format!("{cut}…")
    } else {
        text.to_owned()
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show_panels(
    ui: Res<BurenUi>,
    session: Option<Res<Session>>,
    current: Res<CurrentRoom>,
    time: Res<Time>,
    mut last_minute: Local<i64>,
    mut nodes: Query<
        (&mut Node, Option<&Part>, Option<&BurenButton>),
        Or<(With<Part>, With<BurenButton>)>,
    >,
    mut colours: Query<(&Part, &mut BackgroundColor), Without<BurenButton>>,
    mut labels: Query<(&Label, &mut Text, &mut TextColor)>,
) {
    let (now, offset) = clock_now();
    let minute = now / 60;
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    if !ui.is_changed() && !session_changed && !current.is_changed() && *last_minute == minute {
        return;
    }
    let _ = time;
    *last_minute = minute;
    let member = ui.member;
    let here = |i: usize| {
        ui.list
            .get(i)
            .and_then(|b| b.place.as_ref())
            .map(|p| p.id.0 == current.id)
    };
    let inbox = ui.inbox_order();
    let base = if ui.open { LADE_WIDTH + GAP } else { 12.0 };
    let shown_lines = |slot: usize| -> &[PrivateMessage] {
        let chat = ui
            .windows
            .get(slot)
            .and_then(|u| ui.chats.get(u))
            .map_or(&[][..], |c| c.messages.as_slice());
        &chat[chat.len().saturating_sub(SHOWN_LINES)..]
    };
    for (mut node, part, action) in &mut nodes {
        let display = match (part, action) {
            (Some(Part::Lade), _) => displayed(ui.open),
            (Some(Part::TabVrienden), _) => displayed(ui.tab == Tab::Vrienden),
            (Some(Part::TabVerzoeken), _) => displayed(ui.tab == Tab::Verzoeken),
            (Some(Part::Row(i)), _) => displayed(member && *i < ui.list.len()),
            (Some(Part::Dot(i)), _) => displayed(ui.list.get(*i).is_some_and(|b| b.online)),
            (Some(Part::Request(i)), _) => displayed(*i < ui.requests.len()),
            (Some(Part::Blocked(i)), _) => displayed(*i < ui.blocked.len()),
            (Some(Part::Inbox), _) => displayed(ui.inbox),
            (Some(Part::InboxRow(i)), _) => displayed(*i < inbox.len()),
            (Some(Part::InboxUnread(i)), _) => displayed(
                inbox
                    .get(*i)
                    .and_then(|u| ui.chats.get(u))
                    .is_some_and(|c| c.unread > 0),
            ),
            (Some(Part::Badge), _) => displayed(ui.waiting() > 0),
            (Some(Part::Invite), _) => displayed(member && ui.shown_invite().is_some()),
            (Some(Part::InboxBadge), _) => displayed(ui.unread() > 0),
            (Some(Part::Window(slot)), _) => {
                let right = base + *slot as f32 * (CHAT_WIDTH + GAP);
                if node.right != Val::Px(right) {
                    node.right = Val::Px(right);
                }
                displayed(*slot < ui.windows.len())
            }
            (Some(Part::Menu(slot)), _) => displayed(
                ui.windows
                    .get(*slot)
                    .and_then(|u| ui.chats.get(u))
                    .is_some_and(|c| c.menu),
            ),
            (Some(Part::Bubble(slot, i)), _) => {
                let lines = shown_lines(*slot);
                let mine = lines.get(*i).map(|m| ui.me == Some(m.from.0));
                let align = if mine == Some(true) {
                    AlignSelf::FlexEnd
                } else {
                    AlignSelf::FlexStart
                };
                if node.align_self != align {
                    node.align_self = align;
                }
                displayed(*i < lines.len())
            }
            (Some(Part::Tiles), _) => {
                let right = base + ui.windows.len() as f32 * (CHAT_WIDTH + GAP);
                if node.right != Val::Px(right) {
                    node.right = Val::Px(right);
                }
                displayed(!ui.tiles.is_empty())
            }
            (Some(Part::Tile(t)), _) => displayed(*t < ui.tiles.len()),
            (Some(Part::TileUnread(t)), _) => displayed(
                ui.tiles
                    .get(*t)
                    .and_then(|u| ui.chats.get(u))
                    .is_some_and(|c| c.unread > 0),
            ),
            (None, Some(BurenButton::Follow(i))) => displayed(here(*i) == Some(false)),
            (None, Some(BurenButton::Ruil(i))) => displayed(here(*i) == Some(true)),
            (None, Some(BurenButton::Invite(i))) => displayed(
                current.id != 0
                    && ui.list.get(*i).is_some_and(|b| b.online)
                    && here(*i) != Some(true),
            ),
            (None, Some(BurenButton::Older(slot))) => displayed(
                ui.windows
                    .get(*slot)
                    .and_then(|u| ui.chats.get(u))
                    .is_some_and(|c| c.more),
            ),
            (None, Some(BurenButton::Send(slot) | BurenButton::FocusLine(slot))) => {
                displayed(ui.windows.get(*slot).is_some_and(|u| ui.is_buur(*u)))
            }
            (None, Some(BurenButton::Toggle | BurenButton::ToggleInbox)) => displayed(member),
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (part, mut background) in &mut colours {
        let colour = match *part {
            Part::Strip(slot) => ui.windows.get(slot).map_or(CYAN, |u| friend_colour(*u)),
            Part::Face(i) => ui.list.get(i).map_or(FACE, |b| friend_colour(b.user.0)),
            Part::InboxFace(i) => inbox.get(i).map_or(FACE, |u| friend_colour(*u)),
            Part::Bubble(slot, i) => match shown_lines(slot).get(i) {
                Some(m) if ui.me == Some(m.from.0) => MINE,
                _ => WHITE,
            },
            _ => continue,
        };
        if background.0 != colour {
            background.0 = colour;
        }
    }
    for (label, mut text, mut colour) in &mut labels {
        let (content, tint) = match *label {
            Label::Invite => (
                ui.shown_invite()
                    .map(|i| tekst!(NodigtJeUit, name = i.name, room = i.room.name))
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::Badge => (ui.waiting().to_string(), palette::INK),
            Label::InboxBadge => (ui.unread().to_string(), palette::INK),
            Label::TabVrienden => (tekst!(VriendenAantal, n = ui.list.len()), palette::INK),
            Label::TabVerzoeken => (tekst!(VerzoekenAantal, n = ui.requests.len()), palette::INK),
            Label::Empty => {
                let hint = if !member {
                    Tekst::AccountVriendenHebbenKlik.tekst()
                } else if ui.list.is_empty() {
                    Tekst::GeenVriendenVraagIemand.tekst()
                } else {
                    ""
                };
                (hint.to_owned(), HINT)
            }
            Label::RowName(i) => (
                ui.list.get(i).map(|b| b.name.clone()).unwrap_or_default(),
                palette::INK,
            ),
            Label::RowPlace(i) => match ui.list.get(i) {
                Some(b) => (place_text(b), if b.online { ONLINE_TEXT } else { HINT }),
                None => (String::new(), HINT),
            },
            Label::RowInitial(i) => (
                ui.list.get(i).map(|b| initial(&b.name)).unwrap_or_default(),
                palette::INK,
            ),
            Label::Request(i) => (
                ui.requests
                    .get(i)
                    .map(|r| format!("{} {}", r.name, Tekst::WilJeVriendZijn.tekst()))
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::BlockedHead => {
                let head = if ui.blocked.is_empty() {
                    String::new()
                } else {
                    tekst!(GeblokkeerdAantal, n = ui.blocked.len())
                };
                (head, palette::INK)
            }
            Label::Blocked(i) => (
                ui.blocked
                    .get(i)
                    .map(|b| b.name.clone())
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::Name => {
                if ui.name.is_empty() && ui.focus != Focus::Name {
                    (Tekst::ZoekOfVraag.tekst().to_owned(), HINT)
                } else {
                    let cursor = if ui.focus == Focus::Name { "|" } else { "" };
                    (format!("{}{cursor}", ui.name), palette::INK)
                }
            }
            Label::Message => (ui.message.clone(), HINT),
            Label::InboxEmpty => {
                let hint = if inbox.is_empty() {
                    Tekst::GeenChats.tekst()
                } else {
                    ""
                };
                (hint.to_owned(), HINT)
            }
            Label::InboxName(i) => (
                inbox
                    .get(i)
                    .and_then(|u| ui.chats.get(u))
                    .map(|c| c.name.clone())
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::InboxInitial(i) => (
                inbox
                    .get(i)
                    .and_then(|u| ui.chats.get(u))
                    .map(|c| initial(&c.name))
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::InboxLast(i) => {
                let chat = inbox.get(i).and_then(|u| ui.chats.get(u));
                let last = chat.and_then(|c| c.messages.last());
                let unread = chat.is_some_and(|c| c.unread > 0);
                (
                    last.map(|m| last_line(&m.text)).unwrap_or_default(),
                    if unread { palette::INK } else { HINT },
                )
            }
            Label::InboxWhen(i) => (
                inbox
                    .get(i)
                    .and_then(|u| ui.chats.get(u))
                    .and_then(|c| c.messages.last())
                    .map(|m| when(m.sent_at, now, offset))
                    .unwrap_or_default(),
                HINT,
            ),
            Label::InboxUnread(i) => (
                inbox
                    .get(i)
                    .and_then(|u| ui.chats.get(u))
                    .map(|c| c.unread.to_string())
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::WinName(slot) => (
                ui.windows
                    .get(slot)
                    .map(|u| ui.name_of(*u))
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::WinPlace(slot) => (
                ui.windows
                    .get(slot)
                    .and_then(|u| ui.buur(*u))
                    .map(place_text)
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::WinNote(slot) => {
                let note = match ui.windows.get(slot) {
                    Some(user) if !ui.is_buur(*user) => {
                        tekst!(NietMeerJeVriend, name = ui.name_of(*user))
                    }
                    Some(_) if shown_lines(slot).is_empty() => {
                        Tekst::GeenBerichten.tekst().to_owned()
                    }
                    _ => String::new(),
                };
                (note, HINT)
            }
            Label::Bubble(slot, i) => (
                shown_lines(slot)
                    .get(i)
                    .map(|m| m.text.clone())
                    .unwrap_or_default(),
                palette::INK,
            ),
            Label::When(slot, i) => (
                shown_lines(slot)
                    .get(i)
                    .map(|m| when(m.sent_at, now, offset))
                    .unwrap_or_default(),
                HINT,
            ),
            Label::Typed(slot) => match ui.windows.get(slot) {
                Some(user) => {
                    let line = ui.chats.get(user).map_or("", |c| c.line.as_str());
                    let focused = ui.focus == Focus::Line(*user);
                    if line.is_empty() && !focused {
                        (tekst!(StuurBericht, name = ui.name_of(*user)), HINT)
                    } else {
                        let cursor = if focused { "|" } else { "" };
                        (format!("{line}{cursor}"), palette::INK)
                    }
                }
                None => (String::new(), palette::INK),
            },
            Label::Tile(t) => (
                ui.tiles.get(t).map(|u| ui.name_of(*u)).unwrap_or_default(),
                palette::INK,
            ),
            Label::TileUnread(t) => (
                ui.tiles
                    .get(t)
                    .and_then(|u| ui.chats.get(u))
                    .map(|c| c.unread.to_string())
                    .unwrap_or_default(),
                palette::INK,
            ),
        };
        if text.0 != content {
            text.0 = content;
        }
        if colour.0 != tint {
            colour.0 = tint;
        }
    }
}

fn colour_buttons(ui: Res<BurenUi>, mut buttons: Query<(&BurenButton, &mut On)>) {
    for (action, mut on) in &mut buttons {
        let active = match action {
            BurenButton::Toggle => ui.open,
            BurenButton::ToggleInbox => ui.inbox,
            BurenButton::TabVrienden => ui.tab == Tab::Vrienden,
            BurenButton::TabVerzoeken => ui.tab == Tab::Verzoeken,
            BurenButton::FocusName => ui.focus == Focus::Name,
            BurenButton::FocusLine(slot) => {
                ui.windows.get(*slot).map(|u| Focus::Line(*u)) == Some(ui.focus)
            }
            _ => false,
        };
        on.set_if_neq(On(active));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{ChatSummary, PROTOCOL_VERSION, RoomId, UserInfo};

    fn buur(id: u64, name: &str, online: bool) -> Buur {
        Buur {
            user: UserId(id),
            name: name.to_owned(),
            online,
            place: None,
        }
    }

    fn msg(id: u64, from: u64, to: u64, text: &str) -> PrivateMessage {
        PrivateMessage {
            from: UserId(from),
            to: UserId(to),
            text: text.into(),
            sent_at: 1_796_000_000 + i64::try_from(id).expect("small"),
            id,
        }
    }

    fn member() -> BurenUi {
        let mut ui = BurenUi::default();
        ui.receive(&ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(1),
                name: "Mira".into(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        });
        ui
    }

    #[test]
    fn the_list_follows_the_server_online_first() {
        let mut ui = member();
        ui.receive(&ServerMsg::Buren {
            buren: vec![buur(3, "Sem", false), buur(2, "noor", true)],
            requests: vec![BuurRequest {
                user: UserId(4),
                name: "Tess".into(),
            }],
        });
        let names: Vec<&str> = ui.list.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["noor", "Sem"]);
        assert_eq!(ui.waiting(), 1);
        // Tess becomes a Vriend: her request goes.
        ui.receive(&ServerMsg::BuurChanged {
            buur: Buur {
                place: Some(BuurPlace {
                    id: RoomId(1),
                    name: "Het Plein".into(),
                }),
                ..buur(4, "Tess", true)
            },
        });
        assert!(ui.requests.is_empty());
        assert_eq!(row_text(&ui.list[1]), "Tess | Het Plein");
        assert_eq!(place_text(&ui.list[1]), "Het Plein");
        assert_eq!(row_text(&ui.list[2]), "Sem | offline");
        assert_eq!(place_text(&ui.list[2]), "offline");
        ui.receive(&ServerMsg::BuurRemoved { user: UserId(2) });
        assert_eq!(ui.list.len(), 2);
    }

    #[test]
    fn kept_conversations_come_back_without_counting_twice() {
        let mut ui = member();
        ui.receive(&ServerMsg::Buren {
            buren: vec![buur(2, "Noor", true), buur(3, "Sem", true)],
            requests: Vec::new(),
        });
        ui.receive(&ServerMsg::Chats {
            chats: vec![
                ChatSummary {
                    with: UserId(3),
                    name: "Sem".into(),
                    last: msg(12, 3, 1, "zullen we ruilen?"),
                    unread: 2,
                },
                ChatSummary {
                    with: UserId(2),
                    name: "Noor".into(),
                    last: msg(9, 1, 2, "tot zo"),
                    unread: 0,
                },
            ],
        });
        assert_eq!(ui.unread(), 2);
        assert_eq!(ui.inbox_order(), [3, 2]);
        // The messages that waited come again after the summary: not new.
        assert_eq!(
            ui.receive(&ServerMsg::PrivateMsg {
                msg: msg(11, 3, 1, "hoi")
            }),
            None
        );
        assert_eq!(
            ui.receive(&ServerMsg::PrivateMsg {
                msg: msg(12, 3, 1, "zullen we ruilen?")
            }),
            None
        );
        assert_eq!(ui.unread(), 2);

        // Opening asks the server for the conversation and marks it read.
        ui.open_chat(3);
        assert_eq!(ui.unread(), 0);
        assert_eq!(
            std::mem::take(&mut ui.outbox),
            [
                ClientMsg::ChatHistory {
                    with: UserId(3),
                    before: None
                },
                ClientMsg::ChatRead {
                    with: UserId(3),
                    upto: 12
                },
            ]
        );
        ui.receive(&ServerMsg::ChatHistory {
            with: UserId(3),
            messages: vec![
                msg(10, 1, 3, "hoi Sem"),
                msg(11, 3, 1, "hoi"),
                msg(12, 3, 1, "zullen we ruilen?"),
            ],
            more: true,
        });
        let texts: Vec<&str> = ui.chats[&3]
            .messages
            .iter()
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(texts, ["hoi Sem", "hoi", "zullen we ruilen?"]);
        assert_eq!(
            ui.older(3),
            Some(ClientMsg::ChatHistory {
                with: UserId(3),
                before: Some(10)
            })
        );
        // A new message in the open window is read at once.
        assert_eq!(
            ui.receive(&ServerMsg::PrivateMsg {
                msg: msg(13, 3, 1, "ja?")
            }),
            None
        );
        assert_eq!(ui.unread(), 0);
        assert_eq!(
            ui.outbox,
            [ClientMsg::ChatRead {
                with: UserId(3),
                upto: 13
            }]
        );
        // One from Noor, whose window is closed, is not.
        assert_eq!(
            ui.receive(&ServerMsg::PrivateMsg {
                msg: msg(14, 2, 1, "kom je?")
            })
            .as_deref(),
            Some("Nieuw bericht van Noor.")
        );
        assert_eq!(ui.unread(), 1);
        assert_eq!(ui.inbox_order()[0], 2);
    }

    #[test]
    fn invitations_show_the_newest_and_go_there() {
        let mut ui = member();
        let invited = |user: u64, name: &str, room: u64| ServerMsg::Invited {
            user: UserId(user),
            name: name.into(),
            room: BuurPlace {
                id: RoomId(room),
                name: format!("Plek {room}"),
            },
        };
        assert_eq!(
            ui.receive(&invited(2, "Noor", 40)).as_deref(),
            Some("Noor nodigt je uit in Plek 40.")
        );
        ui.receive(&invited(3, "Sem", 41));
        // Noor again: the old invitation of Noor goes, the new one shows.
        ui.receive(&invited(2, "Noor", 42));
        assert_eq!(ui.invites.len(), 2);
        assert_eq!(ui.shown_invite().map(|i| i.room.id), Some(RoomId(42)));
        // No: the next one shows.
        assert_eq!(ui.answer_invite(false), None);
        assert_eq!(ui.shown_invite().map(|i| i.name.as_str()), Some("Sem"));
        // Ga erheen: into the plek.
        assert_eq!(
            ui.answer_invite(true),
            Some(ClientMsg::JoinRoom {
                room_id: RoomId(41),
                password: None
            })
        );
        assert!(ui.shown_invite().is_none());
        // Never more than a few; entering a plek takes its invitations away.
        for n in 0..5 {
            ui.receive(&invited(10 + n, "Lot", 50 + n));
        }
        assert_eq!(ui.invites.len(), MAX_INVITES);
        ui.receive(&ServerMsg::RoomSnapshot {
            room: pixelplein_protocol::RoomInfo {
                id: RoomId(54),
                ..Default::default()
            },
            layout: String::new(),
            avatars: Vec::new(),
            items: Vec::new(),
        });
        assert_eq!(ui.invites.len(), MAX_INVITES - 1);
    }

    #[test]
    fn inviting_needs_an_online_vriend_and_shows_the_answer() {
        let mut ui = member();
        ui.receive(&ServerMsg::Buren {
            buren: vec![buur(2, "Noor", true), buur(3, "Sem", false)],
            requests: Vec::new(),
        });
        assert_eq!(ui.invite(1), None, "Sem is offline");
        assert_eq!(ui.invite(0), Some(ClientMsg::Invite { user: UserId(2) }));
        ui.receive(&ServerMsg::Notice {
            text: "Je hebt Noor uitgenodigd.".into(),
        });
        assert_eq!(ui.message, "Je hebt Noor uitgenodigd.");
        assert!(!ui.inviting);
    }

    #[test]
    fn windows_and_tiles() {
        let mut ui = member();
        ui.receive(&ServerMsg::Buren {
            buren: vec![
                buur(2, "Noor", true),
                buur(3, "Sem", true),
                buur(4, "Jay", true),
            ],
            requests: Vec::new(),
        });
        ui.fit(2);
        ui.open_chat(2);
        ui.open_chat(3);
        assert_eq!(ui.windows, [3, 2]);
        ui.open_chat(4);
        assert_eq!(ui.windows, [4, 3]);
        assert_eq!(ui.tiles, [2], "the oldest window becomes a tile");
        ui.minimise(1);
        assert_eq!(ui.tiles, [3, 2]);
        ui.open_chat(2);
        assert_eq!(ui.windows, [2, 4]);
        assert_eq!(ui.tiles, [3]);
        // A narrow screen has room for one.
        ui.fit(1);
        assert_eq!(ui.windows, [2]);
        assert_eq!(ui.tiles, [4, 3]);
        ui.close_window(0);
        assert!(ui.windows.is_empty());
        assert_eq!(ui.focus, Focus::None);
    }

    #[test]
    fn typing_and_sending_only_to_a_vriend() {
        let mut ui = member();
        ui.receive(&ServerMsg::Buren {
            buren: vec![buur(2, "Noor", true)],
            requests: Vec::new(),
        });
        ui.open_chat(2);
        assert!(ui.typing());
        for c in ["d", "a", "g"] {
            ui.key(&Key::Character(c.into()), Some(c));
        }
        assert_eq!(ui.key(&Key::Enter, None), BurenKey::Submit);
        assert_eq!(
            ui.send_line(2),
            Some(ClientMsg::SendPrivate {
                to: UserId(2),
                text: "dag".into()
            })
        );
        assert!(ui.chats[&2].line.is_empty());
        // No longer Vrienden: the conversation stays, sending does not.
        ui.receive(&ServerMsg::BuurRemoved { user: UserId(2) });
        ui.chats.get_mut(&2).expect("kept").line = "hoi".into();
        assert_eq!(ui.send_line(2), None);
        assert!(ui.windows.contains(&2));
    }

    #[test]
    fn een_geblokkeerde_speler_verdwijnt_uit_gesprekken_en_verzoeken() {
        let mut ui = member();
        ui.receive(&ServerMsg::BuurRequested {
            request: BuurRequest {
                user: UserId(7),
                name: "Joost".into(),
            },
        });
        ui.receive(&ServerMsg::PrivateMsg {
            msg: msg(5, 7, 1, "hoi"),
        });
        ui.open_chat(7);
        assert_eq!(ui.windows, [7]);
        ui.receive(&ServerMsg::BlockList {
            players: vec![BlockedPlayer {
                user: UserId(7),
                name: "Joost".into(),
            }],
        });
        assert!(ui.is_blocked(UserId(7)));
        assert!(ui.requests.is_empty());
        assert!(ui.windows.is_empty());
        assert!(!ui.chats.contains_key(&7));
        // Wat er toch nog binnenkomt, telt niet.
        assert_eq!(
            ui.receive(&ServerMsg::PrivateMsg {
                msg: msg(6, 7, 1, "hallo?"),
            }),
            None
        );
        assert_eq!(ui.unread(), 0);
        ui.receive(&ServerMsg::BlockList {
            players: Vec::new(),
        });
        assert!(!ui.is_blocked(UserId(7)));
    }

    #[test]
    fn asking_needs_a_valid_name() {
        let mut ui = member();
        ui.name = "x".into();
        assert_eq!(ui.ask(), None);
        ui.name = "Noor".into();
        assert_eq!(
            ui.ask(),
            Some(ClientMsg::AskBuur {
                name: "Noor".into()
            })
        );
    }

    #[test]
    fn times_read_as_today_yesterday_or_a_date() {
        // 2026-12-08 19:03 UTC.
        let now = 1_796_756_580;
        assert_eq!(when(now - 60, now, 0), "19:02");
        // In the Netherlands in winter: an hour later.
        assert_eq!(when(now - 60, now, 3600), "20:02");
        assert_eq!(when(now - 24 * 3600, now, 0), "gisteren 19:03");
        assert_eq!(when(now - 3 * 24 * 3600, now, 0), "5-12 19:03");
    }
}
