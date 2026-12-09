//! Het gastenboek van de plek waar je bent: de knop "Gastenboek" in de
//! werkbalk (alleen in plekken van spelers) opent een paneel met de
//! boodschappen van bezoekers, nieuwste eerst. Een bezoeker typt er zelf
//! een bij; de eigenaar leest en wist. Elke boodschap van een ander kun je
//! melden. Alleen online.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::gastenboek::MAX_GASTENBOEK_CHARS;
use pixelplein_protocol::kaartje::day_text;
use pixelplein_protocol::{
    ClientMsg, ErrorCode, GastenboekEntry, ReportReason, RoomInfo, ServerMsg, UserId,
};

use crate::account::AccountForm;
use crate::buren::BurenUi;
use crate::markt::MarktUi;
use crate::moderatie::ModUi;
use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::plekken::Plekken;
use crate::room::{self, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Boodschappen tegelijk in beeld.
pub const ENTRY_ROWS: usize = 4;

const PANEL_WIDTH: f32 = 460.0;
const INNER: f32 = PANEL_WIDTH - 24.0;

/// Het paneel en wat het weet.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct GastenboekUi {
    pub open: bool,
    /// Het paneel ging deze frame open: sluit de andere.
    pub just_opened: bool,
    pub me: Option<UserId>,
    pub admin: bool,
    /// De server zette het gastenboek uit (feature flag).
    pub uit: bool,
    /// De plek waar we zijn.
    pub room: RoomInfo,
    /// De boodschappen, nieuwste eerst.
    pub entries: Vec<GastenboekEntry>,
    /// De eerste rij in beeld.
    pub page: usize,
    /// Wat we typen.
    pub draft: String,
    /// We stuurden een boodschap en wachten op het nieuwe gastenboek.
    pub sending: bool,
    /// De boodschap die we melden, terwijl we een reden kiezen.
    pub reporting: Option<u64>,
    /// De boodschap waarvoor "Wis" nog een keer geklikt moet worden.
    pub confirm: Option<u64>,
    pub message: String,
}

impl GastenboekUi {
    /// Of deze plek een gastenboek heeft: alleen plekken van spelers.
    pub fn available(&self) -> bool {
        self.room.owner.is_some() && !self.uit
    }

    /// Of we hier mogen schrijven: als bezoeker, niet in onze eigen plek.
    /// Of er iets te bladeren valt: meer boodschappen dan op één bladzijde.
    pub fn has_more_pages(&self) -> bool {
        self.entries.len() > ENTRY_ROWS
    }

    pub fn may_write(&self) -> bool {
        self.available() && !self.room.is_owner && self.me.is_some()
    }

    /// De boodschap op rij `i` van deze bladzijde.
    pub fn entry(&self, i: usize) -> Option<&GastenboekEntry> {
        self.entries.get(self.page + i)
    }

    /// Of rij `i` een knop Meld heeft: boodschappen van een ander.
    pub fn may_report(&self, i: usize) -> bool {
        self.entry(i)
            .is_some_and(|e| e.id != 0 && Some(e.user) != self.me)
    }

    /// Of rij `i` een knop Wis heeft: voor de eigenaar en beheerders elke
    /// boodschap, voor wie schreef de eigen.
    pub fn may_wipe(&self, i: usize) -> bool {
        self.entry(i).is_some_and(|e| {
            e.id != 0 && (self.room.is_owner || self.admin || Some(e.user) == self.me)
        })
    }

