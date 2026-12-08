//! Ruilen (design M12): a panel in the middle of the screen where two
//! players in the same plek swap spul. A ruil starts from someone's
//! visitekaartje or from the Buren list (button "Ruil"). Both put spul from their rugzak on the table; every
//! change takes back both agreements. When both agree, both confirm once
//! more and the server swaps everything at once. Online only.

use bevy::prelude::*;
use pixelplein_protocol::ruil::MAX_RUIL_ITEMS;
use pixelplein_protocol::{ClientMsg, ErrorCode, ItemId, RugzakItem, RuilView, ServerMsg, UserId};

use crate::account::AccountForm;
use crate::buren::BurenUi;
use crate::icoon::{IconPlugin, ItemIcon};
use crate::markt::MarktUi;
use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::plekken::Plekken;
use crate::room::{self, MyRugzak, StatusLine};
use crate::spul::catalogue;
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Kinds of spul from the rugzak shown at once.
pub const MAX_KINDS: usize = 8;

/// Kinds of spul on our side of the table shown at once.
pub const MAX_GIVEN: usize = 6;

/// The ruil panel.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct RuilUi {
    /// Someone asks to ruil: their id and name.
    pub asked_by: Option<(UserId, String)>,
    /// The ruil underway.
    pub view: Option<RuilView>,
    pub message: String,
}

impl RuilUi {
    pub fn open(&self) -> bool {
        self.asked_by.is_some() || self.view.is_some()
    }

    /// Takes in a message from the server; a line for the status bar when
    /// something happened the player should notice.
    pub fn receive(&mut self, msg: &ServerMsg, rugzak: &mut MyRugzak) -> Option<String> {
        match msg {
            ServerMsg::Welcome { .. } => *self = Self::default(),
            ServerMsg::RuilAsked { user, name } => {
                self.asked_by = Some((*user, name.clone()));
                self.message.clear();
                return Some(tekst!(WilRuilen, name));
            }
            ServerMsg::RuilState { ruil } => {
                self.asked_by = None;
                self.view = Some(ruil.clone());
            }
            ServerMsg::RuilClosed { reason } => {
                self.asked_by = None;
                self.view = None;
                return Some(reason.clone());
            }
            ServerMsg::RuilDone { gave, got } => {
                self.view = None;
                for id in gave {
                    rugzak.remove(id.0);
                }
                for item in got {
                    rugzak.add(item);
                }
                return Some(if got.is_empty() {
                    Tekst::Geruild.tekst().to_owned()
                } else {
                    tekst!(GeruildKreeg, items = names(got))
                });
            }
            ServerMsg::Error {
                code: ErrorCode::NoRuil,
                message,
            } => {
                self.message.clone_from(message);
                return Some(message.clone());
            }
            ServerMsg::Error {
                code: ErrorCode::NotForSale,
                message,
            } if self.view.is_some() => self.message.clone_from(message),
            _ => {}
        }
        None
    }

    /// Our offer with one more `def` from the rugzak.
    pub fn add(&self, def: &str, rugzak: &MyRugzak) -> Option<ClientMsg> {
        let view = self.view.as_ref()?;
        if view.mine.len() >= MAX_RUIL_ITEMS {
            return None;
        }
        let extra = rugzak
            .0
            .iter()
            .find(|item| item.def == def && !view.mine.iter().any(|m| m.id == item.id))?;
        let mut items: Vec<ItemId> = view.mine.iter().map(|m| m.id).collect();
        items.push(extra.id);
        Some(ClientMsg::RuilOffer { items })
    }

    /// Our offer with one `def` less.
    pub fn take_back(&self, def: &str) -> Option<ClientMsg> {
        let view = self.view.as_ref()?;
        let last = view.mine.iter().rposition(|m| m.def == def)?;
        let items = view
            .mine
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != last)
            .map(|(_, m)| m.id)
            .collect();
        Some(ClientMsg::RuilOffer { items })
    }

    /// What is left in the rugzak to put in, by kind.
    pub fn rugzak_kinds(&self, rugzak: &MyRugzak) -> Vec<(String, usize)> {
        let offered = self.view.as_ref().map_or(&[][..], |v| v.mine.as_slice());
        let left: Vec<&RugzakItem> = rugzak
            .0
            .iter()
            .filter(|item| !offered.iter().any(|m| m.id == item.id))
            .collect();
        kinds(left)
    }

    /// Our side of the table, by kind.
    pub fn given_kinds(&self) -> Vec<(String, usize)> {
        self.view
            .as_ref()
            .map_or_else(Vec::new, |v| kinds(v.mine.iter().collect()))
    }

    /// Where the ruil stands, in a sentence.
    pub fn progress(&self) -> String {
        let Some(view) = &self.view else {
            return String::new();
        };
        let name = &view.name;
        match (view.both_agree(), view.i_confirm, view.they_confirm) {
            (true, false, false) => Tekst::JullieZijnAllebeiAkkoord.tekst().to_owned(),
            (true, true, _) => tekst!(JijHebtBevestigdWachten, name),
            (true, false, true) => tekst!(HeeftBevestigdKlikBevestig, name),
            (false, ..) => match (view.i_agree, view.they_agree) {
                (true, _) => tekst!(JijBentAkkoordWachten, name),
                (false, true) => tekst!(AkkoordKlikAkkoordGoed, name),
                (false, false) => Tekst::KiesSpulRugzakKlik.tekst().to_owned(),
            },
        }
    }
}

