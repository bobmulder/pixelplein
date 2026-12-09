//! Moderation (design M15): the button "Mensen" under the Markt button
//! opens a list of everyone in the plek. Everyone can whisper to and
//! report a player there. The owner of the plek can also mute, send away and ban, and lift
//! a ban; a beheerder can do so in every plek, ban an account from all of
//! Pixelplein and read the reports under "Meldingen". What the server
//! tells you about it (`Notice`) is a melding ([`crate::melding`]), or,
//! with the panel open, the panel's own message. Online only.

use std::collections::HashSet;

use bevy::prelude::*;
use pixelplein_protocol::moderatie::BAN_DAYS;
use pixelplein_protocol::{
    AvatarId, ClientMsg, ErrorCode, ModAction, PLEIN_ID, Report, ReportReason, RoomInfo, ServerMsg,
    UserId,
};

use crate::account::AccountForm;
use crate::buren::BurenUi;
use crate::chat::{ChatInput, whisper_start};
use crate::markt::MarktUi;
use crate::melding::Melding;
use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::plekken::Plekken;
use crate::room::{self, StatusLine};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// People shown at once.
pub const PEOPLE_ROWS: usize = 8;
/// Banned players shown at once.
pub const BAN_ROWS: usize = 4;
/// Reports shown at once.
pub const REPORT_ROWS: usize = 3;
/// Lines of chat shown with a report.
const REPORT_CHAT: usize = 3;

/// One player in the plek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub avatar: AvatarId,
    pub user: UserId,
    pub name: String,
}

/// Which list the panel shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    People,
    Reports,
}

/// A button that asks "Zeker?" before it acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Ban(AvatarId),
    Everywhere(UserId),
}

/// The panel and what it knows.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ModUi {
    pub open: bool,
    pub view: View,
    pub me: Option<UserId>,
    pub admin: bool,
    /// The plek we are in.
    pub room: RoomInfo,
    /// Everyone in the plek, ourselves first.
    pub people: Vec<Person>,
    /// De bots in de plek: niet bij Mensen, maar wel te melden via hun
    /// kaartje.
    pub bots: Vec<Person>,
    /// Players we muted here; the server does not say who is muted.
    pub muted: HashSet<AvatarId>,
    /// First row on screen.
    pub page: usize,
    /// The player being reported, while choosing a reason.
    pub reporting: Option<AvatarId>,
    pub confirm: Option<Confirm>,
    /// Banned from our plek; only sent to its owner.
    pub bans: Vec<String>,
    /// Open reports, newest first; only for beheerders.
    pub reports: Vec<Report>,
    pub report_page: usize,
    pub message: String,
    /// A notice from the server, still to be shown as a melding.
    pub notice: Option<String>,
    /// The panel opened this frame: close the others.
    pub just_opened: bool,
    /// "Fluister" was clicked: the name to whisper to in the chat bar.
    pub whisper: Option<String>,
}

impl ModUi {
    /// Whether we may mute and send away here.
    pub fn moderator(&self) -> bool {
        self.admin || self.room.is_owner || self.room.may_moderate
    }

    fn is_owner_name(&self, name: &str) -> bool {
        self.room.owner.as_deref() == Some(name)
    }

    /// The person on row `i` of the current page.
    pub fn person(&self, i: usize) -> Option<&Person> {
        self.people.get(self.page + i)
    }

    pub fn report(&self, i: usize) -> Option<&Report> {
        self.reports.get(self.report_page + i)
    }

    /// Which buttons row `i` shows: report, mute and send away, ban, ban
    /// everywhere.
    pub fn buttons(&self, i: usize) -> (bool, bool, bool, bool) {
        let Some(person) = self.person(i) else {
            return (false, false, false, false);
        };
        let other = Some(person.user) != self.me;
        let touchable = other && self.moderator() && !self.is_owner_name(&person.name);
        let own_plek = self.room.owner.is_some();
        (other, touchable, touchable && own_plek, other && self.admin)
    }

