//! Buren and private messages (design M11): the button "Buren" under the
//! account button opens a list of your Buren, online or not and in which
//! plek, with the requests to you and a field to ask someone. From the
//! list you follow a Buur to their plek or open your messages with them.
//! Online only, and only with an account.

use std::collections::HashMap;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::auth::{MAX_NAME_CHARS, valid_name};
use pixelplein_protocol::buren::{MAX_PRIVATE_CHARS, clean_private};
use pixelplein_protocol::{Buur, BuurRequest, ClientMsg, ErrorCode, PrivateMessage, ServerMsg};

use crate::account::AccountForm;
use crate::markt::MarktUi;
use crate::net::{Incoming, Outgoing, Session};
use crate::palette;
use crate::plekken::Plekken;
use crate::room::{self, CurrentRoom, KeyboardTaken, StatusLine};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Buren shown in the list at once.
pub const MAX_ROWS: usize = 8;

/// Requests shown at once.
pub const MAX_REQUESTS: usize = 4;

/// Messages shown of a conversation.
pub const SHOWN_LINES: usize = 6;

/// Messages kept per conversation.
const KEPT_LINES: usize = 50;

/// Which field gets the keys in the list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    None,
    Name,
}

/// The Buren panel and everything it shows.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct BurenUi {
    pub open: bool,
    /// Our own id, to tell our messages from theirs.
    pub me: Option<u64>,
    pub member: bool,
    /// Online first, then by name.
    pub list: Vec<Buur>,
    pub requests: Vec<BuurRequest>,
    /// Messages per Buur, oldest first.
    pub chats: HashMap<u64, Vec<PrivateMessage>>,
    pub unread: HashMap<u64, usize>,
    /// The Buur whose messages are open.
    pub talking: Option<u64>,
    pub focus: Focus,
    /// The name to ask.
    pub name: String,
    /// The message being typed.
    pub line: String,
    pub message: String,
}

/// What a key press in the panel asks for.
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
    /// Whether typing goes into the panel.
    pub fn typing(&self) -> bool {
        self.open && self.member && (self.talking.is_some() || self.focus == Focus::Name)
    }

    /// Unread messages and open requests, for the button.
    pub fn waiting(&self) -> usize {
        self.unread.values().sum::<usize>() + self.requests.len()
    }

    pub fn buur(&self, user: u64) -> Option<&Buur> {
        self.list.iter().find(|b| b.user.0 == user)
    }

    /// Takes in a message from the server. A private message from someone
    /// whose conversation is not open counts as unread; the status line
    /// says who wrote.
    pub fn receive(&mut self, msg: &ServerMsg) -> Option<String> {
        match msg {
            ServerMsg::Welcome { user, .. } => {
                *self = Self {
                    open: self.open,
                    me: Some(user.id.0),
                    member: !user.guest,
                    ..Self::default()
                };
            }
            ServerMsg::Buren { buren, requests } => {
                self.list.clone_from(buren);
                sort(&mut self.list);
                self.requests.clone_from(requests);
            }
            ServerMsg::BuurChanged { buur } => {
                self.requests.retain(|r| r.user != buur.user);
                match self.list.iter_mut().find(|b| b.user == buur.user) {
                    Some(known) => *known = buur.clone(),
                    None => {
                        self.list.push(buur.clone());
                        if self.open {
                            self.message = tekst!(NuBuur, name = buur.name);
                        }
                    }
                }
                sort(&mut self.list);
            }
            ServerMsg::BuurRemoved { user } => {
                self.list.retain(|b| b.user != *user);
                self.unread.remove(&user.0);
                if self.talking == Some(user.0) {
                    self.talking = None;
                }
            }
            ServerMsg::BuurRequested { request } => {
                if !self.requests.iter().any(|r| r.user == request.user) {
                    self.requests.push(request.clone());
                    return Some(tekst!(WilBuurZijn, name = request.name));
                }
            }
            ServerMsg::BuurAsked { name } => {
                self.message = tekst!(VerzoekGestuurd, name);
            }
            ServerMsg::PrivateMsg { msg } => {
                let mine = self.me == Some(msg.from.0);
                let other = if mine { msg.to.0 } else { msg.from.0 };
                let chat = self.chats.entry(other).or_default();
                chat.push(msg.clone());
                if chat.len() > KEPT_LINES {
                    chat.remove(0);
                }
                let reading = self.open && self.talking == Some(other);
                if !mine && !reading {
                    *self.unread.entry(other).or_default() += 1;
                    let name = self
                        .buur(other)
                        .map_or(Tekst::EenBuur.tekst(), |b| b.name.as_str());
                    return Some(tekst!(NieuwBericht, name));
                }
            }
            ServerMsg::Error { code, message }
                if self.open
                    && matches!(
                        code,
                        ErrorCode::NotBuren
                            | ErrorCode::TooManyBuren
                            | ErrorCode::BuurAway
                            | ErrorCode::UnknownPlayer
                            | ErrorCode::BadChat
                    ) =>
            {
                self.message.clone_from(message);
            }
            _ => {}
        }
        None
    }

    /// Applies one key press to the field that has the keys.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> BurenKey {
        let (field, max) = if self.talking.is_some() {
            (&mut self.line, MAX_PRIVATE_CHARS)
        } else {
            (&mut self.name, MAX_NAME_CHARS)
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

    /// The typed message to the Buur whose conversation is open.
    pub fn send_line(&mut self) -> Option<ClientMsg> {
        let to = self.buur(self.talking?)?.user;
        let text = clean_private(&self.line)?;
        self.line.clear();
        Some(ClientMsg::SendPrivate { to, text })
    }

    /// Opens the conversation with `user`.
    pub fn talk(&mut self, user: u64) {
        self.talking = Some(user);
        self.unread.remove(&user);
        self.focus = Focus::None;
        self.message.clear();
    }
}