    /// Of `msg` hier iets verandert.
    pub fn cares(msg: &ServerMsg) -> bool {
        matches!(
            msg,
            ServerMsg::Welcome { .. }
                | ServerMsg::Flags { .. }
                | ServerMsg::RoomSnapshot { .. }
                | ServerMsg::RoomUpdated { .. }
                | ServerMsg::Gastenboek { .. }
                | ServerMsg::Notice { .. }
                | ServerMsg::Error { .. }
        )
    }

    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::Welcome { user, admin, .. } => {
                self.me = Some(user.id);
                self.admin = *admin;
            }
            ServerMsg::Flags { aan } => {
                self.uit = !pixelplein_protocol::ActieveFlags::uit_keys(aan)
                    .aan(pixelplein_protocol::Flag::Gastenboek);
                if self.uit {
                    self.open = false;
                }
            }
            ServerMsg::RoomSnapshot { room, .. } => {
                let same = room.id == self.room.id;
                self.room = room.clone();
                if !same {
                    self.open = false;
                    self.entries.clear();
                    self.draft.clear();
                }
                self.page = 0;
                self.sending = false;
                self.reporting = None;
                self.confirm = None;
                self.message.clear();
            }
            ServerMsg::RoomUpdated { room } if room.id == self.room.id => {
                self.room = room.clone();
            }
            ServerMsg::Gastenboek { room, entries } if *room == self.room.id => {
                self.entries.clone_from(entries);
                if self.page >= self.entries.len() {
                    self.page = 0;
                }
                if self.sending {
                    self.sending = false;
                    self.draft.clear();
                    self.page = 0;
                }
                self.message = if !entries.is_empty() {
                    String::new()
                } else if self.may_write() {
                    Tekst::GastenboekSchrijfEerste.tekst().to_owned()
                } else {
                    Tekst::GastenboekLeeg.tekst().to_owned()
                };
            }
            ServerMsg::Notice { text } if self.open => self.message.clone_from(text),
            ServerMsg::Error { code, message } if self.open => {
                if matches!(
                    code,
                    ErrorCode::BadChat
                        | ErrorCode::BadTarget
                        | ErrorCode::NoRights
                        | ErrorCode::CannotUse
                        | ErrorCode::RateLimited
                        | ErrorCode::Muted
                        | ErrorCode::NotLoggedIn
                        | ErrorCode::NotInRoom
                ) {
                    self.sending = false;
                    self.message.clone_from(message);
                }
            }
            _ => {}
        }
    }

    fn send_draft(&mut self) -> Option<ClientMsg> {
        let text = self.draft.trim();
        if text.is_empty() || !self.may_write() || self.sending {
            return None;
        }
        self.sending = true;
        self.message = Tekst::EvenGeduld.tekst().to_owned();
        Some(ClientMsg::WriteGastenboek {
            text: text.to_owned(),
        })
    }

    /// Wat een klik op `action` naar de server stuurt, als er iets is.
    pub fn press(&mut self, action: GastenboekButton) -> Option<ClientMsg> {
        let confirm = self.confirm.take();
        match action {
            GastenboekButton::Toggle => {
                self.open = !self.open;
                self.just_opened = self.open;
                self.reporting = None;
                if self.open && self.available() {
                    self.message = Tekst::EvenKijken.tekst().to_owned();
                    return Some(ClientMsg::Gastenboek);
                }
                None
            }
            GastenboekButton::Close => {
                self.open = false;
                None
            }
            GastenboekButton::Write => self.send_draft(),
            GastenboekButton::Previous => {
                self.page = self.page.saturating_sub(ENTRY_ROWS);
                None
            }
            GastenboekButton::Next => {
                if self.page + ENTRY_ROWS < self.entries.len() {
                    self.page += ENTRY_ROWS;
                }
                None
            }
            GastenboekButton::Report(i) => {
                self.reporting = self.entry(i).map(|e| e.id);
                self.message.clear();
                None
            }
            GastenboekButton::Reason(reason) => {
                let id = self.reporting.take()?;
                self.message = Tekst::MeldingVersturen.tekst().to_owned();
                Some(ClientMsg::ReportGastenboek { id, reason })
            }
            GastenboekButton::CancelReport => {
                self.reporting = None;
                None
            }
            GastenboekButton::Wipe(i) => {
                let id = self.entry(i)?.id;
                if confirm == Some(id) {
                    Some(ClientMsg::WipeGastenboek { id })
                } else {
                    self.confirm = Some(id);
                    None
                }
            }
        }
    }

    /// Eén toets terwijl we een boodschap typen.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> Option<ClientMsg> {
        match key {
            Key::Enter => return self.send_draft(),
            Key::Escape => self.open = false,
            Key::Backspace => {
                self.draft.pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && self.draft.chars().count() < MAX_GASTENBOEK_CHARS {
                        self.draft.push(c);
                    }
                }
            }
        }
        None
    }

    /// De kop van rij `i`: wie en welke dag.
    fn head(&self, i: usize) -> String {
        self.entry(i)
            .map(|e| tekst!(GastenboekKop, name = e.name, day = day_text(e.at)))
            .unwrap_or_default()
    }
}