    /// Ourselves first, the rest by name, so rows stay put.
    fn sort(&mut self) {
        let me = self.me;
        self.people.sort_by(|a, b| {
            (Some(b.user) == me)
                .cmp(&(Some(a.user) == me))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    /// Whether `msg` changes anything here; most messages do not, and
    /// leaving the panel untouched spares redrawing it.
    pub fn cares(msg: &ServerMsg) -> bool {
        matches!(
            msg,
            ServerMsg::Welcome { .. }
                | ServerMsg::RoomSnapshot { .. }
                | ServerMsg::RoomUpdated { .. }
                | ServerMsg::AvatarJoined { .. }
                | ServerMsg::AvatarLeft { .. }
                | ServerMsg::RoomBans { .. }
                | ServerMsg::Reports { .. }
                | ServerMsg::Notice { .. }
                | ServerMsg::Error { .. }
        )
    }

    /// Takes in a message from the server.
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::Welcome { user, admin, .. } => {
                self.me = Some(user.id);
                self.admin = *admin;
                self.reports.clear();
                if !admin && self.view == View::Reports {
                    self.view = View::People;
                }
            }
            ServerMsg::RoomSnapshot { room, avatars, .. } => {
                self.room = room.clone();
                // Bots staan niet bij Mensen: je kunt ze niet melden of
                // wegsturen, en hun kaartje is er niet.
                self.people = avatars
                    .iter()
                    .filter(|a| a.bot.is_none())
                    .map(|a| Person {
                        avatar: a.id,
                        user: a.user,
                        name: a.name.clone(),
                    })
                    .collect();
                self.bots = avatars
                    .iter()
                    .filter(|a| a.bot.is_some())
                    .map(|a| Person {
                        avatar: a.id,
                        user: a.user,
                        name: a.name.clone(),
                    })
                    .collect();
                self.sort();
                self.muted.clear();
                self.bans.clear();
                self.page = 0;
                self.view = View::People;
                self.reporting = None;
                self.confirm = None;
            }
            ServerMsg::RoomUpdated { room } if room.id == self.room.id => {
                self.room = room.clone();
            }
            ServerMsg::AvatarJoined { avatar } => {
                self.people.retain(|p| p.avatar != avatar.id);
                self.bots.retain(|p| p.avatar != avatar.id);
                if avatar.bot.is_some() {
                    self.bots.push(Person {
                        avatar: avatar.id,
                        user: avatar.user,
                        name: avatar.name.clone(),
                    });
                } else {
                    self.people.push(Person {
                        avatar: avatar.id,
                        user: avatar.user,
                        name: avatar.name.clone(),
                    });
                    self.sort();
                }
            }
            ServerMsg::AvatarLeft { id } => {
                self.people.retain(|p| p.avatar != *id);
                self.bots.retain(|p| p.avatar != *id);
                self.muted.remove(id);
                if self.reporting == Some(*id) {
                    self.reporting = None;
                }
                if self.page >= self.people.len() {
                    self.page = self.page.saturating_sub(PEOPLE_ROWS);
                }
            }
            ServerMsg::RoomBans { names } => self.bans.clone_from(names),
            ServerMsg::Reports { reports } => {
                self.reports.clone_from(reports);
                if self.report_page >= self.reports.len() {
                    self.report_page = 0;
                }
                self.message = if reports.is_empty() {
                    Tekst::GeenOpenMeldingen.tekst().to_owned()
                } else {
                    String::new()
                };
            }
            ServerMsg::Notice { text } => {
                // With the panel open its message says it.
                if self.open {
                    self.message.clone_from(text);
                } else {
                    self.notice = Some(text.clone());
                }
            }
            ServerMsg::Error { code, message } if self.open => {
                if matches!(
                    code,
                    ErrorCode::NotModerator
                        | ErrorCode::BadTarget
                        | ErrorCode::CannotUse
                        | ErrorCode::UnknownPlayer
                        | ErrorCode::RateLimited
                        | ErrorCode::BadSettings
                ) {
                    self.message.clone_from(message);
                }
            }
            _ => {}
        }
    }

    /// What a click on `action` sends to the server, if anything.
    pub fn press(&mut self, action: ModButton) -> Option<ClientMsg> {
        let confirm = self.confirm.take();
        match action {
            ModButton::Toggle => {
                self.open = !self.open;
                self.just_opened = self.open;
                self.message.clear();
                self.reporting = None;
                None
            }
            ModButton::Close => {
                self.open = false;
                None
            }
            ModButton::People => {
                self.view = View::People;
                self.message.clear();
                None
            }
            ModButton::Reports => {
                self.view = View::Reports;
                self.message = Tekst::EvenKijken.tekst().to_owned();
                Some(ClientMsg::ListReports)
            }
            ModButton::Previous => {
                match self.view {
                    View::People => self.page = self.page.saturating_sub(PEOPLE_ROWS),
                    View::Reports => {
                        self.report_page = self.report_page.saturating_sub(REPORT_ROWS);
                    }
                }
                None
            }
            ModButton::Next => {
                match self.view {
                    View::People if self.page + PEOPLE_ROWS < self.people.len() => {
                        self.page += PEOPLE_ROWS;
                    }
                    View::Reports if self.report_page + REPORT_ROWS < self.reports.len() => {
                        self.report_page += REPORT_ROWS;
                    }
                    _ => {}
                }
                None
            }
            ModButton::Whisper(i) => {
                self.whisper = Some(self.person(i)?.name.clone());
                self.open = false;
                None
            }
            ModButton::Report(i) => {
                self.reporting = self.person(i).map(|p| p.avatar);
                self.message.clear();
                None
            }
            ModButton::Reason(reason) => {
                let avatar = self.reporting.take()?;
                self.message = Tekst::MeldingVersturen.tekst().to_owned();
                Some(ClientMsg::Report { avatar, reason })
            }
            ModButton::CancelReport => {
                self.reporting = None;
                None
            }
            ModButton::Mute(i) => {
                let avatar = self.person(i)?.avatar;
                let action = if self.muted.remove(&avatar) {
                    ModAction::Unmute
                } else {
                    self.muted.insert(avatar);
                    ModAction::Mute
                };
                Some(ClientMsg::Moderate { avatar, action })
            }
            ModButton::Kick(i) => {
                let avatar = self.person(i)?.avatar;
                Some(ClientMsg::Moderate {
                    avatar,
                    action: ModAction::Kick,
                })
            }
            ModButton::Ban(i) => {
                let avatar = self.person(i)?.avatar;
                if confirm == Some(Confirm::Ban(avatar)) {
                    Some(ClientMsg::Moderate {
                        avatar,
                        action: ModAction::Ban,
                    })
                } else {
                    self.confirm = Some(Confirm::Ban(avatar));
                    None
                }
            }
            ModButton::Everywhere(i) => {
                let user = self.person(i)?.user;
                self.ban_everywhere(user, confirm)
            }
            ModButton::Lift(j) => {
                let name = self.bans.get(j)?.clone();
                Some(ClientMsg::LiftBan { name })
            }
            ModButton::Handled(k) => {
                let id = self.report(k)?.id;
                Some(ClientMsg::HandleReport { id })
            }
            ModButton::BanReported(k) => {
                let user = self.report(k)?.target_user;
                self.ban_everywhere(user, confirm)
            }
        }
    }

    fn ban_everywhere(&mut self, user: UserId, confirm: Option<Confirm>) -> Option<ClientMsg> {
        if confirm == Some(Confirm::Everywhere(user)) {
            Some(ClientMsg::GlobalBan {
                user,
                days: BAN_DAYS,
            })
        } else {
            self.confirm = Some(Confirm::Everywhere(user));
            None
        }
    }
}

/// The parts of the panel that show and hide.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Panel,
    Tabs,
    People,
    Row(usize),
    ReasonBar,
    BansTitle,
    BanRow(usize),
    Reports,
    ReportRow(usize),
}