/// The text of a row in the list.
pub fn row_text(buur: &Buur) -> String {
    match (&buur.place, buur.online) {
        (Some(place), _) => format!("{} | {}", buur.name, place.name),
        (None, true) => tekst!(RijOnline, name = buur.name),
        (None, false) => tekst!(RijOffline, name = buur.name),
    }
}

/// What a button of the Buren panel does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurenButton {
    Toggle,
    Close,
    /// Go to the plek of Buur `n` in the list.
    Follow(usize),
    /// Ask Buur `n`, in the same plek, to ruil.
    Ruil(usize),
    /// Open the messages with Buur `n` in the list.
    Talk(usize),
    Accept(usize),
    Decline(usize),
    FocusName,
    Ask,
    FocusLine,
    Send,
    Back,
    Remove,
}

/// Parts that show or hide.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Panel,
    List,
    Row(usize),
    Request(usize),
    Talk,
}

/// Texts that change.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Toggle,
    Title,
    Empty,
    Row(usize),
    TalkButton(usize),
    RequestsTitle,
    Request(usize),
    Name,
    Line(usize),
    Typed,
    Message,
}

const BUTTON: Color = Color::srgb(0.27, 0.33, 0.45);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.43, 0.57);
const BUTTON_ACTIVE: Color = Color::srgb(0.96, 0.55, 0.22);
const FIELD: Color = Color::srgb(0.20, 0.25, 0.35);
const ONLINE: Color = Color::srgb(0.60, 0.92, 0.66);

/// The Buren panel. Online only.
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
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (
                    receive,
                    press_buttons,
                    type_in_panel,
                    close_for_other_panels,
                )
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panel, colour_buttons).in_set(room::RoomSystems::Views),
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

fn button(label: &str, action: BurenButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(26.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
        children![text(label, 13.0, palette::PANEL_TEXT)],
    )
}

fn labelled_button(action: BurenButton, label: Label, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(26.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
        children![(label, text("", 13.0, palette::PANEL_TEXT))],
    )
}

fn field(action: BurenButton, label: Label, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(28.0),
            padding: UiRect::horizontal(Val::Px(8.0)),
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(FIELD),
        children![(
            label,
            text("", 13.0, palette::PANEL_TEXT),
            TextLayout::no_wrap()
        )],
    )
}