fn name_of(def: &str) -> String {
    catalogue()
        .get(def)
        .map_or_else(|| def.to_owned(), |d| d.name.clone())
}

/// Items grouped by kind, sorted by name.
fn kinds(items: Vec<&RugzakItem>) -> Vec<(String, usize)> {
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for item in items {
        match kinds.iter_mut().find(|(def, _)| *def == item.def) {
            Some((_, n)) => *n += 1,
            None => kinds.push((item.def.clone(), 1)),
        }
    }
    kinds.sort_by_key(|(def, _)| name_of(def));
    kinds
}

/// "Lamp, Stoel x2", or "niets".
pub fn names(items: &[RugzakItem]) -> String {
    let kinds = kinds(items.iter().collect());
    if kinds.is_empty() {
        return Tekst::NietsKlein.tekst().to_owned();
    }
    kinds
        .iter()
        .map(|(def, n)| {
            if *n > 1 {
                format!("{} x{n}", name_of(def))
            } else {
                name_of(def)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a button of the ruil panel does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuilButton {
    Yes,
    No,
    /// Put one more of kind `n` of the rugzak in.
    Add(usize),
    /// Take one of kind `n` of our side back.
    TakeBack(usize),
    Agree,
    Stop,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Panel,
    Invite,
    Table,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Title,
    Theirs,
    GivenHint,
    RugzakHint,
    Progress,
    Agree,
    Message,
}

const BUTTON: Color = Color::srgb(0.27, 0.33, 0.45);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.43, 0.57);
const BUTTON_ACTIVE: Color = Color::srgb(0.96, 0.55, 0.22);
const AGREED: Color = Color::srgb(0.30, 0.55, 0.38);

/// The ruil panel. Online only.
pub struct RuilPlugin;

impl Plugin for RuilPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        if !app.is_plugin_added::<IconPlugin>() {
            app.add_plugins(IconPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<RuilUi>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (receive, press_buttons, keep_in_front)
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

fn button(action: RuilButton, label: Option<Label>, caption: &str, width: f32) -> impl Bundle {
    let caption = (
        Text::new(caption),
        TextFont::from_font_size(13.0),
        TextColor(palette::PANEL_TEXT),
        TextLayout::no_wrap(),
    );
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(26.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
        children![(caption, LabelSlot(label))],
    )
}

/// Marks a button's caption with the label it shows, if any.
#[derive(Component)]
struct LabelSlot(Option<Label>);

fn wrap_row(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(gap),
        row_gap: Val::Px(gap),
        ..default()
    }
}

/// A place for one kind of spul in the panel: what the other gives, what
/// you give, or what is in your rugzak.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Theirs(usize),
    Given(usize),
    Kind(usize),
}

/// The tile of a slot, its picture, its name and its count badge.
#[derive(Component)]
struct Tile(Slot);

#[derive(Component)]
struct TileIcon(Slot);

#[derive(Component)]
struct TileName(Slot);

#[derive(Component)]
struct TileBadge(Slot);

#[derive(Component)]
struct TileCount(Slot);

/// Size of a picture on a tile.
const ICON: u32 = 52;
/// The light square behind a picture, like a bit of floor.
const ICON_BACK: Color = Color::srgb(0.965, 0.922, 0.847);
/// Most kinds the other side shows.
const MAX_THEIRS: usize = MAX_GIVEN;

/// A tile with a picture of spul; a button unless `action` is `None`.
fn spawn_tile(row: &mut ChildSpawnerCommands, slot: Slot, action: Option<RuilButton>) {
    let mut tile = row.spawn((
        Tile(slot),
        Node {
            width: Val::Px(80.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(2.0),
            padding: UiRect::all(Val::Px(3.0)),
            overflow: Overflow::clip(),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
    ));
    if let Some(action) = action {
        tile.insert((ClickButton, action));
    }
    tile.with_children(|card| {
        card.spawn((
            Node {
                width: Val::Px(ICON as f32 + 4.0),
                height: Val::Px(ICON as f32 + 4.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(ICON_BACK),
        ))
        .with_children(|frame| {
            frame.spawn((
                TileIcon(slot),
                ItemIcon::new(None, ICON),
                Node {
                    width: Val::Px(ICON as f32),
                    height: Val::Px(ICON as f32),
                    ..default()
                },
            ));
            frame
                .spawn((
                    TileBadge(slot),
                    Node {
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        top: Val::Px(1.0),
                        right: Val::Px(1.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(0.0)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BackgroundColor(BUTTON_ACTIVE),
                ))
                .with_children(|badge| {
                    badge.spawn((TileCount(slot), text("", 11.0, palette::PANEL_TEXT)));
                });
        });
        card.spawn((
            TileName(slot),
            text("", 10.0, palette::PANEL_TEXT),
            TextLayout::no_wrap(),
        ));
    });
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|centre| {
            centre
                .spawn((
                    Part::Panel,
                    Solid,
                    Node {
                        display: Display::None,
                        width: Val::Px(460.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    panel.spawn((Label::Title, text("", 16.0, palette::PANEL_TEXT)));
                    panel
                        .spawn((Part::Invite, wrap_row(8.0)))
                        .with_children(|invite| {
                            invite.spawn(button(
                                RuilButton::Yes,
                                None,
                                Tekst::JaRuilen.tekst(),
                                110.0,
                            ));
                            invite.spawn(button(RuilButton::No, None, Tekst::Nee.tekst(), 74.0));
                        });
                    panel
                        .spawn((
                            Part::Table,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(8.0),
                                ..default()
                            },
                        ))
                        .with_children(|table| {
                            table.spawn((
                                Label::Theirs,
                                text("", 13.0, palette::PANEL_TEXT),
                                Node {
                                    max_width: Val::Px(430.0),
                                    ..default()
                                },
                            ));
                            table.spawn(wrap_row(6.0)).with_children(|theirs| {
                                for i in 0..MAX_THEIRS {
                                    spawn_tile(theirs, Slot::Theirs(i), None);
                                }
                            });
                            table.spawn((Label::GivenHint, text("", 13.0, palette::PANEL_HINT)));
                            table.spawn(wrap_row(6.0)).with_children(|given| {
                                for i in 0..MAX_GIVEN {
                                    spawn_tile(
                                        given,
                                        Slot::Given(i),
                                        Some(RuilButton::TakeBack(i)),
                                    );
                                }
                            });
                            table.spawn((Label::RugzakHint, text("", 13.0, palette::PANEL_HINT)));
                            table.spawn(wrap_row(6.0)).with_children(|kinds| {
                                for i in 0..MAX_KINDS {
                                    spawn_tile(kinds, Slot::Kind(i), Some(RuilButton::Add(i)));
                                }
                            });
                            // Two lines high always, so the buttons under it
                            // stay in place.
                            table.spawn((
                                Label::Progress,
                                text("", 13.0, palette::PANEL_TEXT),
                                Node {
                                    max_width: Val::Px(430.0),
                                    min_height: Val::Px(34.0),
                                    ..default()
                                },
                            ));
                            table.spawn(wrap_row(8.0)).with_children(|row| {
                                row.spawn(button(
                                    RuilButton::Agree,
                                    Some(Label::Agree),
                                    Tekst::Akkoord.tekst(),
                                    110.0,
                                ));
                                row.spawn(button(
                                    RuilButton::Stop,
                                    None,
                                    Tekst::Stop.tekst(),
                                    74.0,
                                ));
                            });
                        });
                    panel.spawn((
                        Label::Message,
                        text("", 13.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(430.0),
                            ..default()
                        },
                    ));
                });
        });
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut ui: ResMut<RuilUi>,
    mut rugzak: ResMut<MyRugzak>,
    mut status: ResMut<StatusLine>,
) {
    for Incoming(msg) in incoming.read() {
        if let Some(note) = ui.receive(msg, &mut rugzak) {
            status.0 = note;
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&RuilButton>,
    mut ui: ResMut<RuilUi>,
    rugzak: Res<MyRugzak>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        let msg = match *action {
            RuilButton::Yes | RuilButton::No => {
                ui.asked_by.take().map(|(user, _)| ClientMsg::RuilAnswer {
                    user,
                    accept: *action == RuilButton::Yes,
                })
            }
            RuilButton::Add(i) => ui
                .rugzak_kinds(&rugzak)
                .get(i)
                .and_then(|(def, _)| ui.add(def, &rugzak)),
            RuilButton::TakeBack(i) => ui
                .given_kinds()
                .get(i)
                .and_then(|(def, _)| ui.take_back(def)),
            RuilButton::Agree => ui.view.is_some().then_some(ClientMsg::RuilAgree),
            RuilButton::Stop => ui.view.is_some().then_some(ClientMsg::RuilStop),
        };
        if let Some(msg) = msg {
            ui.message.clear();
            outgoing.write(Outgoing(msg));
        }
    }
}

/// While a ruil is open, the other panels in the same place stay shut.
fn keep_in_front(
    ui: Res<RuilUi>,
    mut markt: Option<ResMut<MarktUi>>,
    mut plekken: Option<ResMut<Plekken>>,
    mut account: Option<ResMut<AccountForm>>,
    mut buren: Option<ResMut<BurenUi>>,
) {
    if !ui.open() {
        return;
    }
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
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

#[allow(clippy::type_complexity)]
fn show_panel(
    ui: Res<RuilUi>,
    rugzak: Res<MyRugzak>,
    mut nodes: Query<
        (&mut Node, Option<&Part>, Option<&RuilButton>),
        (
            Or<(With<Part>, With<RuilButton>)>,
            Without<Tile>,
            Without<TileBadge>,
        ),
    >,
    mut labels: Query<(&Label, &mut Text), (Without<TileName>, Without<TileCount>)>,
    mut slots: Query<
        (&LabelSlot, &mut Text),
        (Without<Label>, Without<TileName>, Without<TileCount>),
    >,
    mut tiles: ParamSet<(
        Query<(&mut Node, &Tile)>,
        Query<(&mut Node, &TileBadge)>,
        Query<(&mut ItemIcon, &TileIcon)>,
        Query<(&mut Text, &TileName)>,
        Query<(&mut Text, &TileCount)>,
    )>,
) {
    if !ui.is_changed() && !rugzak.is_changed() {
        return;
    }
    let kinds = ui.rugzak_kinds(&rugzak);
    let given = ui.given_kinds();
    let theirs = ui
        .view
        .as_ref()
        .map_or_else(Vec::new, |v| self::kinds(v.theirs.iter().collect()));
    let slot = |slot: Slot| match slot {
        Slot::Theirs(i) => theirs.get(i),
        Slot::Given(i) => given.get(i),
        Slot::Kind(i) => kinds.get(i),
    };
    for (mut node, Tile(s)) in &mut tiles.p0() {
        let display = displayed(slot(*s).is_some());
        if node.display != display {
            node.display = display;
        }
    }
    for (mut node, TileBadge(s)) in &mut tiles.p1() {
        let display = displayed(slot(*s).is_some_and(|(_, n)| *n > 1));
        if node.display != display {
            node.display = display;
        }
    }
    for (mut icon, TileIcon(s)) in &mut tiles.p2() {
        let def = slot(*s).map(|(def, _)| def.clone());
        if icon.def != def {
            icon.def = def;
        }
    }
    for (mut text, TileName(s)) in &mut tiles.p3() {
        let new = slot(*s).map_or_else(String::new, |(def, _)| name_of(def));
        if text.0 != new {
            text.0 = new;
        }
    }
    for (mut text, TileCount(s)) in &mut tiles.p4() {
        let new = slot(*s).map_or_else(String::new, |(_, n)| tekst!(AantalKeer, n));
        if text.0 != new {
            text.0 = new;
        }
    }
    for (mut node, part, action) in &mut nodes {
        let display = match (part, action) {
            (Some(Part::Panel), _) => displayed(ui.open()),
            (Some(Part::Invite), _) => displayed(ui.asked_by.is_some() && ui.view.is_none()),
            (Some(Part::Table), _) => displayed(ui.view.is_some()),
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    let view = ui.view.as_ref();
    let content = |label: Label| -> String {
        match label {
            Label::Title => match (&ui.asked_by, view) {
                (_, Some(view)) => tekst!(RuilenMet, name = view.name),
                (Some((_, name)), None) => tekst!(WilRuilen, name),
                (None, None) => String::new(),
            },
            Label::Theirs => view.map_or_else(String::new, |v| {
                if v.theirs.is_empty() {
                    tekst!(GeeftNogNiets, name = v.name)
                } else {
                    tekst!(Geeft, name = v.name)
                }
            }),
            Label::GivenHint => {
                if given.is_empty() {
                    Tekst::JijGeeftNietsKlik.tekst().to_owned()
                } else {
                    Tekst::JijGeeftKlikTerug.tekst().to_owned()
                }
            }
            Label::RugzakHint => {
                if kinds.is_empty() {
                    Tekst::RugzakLeeg.tekst().to_owned()
                } else {
                    Tekst::UitJeRugzak.tekst().to_owned()
                }
            }
            Label::Progress => ui.progress(),
            Label::Agree => {
                if view.is_some_and(RuilView::both_agree) {
                    Tekst::Bevestig.tekst().to_owned()
                } else {
                    Tekst::Akkoord.tekst().to_owned()
                }
            }
            Label::Message => ui.message.clone(),
        }
    };
    for (label, mut text) in &mut labels {
        let new = content(*label);
        if text.0 != new {
            text.0 = new;
        }
    }
    for (LabelSlot(label), mut text) in &mut slots {
        if let Some(label) = label {
            let new = content(*label);
            if text.0 != new {
                text.0 = new;
            }
        }
    }
}

fn colour_buttons(
    pointer: Res<PointerOnUi>,
    ui: Res<RuilUi>,
    mut buttons: Query<(Entity, &RuilButton, &mut BackgroundColor)>,
) {
    let pressed_already = ui.view.as_ref().is_some_and(|v| {
        if v.both_agree() {
            v.i_confirm
        } else {
            v.i_agree
        }
    });
    for (entity, action, mut background) in &mut buttons {
        let colour = if pointer.pressed == Some(entity) {
            BUTTON_ACTIVE
        } else if *action == RuilButton::Agree && pressed_already {
            AGREED
        } else if pointer.button == Some(entity) {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        if background.0 != colour {
            background.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, def: &str) -> RugzakItem {
        RugzakItem {
            id: ItemId(id),
            def: def.to_owned(),
        }
    }

    fn view() -> RuilView {
        RuilView {
            with: UserId(2),
            name: "Noor".into(),
            mine: vec![item(1, "stoel")],
            theirs: vec![item(9, "lamp"), item(8, "lamp")],
            i_agree: false,
            they_agree: false,
            i_confirm: false,
            they_confirm: false,
        }
    }

    #[test]
    fn offers_grow_and_shrink_one_item_at_a_time() {
        let rugzak = MyRugzak(vec![item(1, "stoel"), item(2, "stoel"), item(3, "plant")]);
        let ui = RuilUi {
            view: Some(view()),
            ..RuilUi::default()
        };
        assert_eq!(
            ui.rugzak_kinds(&rugzak),
            vec![("plant".to_owned(), 1), ("stoel".to_owned(), 1)]
        );
        assert_eq!(
            ui.add("stoel", &rugzak),
            Some(ClientMsg::RuilOffer {
                items: vec![ItemId(1), ItemId(2)]
            })
        );
        assert_eq!(
            ui.take_back("stoel"),
            Some(ClientMsg::RuilOffer { items: Vec::new() })
        );
        assert_eq!(ui.take_back("plant"), None);
        assert_eq!(names(&view().theirs), "Lamp x2");
    }

    #[test]
    fn the_progress_line_follows_both_steps() {
        let mut ui = RuilUi {
            view: Some(view()),
            ..RuilUi::default()
        };
        assert!(ui.progress().starts_with("Kies spul"));
        let set = |ui: &mut RuilUi, f: fn(&mut RuilView)| {
            if let Some(v) = ui.view.as_mut() {
                f(v);
            }
        };
        set(&mut ui, |v| v.they_agree = true);
        assert!(ui.progress().starts_with("Noor is akkoord"));
        set(&mut ui, |v| v.i_agree = true);
        assert!(ui.progress().contains("Bevestig"));
        set(&mut ui, |v| v.i_confirm = true);
        assert_eq!(ui.progress(), "Jij hebt bevestigd. Wachten op Noor.");
    }

    #[test]
    fn a_finished_ruil_updates_the_rugzak() {
        let mut ui = RuilUi {
            view: Some(view()),
            ..RuilUi::default()
        };
        let mut rugzak = MyRugzak(vec![item(1, "stoel")]);
        let note = ui.receive(
            &ServerMsg::RuilDone {
                gave: vec![ItemId(1)],
                got: vec![item(9, "lamp"), item(8, "lamp")],
            },
            &mut rugzak,
        );
        assert_eq!(note.as_deref(), Some("Geruild! Je kreeg Lamp x2."));
        assert!(!ui.open());
        assert_eq!(rugzak.count("lamp"), 2);
        assert_eq!(rugzak.count("stoel"), 0);
    }
}