/// The buttons of the panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModButton {
    Toggle,
    Close,
    People,
    Reports,
    Previous,
    Next,
    Whisper(usize),
    Report(usize),
    Reason(ReportReason),
    CancelReport,
    Mute(usize),
    Kick(usize),
    Ban(usize),
    Everywhere(usize),
    Lift(usize),
    Handled(usize),
    BanReported(usize),
}

/// Texts that change.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Title,
    Row(usize),
    Mute(usize),
    Ban(usize),
    Everywhere(usize),
    Reason,
    BanName(usize),
    ReportHead(usize),
    ReportChat(usize),
    BanReported(usize),
    Page,
    Message,
}

pub struct ModeratiePlugin;

impl Plugin for ModeratiePlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<ModUi>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (receive, press_buttons, close_for_other_panels)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panel, colour_buttons).in_set(room::RoomSystems::Views),
            )
            .add_systems(Update, people_button.before(room::RoomSystems::Sources));
    }
}

/// "N aanwezig" in the status bar opens the panel.
fn people_button(mut commands: Commands, parts: Query<Entity, Added<crate::hud::MensenDeel>>) {
    for entity in &parts {
        commands.entity(entity).insert((
            ModButton::Toggle,
            ClickButton,
            crate::uikit::Tip(Tekst::Mensen.tekst().to_owned()),
        ));
    }
}