/// De delen van het paneel die verschijnen en verdwijnen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Tool,
    Panel,
    Row(usize),
    ReasonBar,
    WriteRow,
    /// De knoppen om te bladeren: alleen als er meer dan één bladzijde is.
    Pager,
}

/// De knoppen van het paneel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GastenboekButton {
    Toggle,
    Close,
    Write,
    Previous,
    Next,
    Report(usize),
    Reason(ReportReason),
    CancelReport,
    Wipe(usize),
}

/// Teksten die veranderen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Title,
    Hint,
    Head(usize),
    Text(usize),
    Wipe(usize),
    Reason,
    Draft,
    Page,
    Message,
}

pub struct GastenboekPlugin;

impl Plugin for GastenboekPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<KeyboardInput>()
            .init_resource::<GastenboekUi>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (receive, press_buttons, type_draft, close_for_other_panels)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(Update, show_panel.in_set(room::RoomSystems::Views));
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn button(label: &str, action: GastenboekButton, width: f32) -> impl Bundle {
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

fn labelled_button(action: GastenboekButton, label: Label, width: f32) -> impl Bundle {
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

fn wrapped(label: Label, size: f32, color: Color) -> impl Bundle {
    (
        label,
        text("", size, color),
        Node {
            max_width: Val::Px(INNER),
            ..default()
        },
    )
}

fn spawn_panel(mut commands: Commands, bars: Option<Res<crate::uikit::Toolbars>>) {
    use crate::uikit::{Bar, PixelIcon, slot, spawn_tool};
    let tool = spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Bottom,
        slot::GASTENBOEK,
        PixelIcon::Boek,
        GastenboekButton::Toggle,
    );
    commands.entity(tool).insert(Part::Tool).with_child(text(
        Tekst::Gastenboek.tekst(),
        13.0,
        palette::PANEL_TEXT,
    ));

    // Midden bovenin, zoals de Plattegrond.
    let centre = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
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
                display: Display::None,
                width: Val::Px(PANEL_WIDTH),
                max_width: Val::Percent(96.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            },
            crate::uikit::Look::Panel,
        ))
        .with_children(|panel| {
            panel.spawn((Label::Title, text("", 16.0, palette::PANEL_TEXT)));
            panel.spawn(wrapped(Label::Hint, 12.0, palette::PANEL_HINT));
            panel
                .spawn((
                    Part::WriteRow,
                    Node {
                        column_gap: Val::Px(6.0),
                        align_items: AlignItems::Center,
                        width: Val::Percent(100.0),
                        ..default()
                    },
                ))
                .with_children(|r| {
                    r.spawn((
                        Node {
                            flex_grow: 1.0,
                            min_height: Val::Px(32.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                            align_items: AlignItems::Center,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        crate::uikit::Look::Field,
                        children![(Label::Draft, text("", 13.0, palette::INK))],
                    ));
                    r.spawn(button(
                        Tekst::Schrijf.tekst(),
                        GastenboekButton::Write,
                        74.0,
                    ));
                });
            for i in 0..ENTRY_ROWS {
                panel
                    .spawn((
                        Part::Row(i),
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            padding: UiRect::vertical(Val::Px(4.0)),
                            ..default()
                        },
                    ))
                    .with_children(|r| {
                        r.spawn(row()).with_children(|head| {
                            head.spawn((
                                Label::Head(i),
                                text("", 12.0, palette::PANEL_HINT),
                                Node {
                                    flex_grow: 1.0,
                                    ..default()
                                },
                            ));
                            head.spawn(button(
                                Tekst::Meld.tekst(),
                                GastenboekButton::Report(i),
                                52.0,
                            ));
                            head.spawn(labelled_button(
                                GastenboekButton::Wipe(i),
                                Label::Wipe(i),
                                64.0,
                            ));
                        });
                        r.spawn(wrapped(Label::Text(i), 14.0, palette::PANEL_TEXT));
                    });
            }
            panel
                .spawn((
                    Part::ReasonBar,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        ..default()
                    },
                ))
                .with_children(|bar| {
                    bar.spawn(wrapped(Label::Reason, 13.0, palette::PANEL_HINT));
                    bar.spawn(Node {
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(6.0),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    })
                    .with_children(|r| {
                        for reason in ReportReason::ALL {
                            r.spawn(button(
                                reason.label(),
                                GastenboekButton::Reason(reason),
                                80.0,
                            ));
                        }
                        r.spawn(button(
                            Tekst::Annuleer.tekst(),
                            GastenboekButton::CancelReport,
                            80.0,
                        ));
                    });
                });
            panel.spawn((Part::Pager, row())).with_children(|r| {
                r.spawn(button("<", GastenboekButton::Previous, 30.0));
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
                r.spawn(button(">", GastenboekButton::Next, 30.0));
            });
            panel.spawn(wrapped(Label::Message, 13.0, palette::PANEL_HINT));
            panel.spawn(button(Tekst::Sluit.tekst(), GastenboekButton::Close, 74.0));
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<GastenboekUi>) {
    for Incoming(msg) in incoming.read() {
        if GastenboekUi::cares(msg) {
            ui.receive(msg);
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&GastenboekButton>,
    mut ui: ResMut<GastenboekUi>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        if let Some(msg) = ui.press(*action) {
            outgoing.write(Outgoing(msg));
        }
    }
}

/// Typen gaat naar het gastenboek zolang het paneel open is en we er mogen
/// schrijven; de chat krijgt de toetsen dan niet.
fn type_draft(
    mut keys: MessageReader<KeyboardInput>,
    mut ui: ResMut<GastenboekUi>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let typing = ui.open && ui.may_write();
    if taken.gastenboek != typing {
        taken.gastenboek = typing;
    }
    if !typing {
        keys.clear();
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        if let Some(msg) = ui.key(&key.logical_key, key.text.as_deref()) {
            outgoing.write(Outgoing(msg));
        }
    }
}

/// Eén paneel in het midden tegelijk: gaat het gastenboek open, dan gaan de
/// andere dicht, en andersom.
#[allow(clippy::type_complexity)]
fn close_for_other_panels(
    mut ui: ResMut<GastenboekUi>,
    mut others: ParamSet<(
        Option<ResMut<MarktUi>>,
        Option<ResMut<Plekken>>,
        Option<ResMut<AccountForm>>,
        Option<ResMut<BurenUi>>,
        Option<ResMut<ModUi>>,
    )>,
) {
    if ui.just_opened {
        ui.just_opened = false;
        if let Some(mut m) = others.p0().filter(|m| m.open) {
            m.open = false;
        }
        if let Some(mut p) = others.p1().filter(|p| p.map_open || p.settings_open) {
            p.map_open = false;
            p.settings_open = false;
        }
        if let Some(mut a) = others.p2().filter(|a| a.open) {
            a.open = false;
        }
        if let Some(mut b) = others.p3().filter(|b| b.open) {
            b.open = false;
        }
        if let Some(mut m) = others.p4().filter(|m| m.open) {
            m.open = false;
        }
        return;
    }
    if !ui.open {
        return;
    }
    let opened = others.p0().is_some_and(|m| m.is_changed() && m.open)
        || others
            .p1()
            .is_some_and(|p| p.is_changed() && (p.map_open || p.settings_open))
        || others.p2().is_some_and(|a| a.is_changed() && a.open)
        || others.p3().is_some_and(|b| b.is_changed() && b.open)
        || others.p4().is_some_and(|m| m.is_changed() && m.open);
    if opened {
        ui.open = false;
    }
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

#[allow(clippy::type_complexity)]
fn show_panel(
    ui: Res<GastenboekUi>,
    mut nodes: Query<
        (&mut Node, Option<&Part>, Option<&GastenboekButton>),
        Or<(With<Part>, With<GastenboekButton>)>,
    >,
    mut labels: Query<(&Label, &mut Text)>,
) {
    if !ui.is_changed() {
        return;
    }
    for (mut node, part, action) in &mut nodes {
        let display = match (part, action) {
            (Some(Part::Tool), _) => displayed(ui.available()),
            (Some(Part::Panel), _) => displayed(ui.open && ui.available()),
            (Some(Part::Row(i)), _) => displayed(ui.entry(*i).is_some()),
            (Some(Part::ReasonBar), _) => displayed(ui.reporting.is_some()),
            (Some(Part::WriteRow), _) => displayed(ui.may_write()),
            (Some(Part::Pager), _) => displayed(ui.has_more_pages()),
            (None, Some(GastenboekButton::Report(i))) => displayed(ui.may_report(*i)),
            (None, Some(GastenboekButton::Wipe(i))) => displayed(ui.may_wipe(*i)),
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (label, mut text) in &mut labels {
        let content = match *label {
            Label::Title => tekst!(GastenboekVan, room = ui.room.name),
            Label::Hint => if ui.room.is_owner {
                Tekst::GastenboekEigenaar
            } else {
                Tekst::GastenboekUitleg
            }
            .tekst()
            .to_owned(),
            Label::Head(i) => ui.head(i),
            Label::Text(i) => ui.entry(i).map(|e| e.text.clone()).unwrap_or_default(),
            Label::Wipe(i) => match ui.entry(i) {
                Some(e) if ui.confirm == Some(e.id) => Tekst::Zeker.tekst().to_owned(),
                _ => Tekst::Wis.tekst().to_owned(),
            },
            Label::Reason => {
                let name = ui
                    .reporting
                    .and_then(|id| ui.entries.iter().find(|e| e.id == id))
                    .map_or("", |e| e.name.as_str());
                tekst!(WaaromMeldBoodschap, name)
            }
            Label::Draft => {
                if ui.draft.is_empty() {
                    Tekst::GastenboekTyp.tekst().to_owned()
                } else {
                    format!("{}|", ui.draft)
                }
            }
            Label::Page => {
                let pages = ui.entries.len().div_ceil(ENTRY_ROWS).max(1);
                format!("{} / {pages}", ui.page / ENTRY_ROWS + 1)
            }
            Label::Message => ui.message.clone(),
        };
        if text.0 != content {
            text.0 = content;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{PROTOCOL_VERSION, RoomId, UserInfo};

    fn entry(id: u64, user: u64, name: &str, text: &str) -> GastenboekEntry {
        GastenboekEntry {
            id,
            user: UserId(user),
            name: name.into(),
            text: text.into(),
            at: 1_796_752_800,
        }
    }

    /// Wij zijn Sem (5), in de plek van Mira.
    fn in_plek(is_owner: bool) -> GastenboekUi {
        let mut ui = GastenboekUi::default();
        ui.receive(&ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(5),
                name: "Sem".into(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        });
        ui.receive(&ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: RoomId(101),
                name: "Zolder".into(),
                owner: Some("Mira".into()),
                is_owner,
                ..RoomInfo::default()
            },
            layout: String::new(),
            avatars: Vec::new(),
            items: Vec::new(),
        });
        ui
    }

    #[test]
    fn openen_vraagt_het_gastenboek_en_toont_wat_terugkomt() {
        let mut ui = in_plek(false);
        assert!(ui.available() && ui.may_write());
        assert_eq!(
            ui.press(GastenboekButton::Toggle),
            Some(ClientMsg::Gastenboek)
        );
        ui.receive(&ServerMsg::Gastenboek {
            room: RoomId(101),
            entries: Vec::new(),
        });
        assert_eq!(ui.message, Tekst::GastenboekSchrijfEerste.tekst());
        ui.receive(&ServerMsg::Gastenboek {
            room: RoomId(101),
            entries: vec![entry(2, 7, "Lot", "Hoi!"), entry(1, 5, "Sem", "Leuk")],
        });
        assert_eq!(ui.head(0), "Lot, 8 december 2026");
        // Melden mag bij een ander, wissen bij jezelf.
        assert!(ui.may_report(0) && !ui.may_wipe(0));
        assert!(!ui.may_report(1) && ui.may_wipe(1));
    }

    #[test]
    fn bladeren_alleen_bij_meer_dan_een_bladzijde() {
        let mut ui = in_plek(true);
        assert!(!ui.has_more_pages());
        ui.entries = (0..ENTRY_ROWS as u64)
            .map(|i| entry(i, 2, "Bezoeker", "Hoi"))
            .collect();
        assert!(!ui.has_more_pages());
        ui.entries.push(entry(99, 2, "Bezoeker", "Nog een"));
        assert!(ui.has_more_pages());
    }

    #[test]
    fn typen_en_versturen() {
        let mut ui = in_plek(false);
        ui.press(GastenboekButton::Toggle);
        for c in ["H", "o", "i"] {
            ui.key(&Key::Character(c.into()), Some(c));
        }
        ui.key(&Key::Backspace, None);
        ui.key(&Key::Character("j".into()), Some("j"));
        assert_eq!(ui.draft, "Hoj");
        assert_eq!(
            ui.key(&Key::Enter, None),
            Some(ClientMsg::WriteGastenboek { text: "Hoj".into() })
        );
        // Twee keer Enter stuurt hem niet twee keer.
        assert_eq!(ui.key(&Key::Enter, None), None);
        ui.receive(&ServerMsg::Gastenboek {
            room: RoomId(101),
            entries: vec![entry(1, 5, "Sem", "Hoj")],
        });
        assert!(ui.draft.is_empty() && !ui.sending);

        // Niet langer dan mag.
        for _ in 0..MAX_GASTENBOEK_CHARS + 5 {
            ui.key(&Key::Character("a".into()), Some("a"));
        }
        assert_eq!(ui.draft.chars().count(), MAX_GASTENBOEK_CHARS);
    }

    #[test]
    fn de_eigenaar_wist_na_een_tweede_klik_en_meldt_met_een_reden() {
        let mut ui = in_plek(true);
        assert!(!ui.may_write());
        ui.receive(&ServerMsg::Gastenboek {
            room: RoomId(101),
            entries: vec![entry(3, 7, "Lot", "Doei")],
        });
        assert!(ui.may_wipe(0) && ui.may_report(0));
        assert_eq!(ui.press(GastenboekButton::Wipe(0)), None);
        assert_eq!(ui.confirm, Some(3));
        assert_eq!(
            ui.press(GastenboekButton::Wipe(0)),
            Some(ClientMsg::WipeGastenboek { id: 3 })
        );
        assert_eq!(ui.press(GastenboekButton::Report(0)), None);
        assert_eq!(
            ui.press(GastenboekButton::Reason(ReportReason::Bullying)),
            Some(ClientMsg::ReportGastenboek {
                id: 3,
                reason: ReportReason::Bullying
            })
        );
    }

    #[test]
    fn plekken_van_pixelplein_hebben_geen_gastenboek() {
        let mut ui = in_plek(false);
        ui.open = true;
        ui.receive(&ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: RoomId(1),
                name: "Het Plein".into(),
                ..RoomInfo::default()
            },
            layout: String::new(),
            avatars: Vec::new(),
            items: Vec::new(),
        });
        assert!(!ui.available() && !ui.open);
        assert_eq!(ui.press(GastenboekButton::Toggle), None);
    }

    #[test]
    fn een_gastenboek_dat_uit_staat_verdwijnt() {
        let mut ui = in_plek(false);
        ui.open = true;
        ui.receive(&ServerMsg::Flags {
            aan: vec!["markt".into()],
        });
        assert!(!ui.available() && !ui.open);
        ui.receive(&ServerMsg::Flags {
            aan: vec!["gastenboek".into()],
        });
        assert!(ui.available());
    }
}