fn row() -> Node {
    Node {
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn spawn_panel(mut commands: Commands) {
    // The button, under the account button.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(46.0),
            right: Val::Px(172.0),
            ..default()
        })
        .with_children(|corner| {
            corner.spawn(labelled_button(BurenButton::Toggle, Label::Toggle, 110.0));
        });

    commands
        .spawn((
            Part::Panel,
            Solid,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: Val::Px(84.0),
                right: Val::Px(12.0),
                width: Val::Px(330.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            },
            BackgroundColor(palette::PANEL),
        ))
        .with_children(|panel| {
            panel.spawn((
                Label::Title,
                text(Tekst::Buren.tekst(), 16.0, palette::PANEL_TEXT),
            ));
            panel
                .spawn((
                    Part::List,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                ))
                .with_children(|list| {
                    list.spawn((Label::Empty, text("", 13.0, palette::PANEL_HINT)));
                    for i in 0..MAX_ROWS {
                        list.spawn((Part::Row(i), row())).with_children(|row| {
                            row.spawn((
                                Node {
                                    width: Val::Px(168.0),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                children![(
                                    Label::Row(i),
                                    text("", 13.0, palette::PANEL_TEXT),
                                    TextLayout::no_wrap()
                                )],
                            ));
                            // Bericht first, so it stays in place when Volg
                            // hides.
                            row.spawn(labelled_button(
                                BurenButton::Talk(i),
                                Label::TalkButton(i),
                                78.0,
                            ));
                            row.spawn(button(Tekst::Volg.tekst(), BurenButton::Follow(i), 52.0));
                            row.spawn(button(Tekst::Ruil.tekst(), BurenButton::Ruil(i), 52.0));
                        });
                    }
                    list.spawn((Label::RequestsTitle, text("", 13.0, palette::PANEL_HINT)));
                    for i in 0..MAX_REQUESTS {
                        list.spawn((Part::Request(i), row())).with_children(|row| {
                            row.spawn((
                                Node {
                                    width: Val::Px(186.0),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                children![(
                                    Label::Request(i),
                                    text("", 13.0, palette::PANEL_TEXT),
                                    TextLayout::no_wrap()
                                )],
                            ));
                            row.spawn(button(Tekst::Ja.tekst(), BurenButton::Accept(i), 52.0));
                            row.spawn(button(Tekst::Nee.tekst(), BurenButton::Decline(i), 52.0));
                        });
                    }
                    list.spawn(row()).with_children(|row| {
                        row.spawn(field(BurenButton::FocusName, Label::Name, 210.0));
                        row.spawn(button(Tekst::Vraag.tekst(), BurenButton::Ask, 86.0));
                    });
                });
            panel
                .spawn((
                    Part::Talk,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                ))
                .with_children(|talk| {
                    for i in 0..SHOWN_LINES {
                        talk.spawn((
                            Label::Line(i),
                            text("", 13.0, palette::PANEL_TEXT),
                            Node {
                                max_width: Val::Px(306.0),
                                ..default()
                            },
                        ));
                    }
                    talk.spawn(field(BurenButton::FocusLine, Label::Typed, 306.0));
                    talk.spawn(row()).with_children(|row| {
                        row.spawn(button(Tekst::Stuur.tekst(), BurenButton::Send, 80.0));
                        row.spawn(button(Tekst::Terug.tekst(), BurenButton::Back, 80.0));
                        row.spawn(button(
                            Tekst::GeenBurenMeer.tekst(),
                            BurenButton::Remove,
                            130.0,
                        ));
                    });
                });
            panel.spawn((
                Label::Message,
                text("", 13.0, palette::PANEL_HINT),
                Node {
                    max_width: Val::Px(306.0),
                    ..default()
                },
            ));
            panel.spawn(button(Tekst::Sluit.tekst(), BurenButton::Close, 74.0));
        });
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut ui: ResMut<BurenUi>,
    mut status: ResMut<StatusLine>,
) {
    for Incoming(msg) in incoming.read() {
        if let Some(note) = ui.receive(msg) {
            status.0 = note;
        }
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
        match *action {
            BurenButton::Toggle => {
                ui.open = !ui.open;
                ui.message.clear();
                if ui.open
                    && let Some(user) = ui.talking
                {
                    ui.unread.remove(&user);
                }
            }
            BurenButton::Close => ui.open = false,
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
            BurenButton::Talk(i) => {
                if let Some(user) = ui.list.get(i).map(|b| b.user.0) {
                    ui.talk(user);
                }
            }
            BurenButton::Accept(i) | BurenButton::Decline(i) => {
                if let Some(request) = ui.requests.get(i).cloned() {
                    ui.requests.remove(i);
                    outgoing.write(Outgoing(ClientMsg::AnswerBuur {
                        user: request.user,
                        accept: matches!(action, BurenButton::Accept(_)),
                    }));
                }
            }
            BurenButton::FocusName => ui.focus = Focus::Name,
            BurenButton::Ask => {
                if let Some(msg) = ui.ask() {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::FocusLine => {}
            BurenButton::Send => {
                if let Some(msg) = ui.send_line() {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenButton::Back => ui.talking = None,
            BurenButton::Remove => {
                if let Some(user) = ui.talking.and_then(|u| ui.buur(u)).map(|b| b.user) {
                    outgoing.write(Outgoing(ClientMsg::RemoveBuur { user }));
                    ui.talking = None;
                }
            }
        }
    }
}

fn type_in_panel(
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
                let msg = if ui.talking.is_some() {
                    ui.send_line()
                } else {
                    ui.ask()
                };
                if let Some(msg) = msg {
                    outgoing.write(Outgoing(msg));
                }
            }
            BurenKey::Escape if ui.talking.is_some() => ui.talking = None,
            BurenKey::Escape => {
                ui.focus = Focus::None;
                ui.open = false;
            }
            BurenKey::Typed => {}
        }
    }
}

/// The Markt, the Plattegrond, the plek settings and the login form take
/// the same place on screen: one panel at a time.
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
    if ui.is_changed() && ui.open {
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
    } else if others_opened && ui.open {
        ui.open = false;
    }
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

#[allow(clippy::type_complexity)]
fn show_panel(
    ui: Res<BurenUi>,
    session: Option<Res<Session>>,
    current: Res<CurrentRoom>,
    mut nodes: Query<
        (&mut Node, Option<&Part>, Option<&BurenButton>),
        Or<(With<Part>, With<BurenButton>)>,
    >,
    mut labels: Query<(&Label, &mut Text, &mut TextColor)>,
) {
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    if !ui.is_changed() && !session_changed && !current.is_changed() {
        return;
    }
    let member = ui.member;
    let here = |i: usize| {
        ui.list
            .get(i)
            .and_then(|b| b.place.as_ref())
            .map(|p| p.id.0 == current.id)
    };
    let talking = ui.talking.and_then(|u| ui.buur(u));
    for (mut node, part, action) in &mut nodes {
        let display = match (part, action) {
            (Some(Part::Panel), _) => displayed(ui.open),
            (Some(Part::List), _) => displayed(member && talking.is_none()),
            (Some(Part::Talk), _) => displayed(member && talking.is_some()),
            (Some(Part::Row(i)), _) => displayed(*i < ui.list.len()),
            (Some(Part::Request(i)), _) => displayed(*i < ui.requests.len()),
            (None, Some(BurenButton::Follow(i))) => displayed(here(*i) == Some(false)),
            (None, Some(BurenButton::Ruil(i))) => displayed(here(*i) == Some(true)),
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (label, mut text, mut colour) in &mut labels {
        let (content, tint) = match *label {
            Label::Toggle => match ui.waiting() {
                0 => (Tekst::Buren.tekst().to_owned(), palette::PANEL_TEXT),
                n => (tekst!(BurenAantal, n), palette::PANEL_TEXT),
            },
            Label::Title => match talking {
                Some(buur) => (tekst!(BerichtenMet, name = buur.name), palette::PANEL_TEXT),
                None => (Tekst::Buren.tekst().to_owned(), palette::PANEL_TEXT),
            },
            Label::Empty => {
                let hint = if !member {
                    Tekst::AccountBurenHebbenKlik.tekst()
                } else if ui.list.is_empty() {
                    Tekst::GeenBurenVraagIemand.tekst()
                } else {
                    ""
                };
                (hint.to_owned(), palette::PANEL_HINT)
            }
            Label::Row(i) => match ui.list.get(i) {
                Some(buur) => (
                    row_text(buur),
                    if buur.online {
                        ONLINE
                    } else {
                        palette::PANEL_HINT
                    },
                ),
                None => (String::new(), palette::PANEL_TEXT),
            },
            Label::TalkButton(i) => {
                let unread = ui
                    .list
                    .get(i)
                    .and_then(|b| ui.unread.get(&b.user.0))
                    .copied()
                    .unwrap_or(0);
                match unread {
                    0 => (Tekst::Bericht.tekst().to_owned(), palette::PANEL_TEXT),
                    n => (tekst!(BerichtAantal, n), palette::PANEL_TEXT),
                }
            }
            Label::RequestsTitle => {
                let title = if ui.requests.is_empty() {
                    ""
                } else {
                    Tekst::WillenBuurWorden.tekst()
                };
                (title.to_owned(), palette::PANEL_HINT)
            }
            Label::Request(i) => (
                ui.requests
                    .get(i)
                    .map(|r| r.name.clone())
                    .unwrap_or_default(),
                palette::PANEL_TEXT,
            ),
            Label::Name => {
                if ui.name.is_empty() && ui.focus != Focus::Name {
                    (Tekst::NaamSpeler.tekst().to_owned(), palette::PANEL_HINT)
                } else {
                    let cursor = if ui.focus == Focus::Name { "|" } else { "" };
                    (format!("{}{cursor}", ui.name), palette::PANEL_TEXT)
                }
            }
            Label::Line(i) => {
                let chat = talking
                    .and_then(|b| ui.chats.get(&b.user.0))
                    .map_or(&[][..], Vec::as_slice);
                let start = chat.len().saturating_sub(SHOWN_LINES);
                let shown = &chat[start..];
                match shown.get(i) {
                    Some(msg) if ui.me == Some(msg.from.0) => {
                        (format!("Jij: {}", msg.text), palette::PANEL_HINT)
                    }
                    Some(msg) => (
                        format!("{}: {}", talking.map_or("", |b| b.name.as_str()), msg.text),
                        palette::PANEL_TEXT,
                    ),
                    None if i == 0 && shown.is_empty() => {
                        (Tekst::GeenBerichten.tekst().to_owned(), palette::PANEL_HINT)
                    }
                    None => (String::new(), palette::PANEL_TEXT),
                }
            }
            Label::Typed => (format!("{}|", ui.line), palette::PANEL_TEXT),
            Label::Message => (ui.message.clone(), palette::PANEL_HINT),
        };
        if text.0 != content {
            text.0 = content;
        }
        if colour.0 != tint {
            colour.0 = tint;
        }
    }
}

fn colour_buttons(
    pointer: Res<PointerOnUi>,
    ui: Res<BurenUi>,
    mut buttons: Query<(Entity, &BurenButton, &mut BackgroundColor)>,
) {
    for (entity, action, mut background) in &mut buttons {
        let base = match action {
            BurenButton::FocusName | BurenButton::FocusLine => FIELD,
            _ => BUTTON,
        };
        let active = match action {
            BurenButton::Toggle => ui.open,
            BurenButton::FocusName => ui.focus == Focus::Name,
            _ => false,
        };
        let colour = if active || pointer.pressed == Some(entity) {
            if base == FIELD {
                palette::darker(FIELD, 0.3)
            } else {
                BUTTON_ACTIVE
            }
        } else if pointer.button == Some(entity) && base == BUTTON {
            BUTTON_HOVER
        } else {
            base
        };
        if background.0 != colour {
            background.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{BuurPlace, PROTOCOL_VERSION, RoomId, UserId, UserInfo};

    fn buur(id: u64, name: &str, online: bool) -> Buur {
        Buur {
            user: UserId(id),
            name: name.to_owned(),
            online,
            place: None,
        }
    }

    fn member() -> BurenUi {
        let mut ui = BurenUi::default();
        ui.receive(&ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(1),
                name: "Mira".into(),
                guest: false,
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
        // Tess becomes a Buur: her request goes.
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
        assert_eq!(row_text(&ui.list[2]), "Sem | offline");
        ui.receive(&ServerMsg::BuurRemoved { user: UserId(2) });
        assert_eq!(ui.list.len(), 2);
    }

    #[test]
    fn messages_count_as_unread_until_the_conversation_opens() {
        let mut ui = member();
        ui.receive(&ServerMsg::Buren {
            buren: vec![buur(2, "Noor", true)],
            requests: Vec::new(),
        });
        let from_noor = PrivateMessage {
            from: UserId(2),
            to: UserId(1),
            text: "hoi".into(),
            sent_at: 1,
        };
        let note = ui.receive(&ServerMsg::PrivateMsg {
            msg: from_noor.clone(),
        });
        assert_eq!(note.as_deref(), Some("Nieuw bericht van Noor."));
        assert_eq!(ui.waiting(), 1);
        ui.open = true;
        ui.talk(2);
        assert_eq!(ui.waiting(), 0);
        assert!(ui.typing());
        assert_eq!(ui.receive(&ServerMsg::PrivateMsg { msg: from_noor }), None);
        assert_eq!(ui.waiting(), 0, "read while open");
        for c in ["d", "a", "g"] {
            ui.key(&Key::Character(c.into()), Some(c));
        }
        assert_eq!(ui.key(&Key::Enter, None), BurenKey::Submit);
        assert_eq!(
            ui.send_line(),
            Some(ClientMsg::SendPrivate {
                to: UserId(2),
                text: "dag".into()
            })
        );
        assert!(ui.line.is_empty());
        assert_eq!(ui.chats[&2].len(), 2);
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
}