const PANEL_WIDTH: f32 = 620.0;
const INNER: f32 = PANEL_WIDTH - 32.0;

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn button(label: &str, action: ModButton, width: f32) -> impl Bundle {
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
        crate::uikit::Look::Button,
        children![text(label, 13.0, palette::PANEL_TEXT)],
    )
}

fn labelled_button(action: ModButton, label: Label, width: f32) -> impl Bundle {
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
        crate::uikit::Look::Button,
        children![(label, text("", 13.0, palette::PANEL_TEXT))],
    )
}

fn row() -> Node {
    Node {
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(gap),
        ..default()
    }
}

fn clipped(width: f32, label: Label, size: f32, color: Color) -> impl Bundle {
    (
        Node {
            width: Val::Px(width),
            overflow: Overflow::clip(),
            ..default()
        },
        children![(label, text("", size, color), TextLayout::no_wrap())],
    )
}

fn spawn_panel(mut commands: Commands) {
    // The window, in the middle under the top row.
    let centre = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(84.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .id();
    commands
        .spawn((
            Part::Panel,
            Solid,
            ChildOf(centre),
            Node {
                row_gap: Val::Px(8.0),
                ..crate::uikit::window_node(PANEL_WIDTH)
            },
            crate::uikit::Look::Panel,
        ))
        .with_children(|panel| {
            crate::uikit::spawn_window_bar(
                panel,
                crate::uikit::Accent::Blue,
                crate::uikit::PixelIcon::Mensen,
                "",
                Label::Title,
                ModButton::Close,
            );
            panel.spawn((Part::Tabs, row())).with_children(|tabs| {
                tabs.spawn(button(Tekst::Mensen.tekst(), ModButton::People, 100.0));
                tabs.spawn(button(Tekst::Meldingen.tekst(), ModButton::Reports, 100.0));
            });
            panel
                .spawn((Part::People, column(6.0)))
                .with_children(|people| {
                    for i in 0..PEOPLE_ROWS {
                        people
                            .spawn((Part::Row(i), wrapping_row()))
                            .with_children(|r| {
                                r.spawn(clipped(126.0, Label::Row(i), 13.0, palette::PANEL_TEXT));
                                r.spawn(button(
                                    Tekst::Fluister.tekst(),
                                    ModButton::Whisper(i),
                                    72.0,
                                ));
                                r.spawn(button(Tekst::Meld.tekst(), ModButton::Report(i), 52.0));
                                r.spawn(labelled_button(ModButton::Mute(i), Label::Mute(i), 62.0));
                                r.spawn(button(Tekst::Weg.tekst(), ModButton::Kick(i), 46.0));
                                r.spawn(labelled_button(ModButton::Ban(i), Label::Ban(i), 58.0));
                                r.spawn(labelled_button(
                                    ModButton::Everywhere(i),
                                    Label::Everywhere(i),
                                    58.0,
                                ));
                            });
                    }
                    people
                        .spawn((Part::ReasonBar, column(6.0)))
                        .with_children(|bar| {
                            bar.spawn((Label::Reason, text("", 13.0, palette::PANEL_HINT)));
                            bar.spawn(row()).with_children(|r| {
                                for reason in ReportReason::ALL {
                                    r.spawn(button(
                                        reason.label(),
                                        ModButton::Reason(reason),
                                        80.0,
                                    ));
                                }
                                r.spawn(button(
                                    Tekst::Annuleer.tekst(),
                                    ModButton::CancelReport,
                                    80.0,
                                ));
                            });
                        });
                    people.spawn((
                        Part::BansTitle,
                        text(Tekst::VerbannenDezePlek.tekst(), 13.0, palette::PANEL_HINT),
                    ));
                    for j in 0..BAN_ROWS {
                        people.spawn((Part::BanRow(j), row())).with_children(|r| {
                            r.spawn(clipped(200.0, Label::BanName(j), 13.0, palette::PANEL_TEXT));
                            r.spawn(button(Tekst::HefOp.tekst(), ModButton::Lift(j), 70.0));
                        });
                    }
                });
            panel
                .spawn((Part::Reports, column(10.0)))
                .with_children(|reports| {
                    for k in 0..REPORT_ROWS {
                        reports
                            .spawn((Part::ReportRow(k), column(4.0)))
                            .with_children(|r| {
                                r.spawn((
                                    Label::ReportHead(k),
                                    text("", 13.0, palette::PANEL_TEXT),
                                    Node {
                                        max_width: Val::Px(INNER),
                                        ..default()
                                    },
                                ));
                                r.spawn((
                                    Label::ReportChat(k),
                                    text("", 12.0, palette::PANEL_HINT),
                                    Node {
                                        max_width: Val::Px(INNER),
                                        ..default()
                                    },
                                ));
                                r.spawn(row()).with_children(|b| {
                                    b.spawn(button(
                                        Tekst::Afgehandeld.tekst(),
                                        ModButton::Handled(k),
                                        110.0,
                                    ));
                                    b.spawn(labelled_button(
                                        ModButton::BanReported(k),
                                        Label::BanReported(k),
                                        130.0,
                                    ));
                                });
                            });
                    }
                });
            panel.spawn(row()).with_children(|r| {
                r.spawn(button("<", ModButton::Previous, 30.0));
                r.spawn((
                    Label::Page,
                    text("", 13.0, palette::PANEL_HINT),
                    Node {
                        width: Val::Px(70.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    TextLayout::justify(Justify::Center),
                ));
                r.spawn(button(">", ModButton::Next, 30.0));
            });
            panel.spawn((
                Label::Message,
                text("", 13.0, palette::PANEL_HINT),
                Node {
                    max_width: Val::Px(INNER),
                    ..default()
                },
            ));
        });
}

/// A row that goes on underneath when it does not fit.
fn wrapping_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: Val::Px(6.0),
        ..row()
    }
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut ui: ResMut<ModUi>,
    mut status: ResMut<StatusLine>,
    mut meldingen: MessageWriter<Melding>,
) {
    for Incoming(msg) in incoming.read() {
        if let ServerMsg::Error {
            code: ErrorCode::BannedEverywhere,
            message,
        } = msg
        {
            status.0.clone_from(message);
        }
        if ModUi::cares(msg) {
            ui.receive(msg);
        }
    }
    if ui.notice.is_some()
        && let Some(text) = ui.notice.take()
    {
        meldingen.write(Melding::info(text));
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&ModButton>,
    mut ui: ResMut<ModUi>,
    mut outgoing: MessageWriter<Outgoing>,
    chat: Option<ResMut<ChatInput>>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        if let Some(msg) = ui.press(*action) {
            outgoing.write(Outgoing(msg));
        }
    }
    // "Fluister" puts `@naam ` in the chat bar.
    if let Some(name) = ui.whisper.take()
        && let Some(mut chat) = chat
    {
        chat.0 = whisper_start(&name);
    }
}

/// One centred panel at a time: the Markt, the Plattegrond, the login
/// form and the Buren panel close this one and the other way round.
fn close_for_other_panels(
    mut ui: ResMut<ModUi>,
    mut markt: Option<ResMut<MarktUi>>,
    mut plekken: Option<ResMut<Plekken>>,
    mut account: Option<ResMut<AccountForm>>,
    mut buren: Option<ResMut<BurenUi>>,
) {
    let others_opened = markt.as_ref().is_some_and(|m| m.is_changed() && m.open)
        || plekken
            .as_ref()
            .is_some_and(|p| p.is_changed() && (p.map_open || p.settings_open))
        || account.as_ref().is_some_and(|a| a.is_changed() && a.open)
        || buren.as_ref().is_some_and(|b| b.is_changed() && b.open);
    if ui.just_opened {
        ui.just_opened = false;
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
        if let Some(buren) = buren.as_mut().filter(|b| b.open) {
            buren.open = false;
        }
    } else if others_opened && ui.open {
        ui.open = false;
    }
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

/// The lines shown for report `report`.
fn report_lines(report: &Report) -> (String, String) {
    let who = if report.target_guest {
        tekst!(NaamGast, name = report.target)
    } else {
        report.target.clone()
    };
    let head = tekst!(
        MeldingKop,
        reporter = report.reporter,
        who,
        room = report.room,
        reason = report.reason.label()
    );
    let start = report.chat.len().saturating_sub(REPORT_CHAT);
    let chat = if report.chat.is_empty() {
        Tekst::GeenChatPlek.tekst().to_owned()
    } else {
        report.chat[start..].join("\n")
    };
    (head, chat)
}

#[allow(clippy::type_complexity)]
fn show_panel(
    ui: Res<ModUi>,
    mut nodes: Query<
        (&mut Node, Option<&Part>, Option<&ModButton>),
        Or<(With<Part>, With<ModButton>)>,
    >,
    mut labels: Query<(&Label, &mut Text)>,
) {
    if !ui.is_changed() {
        return;
    }
    let people = ui.view == View::People;
    for (mut node, part, action) in &mut nodes {
        let display = match (part, action) {
            (Some(Part::Panel), _) => displayed(ui.open),
            (Some(Part::Tabs), _) => displayed(ui.admin),
            (Some(Part::People), _) => displayed(people),
            (Some(Part::Reports), _) => displayed(!people),
            (Some(Part::Row(i)), _) => displayed(ui.person(*i).is_some()),
            (Some(Part::ReasonBar), _) => displayed(ui.reporting.is_some()),
            (Some(Part::BansTitle), _) => displayed(ui.room.is_owner && !ui.bans.is_empty()),
            (Some(Part::BanRow(j)), _) => displayed(ui.room.is_owner && *j < ui.bans.len()),
            (Some(Part::ReportRow(k)), _) => displayed(ui.report(*k).is_some()),
            (None, Some(ModButton::Report(i) | ModButton::Whisper(i))) => {
                displayed(ui.buttons(*i).0)
            }
            (None, Some(ModButton::Mute(i))) => displayed(ui.buttons(*i).1),
            (None, Some(ModButton::Kick(i))) => {
                displayed(ui.buttons(*i).1 && ui.room.id != PLEIN_ID)
            }
            (None, Some(ModButton::Ban(i))) => displayed(ui.buttons(*i).2),
            (None, Some(ModButton::Everywhere(i))) => displayed(ui.buttons(*i).3),
            (None, Some(ModButton::BanReported(k))) => {
                displayed(ui.report(*k).is_some_and(|r| !r.target_guest))
            }
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    let sure = |c: Confirm, label: &str| {
        if ui.confirm == Some(c) {
            Tekst::Zeker.tekst().to_owned()
        } else {
            label.to_owned()
        }
    };
    for (label, mut text) in &mut labels {
        let content = match *label {
            Label::Title => match ui.view {
                View::People => tekst!(MensenIn, room = ui.room.name),
                View::Reports => Tekst::Meldingen.tekst().to_owned(),
            },
            Label::Row(i) => match ui.person(i) {
                Some(p) if Some(p.user) == ui.me => tekst!(NaamJij, name = p.name),
                Some(p) if ui.is_owner_name(&p.name) => tekst!(NaamEigenaar, name = p.name),
                Some(p) => p.name.clone(),
                None => String::new(),
            },
            Label::Mute(i) => match ui.person(i) {
                Some(p) if ui.muted.contains(&p.avatar) => Tekst::Praat.tekst().to_owned(),
                _ => Tekst::Demp.tekst().to_owned(),
            },
            Label::Ban(i) => match ui.person(i) {
                Some(p) => sure(Confirm::Ban(p.avatar), Tekst::Ban.tekst()),
                None => String::new(),
            },
            Label::Everywhere(i) => match ui.person(i) {
                Some(p) => sure(Confirm::Everywhere(p.user), Tekst::Overal.tekst()),
                None => String::new(),
            },
            Label::Reason => {
                let name = ui
                    .reporting
                    .and_then(|a| ui.people.iter().find(|p| p.avatar == a))
                    .map_or("", |p| p.name.as_str());
                tekst!(WaaromMeldBeheerdersZien, name)
            }
            Label::BanName(j) => ui.bans.get(j).cloned().unwrap_or_default(),
            Label::ReportHead(k) => ui.report(k).map(|r| report_lines(r).0).unwrap_or_default(),
            Label::ReportChat(k) => ui.report(k).map(|r| report_lines(r).1).unwrap_or_default(),
            Label::BanReported(k) => match ui.report(k) {
                Some(r) => sure(Confirm::Everywhere(r.target_user), Tekst::BanOveral.tekst()),
                None => String::new(),
            },
            Label::Page => {
                let (first, len, per) = match ui.view {
                    View::People => (ui.page, ui.people.len(), PEOPLE_ROWS),
                    View::Reports => (ui.report_page, ui.reports.len(), REPORT_ROWS),
                };
                let pages = len.div_ceil(per).max(1);
                format!("{} / {pages}", first / per + 1)
            }
            Label::Message => ui.message.clone(),
        };
        if text.0 != content {
            text.0 = content;
        }
    }
}

fn colour_buttons(
    ui: Res<ModUi>,
    mut buttons: Query<(&ModButton, &mut crate::uikit::On, &mut crate::uikit::Look)>,
) {
    use crate::uikit::{Look, On};
    for (action, mut on, mut look) in &mut buttons {
        let active = match action {
            ModButton::Toggle => ui.open,
            ModButton::People => ui.view == View::People,
            ModButton::Reports => ui.view == View::Reports,
            _ => false,
        };
        // A button that asks "are you sure?" turns red.
        let warn = match action {
            ModButton::Ban(i) => ui
                .person(*i)
                .is_some_and(|p| ui.confirm == Some(Confirm::Ban(p.avatar))),
            ModButton::Everywhere(i) => ui
                .person(*i)
                .is_some_and(|p| ui.confirm == Some(Confirm::Everywhere(p.user))),
            ModButton::BanReported(k) => ui
                .report(*k)
                .is_some_and(|r| ui.confirm == Some(Confirm::Everywhere(r.target_user))),
            _ => false,
        };
        on.set_if_neq(On(active));
        let calm = match action {
            ModButton::Toggle | ModButton::Close => continue,
            ModButton::People | ModButton::Reports => Look::Tab,
            _ => Look::Button,
        };
        look.set_if_neq(if warn { Look::Danger } else { calm });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{AvatarState, PROTOCOL_VERSION, RoomId, UserInfo};

    fn avatar(id: u32, user: u64, name: &str) -> AvatarState {
        AvatarState {
            id: AvatarId(id),
            user: UserId(user),
            name: name.to_owned(),
            pos: pixelplein_protocol::TilePos::new(0, 0),
            z: 0,
            dir: pixelplein_protocol::Direction::default(),
            gesture: None,
            asleep: false,
            appearance: pixelplein_protocol::Appearance::default(),
            bot: None,
        }
    }

    fn in_plek(admin: bool, is_owner: bool) -> ModUi {
        let mut ui = ModUi::default();
        ui.receive(&ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(1),
                name: "Eva".into(),
            },
            protocol: PROTOCOL_VERSION,
            admin,
        });
        ui.receive(&ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: RoomId(100),
                name: "Eva's kamer".into(),
                owner: Some("Eva".into()),
                is_owner,
                ..RoomInfo::default()
            },
            layout: String::new(),
            avatars: vec![avatar(2, 2, "Pim"), avatar(1, 1, "Eva")],
            items: Vec::new(),
        });
        ui
    }

    #[test]
    fn everyone_reports_but_only_the_owner_moderates() {
        let visitor = in_plek(false, false);
        assert_eq!(visitor.person(0).map(|p| p.name.as_str()), Some("Eva"));
        assert_eq!(visitor.buttons(0), (false, false, false, false));
        assert_eq!(visitor.buttons(1), (true, false, false, false));

        let owner = in_plek(false, true);
        assert_eq!(owner.buttons(1), (true, true, true, false));

        let admin = in_plek(true, false);
        assert_eq!(admin.buttons(1), (true, true, true, true));
    }

    #[test]
    fn fluister_picks_the_name_and_closes_the_panel() {
        let mut ui = in_plek(false, false);
        ui.open = true;
        assert_eq!(ui.press(ModButton::Whisper(1)), None);
        assert_eq!(ui.whisper.as_deref(), Some("Pim"));
        assert!(!ui.open);
    }

    #[test]
    fn a_report_needs_a_reason_and_a_ban_a_second_click() {
        let mut ui = in_plek(true, true);
        assert_eq!(ui.press(ModButton::Report(1)), None);
        assert_eq!(ui.reporting, Some(AvatarId(2)));
        assert_eq!(
            ui.press(ModButton::Reason(ReportReason::Spam)),
            Some(ClientMsg::Report {
                avatar: AvatarId(2),
                reason: ReportReason::Spam
            })
        );
        assert_eq!(ui.press(ModButton::Ban(1)), None);
        assert_eq!(
            ui.press(ModButton::Ban(1)),
            Some(ClientMsg::Moderate {
                avatar: AvatarId(2),
                action: ModAction::Ban
            })
        );
        // Something else in between asks again.
        assert_eq!(ui.press(ModButton::Everywhere(1)), None);
        assert!(ui.press(ModButton::Kick(1)).is_some());
        assert_eq!(ui.press(ModButton::Everywhere(1)), None);
        assert_eq!(
            ui.press(ModButton::Everywhere(1)),
            Some(ClientMsg::GlobalBan {
                user: UserId(2),
                days: BAN_DAYS
            })
        );
    }

    #[test]
    fn mute_toggles_and_people_come_and_go() {
        let mut ui = in_plek(false, true);
        assert_eq!(
            ui.press(ModButton::Mute(1)),
            Some(ClientMsg::Moderate {
                avatar: AvatarId(2),
                action: ModAction::Mute
            })
        );
        assert_eq!(
            ui.press(ModButton::Mute(1)),
            Some(ClientMsg::Moderate {
                avatar: AvatarId(2),
                action: ModAction::Unmute
            })
        );
        ui.receive(&ServerMsg::AvatarLeft { id: AvatarId(2) });
        assert_eq!(ui.people.len(), 1);
        ui.receive(&ServerMsg::AvatarJoined {
            avatar: avatar(3, 3, "Noor"),
        });
        assert_eq!(ui.person(1).map(|p| p.name.as_str()), Some("Noor"));
        ui.receive(&ServerMsg::AvatarJoined {
            avatar: avatar(4, 4, "Bas"),
        });
        let names: Vec<&str> = ui.people.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Eva", "Bas", "Noor"]);
    }

    #[test]
    fn notices_become_a_melding_or_the_panel_message() {
        let mut ui = in_plek(false, false);
        let notice = ServerMsg::Notice {
            text: "Je bent gedempt".into(),
        };
        ui.receive(&notice);
        assert_eq!(ui.notice.as_deref(), Some("Je bent gedempt"));
        // With the panel open, the panel says it.
        ui.notice = None;
        ui.open = true;
        ui.receive(&notice);
        assert!(ui.notice.is_none());
        assert_eq!(ui.message, "Je bent gedempt");
    }
}
