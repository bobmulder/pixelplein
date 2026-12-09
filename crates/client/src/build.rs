//! Building (design M7): in a plek where the player may build, the button
//! "Bouwen" at the bottom right opens the rugzak with every kind of spul.
//!
//! - Pick something from the rugzak, and a see-through copy follows the
//!   pointer; a click on the floor puts it there. It turns red where it
//!   cannot go. Right-click turns it, Esc stops.
//! - While building, a click on spul in the plek selects it: turn it, move
//!   it (click where it should go) or pick it up.
//!
//! - Bouwhulp: Shift-click places a whole row from the last item put down;
//!   "Ongedaan" (or Ctrl+Z) undoes the last change; the owner can pick up
//!   everything at once ("Alles oppakken", twice to be sure).
//!
//! The rules are checked here only to colour the copy; the server (or the
//! offline room) decides. While the rugzak is closed, clicks walk as usual.

use bevy::prelude::*;
use bevy::sprite_render::AlphaMode2d;
use pixelplein_protocol::ItemId;
use pixelplein_protocol::kleding::is_kleding;
use pixelplein_world::{Item, TilePos, footprint};

use crate::icoon::{IconPlugin, ItemIcon};
use crate::input::{BuildClicked, HoveredTile};
use crate::iso::{layer, tile_translation};
use crate::kleding::AantrekWens;
use crate::palette;
use crate::render::marker_mesh;
use crate::room::{
    self, BuildRequest, CurrentRoom, DestinationWanted, MyRugzak, PlekDetails, RoomSpul,
};
use crate::spul::{catalogue, spawn_item};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// What the player is doing with the spul.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Building {
    /// The rugzak is open: clicks are for building, not walking.
    pub open: bool,
    pub tool: Tool,
    /// What to undo, the last change last.
    pub history: Vec<Undo>,
    /// Where the last item was put down, the start of a row.
    pub row_start: Option<TilePos>,
    /// "Alles oppakken" was clicked once; a second click does it.
    pub confirm_all: bool,
}

/// Most changes "Ongedaan" remembers.
const MAX_HISTORY: usize = 50;

/// Most items one Shift-click puts down, within the server's build limit.
pub const MAX_ROW: usize = 8;

/// How to take back one change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undo {
    /// Pick up the `def` that was put down at `pos`.
    Place { def: String, pos: TilePos },
    /// Put item `id` back where it stood.
    Move { id: u64, pos: TilePos, rot: u8 },
    /// Put a `def` down again where it was picked up.
    Pickup { def: String, pos: TilePos, rot: u8 },
}

/// How to take `request` back, judged before it is carried out.
pub fn undo_for(request: &BuildRequest, spul: &RoomSpul, rugzak: &MyRugzak) -> Option<Undo> {
    match request {
        BuildRequest::Place { def, pos, .. } => Some(Undo::Place {
            def: def.clone(),
            pos: *pos,
        }),
        BuildRequest::PlaceOwned { id, pos, .. } => {
            let def = rugzak.0.iter().find(|i| i.id.0 == *id)?.def.clone();
            Some(Undo::Place { def, pos: *pos })
        }
        BuildRequest::Move { id, .. } | BuildRequest::Rotate { id } => {
            let item = spul.furniture.get(*id)?;
            Some(Undo::Move {
                id: *id,
                pos: item.pos,
                rot: item.rot,
            })
        }
        BuildRequest::Pickup { id } => {
            let item = spul.furniture.get(*id)?;
            Some(Undo::Pickup {
                def: spul.defs.get(id)?.clone(),
                pos: item.pos,
                rot: item.rot,
            })
        }
        BuildRequest::PickupAll | BuildRequest::Use { .. } | BuildRequest::Target { .. } => None,
    }
}

/// The request that undoes `undo` now, if it still can be undone.
pub fn undo_request(
    undo: &Undo,
    spul: &RoomSpul,
    rugzak: &MyRugzak,
    owned: bool,
) -> Option<BuildRequest> {
    match undo {
        Undo::Place { def, pos } => {
            // The highest such item on that tile: the one put down last.
            let (id, _) = spul
                .furniture
                .iter()
                .filter(|(id, item)| item.pos == *pos && spul.defs.get(id) == Some(def))
                .max_by_key(|(_, item)| item.z)?;
            Some(BuildRequest::Pickup { id })
        }
        Undo::Move { id, pos, rot } => {
            spul.furniture.get(*id)?;
            Some(BuildRequest::Move {
                id: *id,
                pos: *pos,
                rot: *rot,
            })
        }
        Undo::Pickup { def, pos, rot } if owned => Some(BuildRequest::PlaceOwned {
            id: rugzak.first(def)?,
            pos: *pos,
            rot: *rot,
        }),
        Undo::Pickup { def, pos, rot } => Some(BuildRequest::Place {
            def: def.clone(),
            pos: *pos,
            rot: *rot,
        }),
    }
}

/// The tiles of a row of `def` turned to `rot` from `start` (where one
/// stands already) towards `end`, straight along the longer direction,
/// one item next to the other. `start` itself is not in it.
pub fn row_tiles(start: TilePos, end: TilePos, def: &str, rot: u8) -> Vec<TilePos> {
    let Some(item) = catalogue().get(def) else {
        return Vec::new();
    };
    let (w, l) = item.shape().size(rot);
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    let (step, count) = if dx.abs() >= dy.abs() {
        ((dx.signum() * w, 0), dx.abs() / w)
    } else {
        ((0, dy.signum() * l), dy.abs() / l)
    };
    (1..=count)
        .take(MAX_ROW)
        .map(|k| TilePos::new(start.x + step.0 * k, start.y + step.1 * k))
        .collect()
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    #[default]
    None,
    /// Putting down a new item from the rugzak.
    Place { def: String, rot: u8 },
    /// Choosing where a placed item goes.
    Move { id: u64, rot: u8 },
    /// A placed item is selected.
    Selected(u64),
}

impl Building {
    /// Remembers how to take `request` back.
    pub fn remember(&mut self, request: &BuildRequest, spul: &RoomSpul, rugzak: &MyRugzak) {
        if let Some(undo) = undo_for(request, spul, rugzak) {
            self.history.push(undo);
            if self.history.len() > MAX_HISTORY {
                self.history.remove(0);
            }
        }
    }

    /// Turns the item in hand a quarter, or asks to turn the selected one.
    pub fn rotate(&mut self) -> Option<BuildRequest> {
        match &mut self.tool {
            Tool::Place { rot, .. } | Tool::Move { rot, .. } => {
                *rot = (*rot + 2) % 8;
                None
            }
            Tool::Selected(id) => Some(BuildRequest::Rotate { id: *id }),
            Tool::None => None,
        }
    }

    /// What a click on `tile` does.
    pub fn click(&mut self, tile: TilePos, spul: &RoomSpul) -> Option<BuildRequest> {
        match self.tool.clone() {
            Tool::Place { def, rot } => Some(BuildRequest::Place {
                def,
                pos: tile,
                rot,
            }),
            Tool::Move { id, rot } => {
                self.tool = Tool::Selected(id);
                Some(BuildRequest::Move { id, pos: tile, rot })
            }
            Tool::None | Tool::Selected(_) => {
                // What stands there, or else what hangs on the wall above.
                let found = spul
                    .furniture
                    .top_at(tile, None)
                    .or_else(|| spul.furniture.wall_at(tile, None));
                self.tool = match found {
                    Some((id, _)) => Tool::Selected(id),
                    None => Tool::None,
                };
                None
            }
        }
    }
}

/// What a button of the building panel does.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub enum BuildButton {
    Toggle,
    /// Take this kind of spul from the rugzak.
    Pick(String),
    Rotate,
    Move,
    Pickup,
    /// Choose where the selected deurmat goes.
    Destination,
    /// Take back the last change.
    Undo,
    /// Pick up everything in the plek (twice to be sure).
    PickupAll,
    /// Trek het gekozen kledingstuk uit de rugzak aan.
    Aantrekken,
}

#[derive(Component)]
struct OwnerRow;

#[derive(Component)]
struct BuildRoot;

#[derive(Component)]
struct BuildPanel;

#[derive(Component)]
struct SelectionRow;

#[derive(Component)]
struct SelectionName;

#[derive(Component)]
struct DestinationRow;

/// The count on a rugzak picture, and the badge it sits in.
#[derive(Component)]
struct PickLabel(String);

#[derive(Component)]
struct PickBadge(String);

#[derive(Component)]
struct EmptyHint;

/// The title of the panel: "Rugzak", or that the spul here is only to try.
#[derive(Component)]
struct PanelTitle;

/// Under the spul where it is free: that it does not stay.
#[derive(Component)]
struct TryHint;

/// The title of the building panel.
pub fn panel_title(from_rugzak: bool) -> &'static str {
    if from_rugzak {
        Tekst::Rugzak.tekst()
    } else {
        Tekst::ProberenGratis.tekst()
    }
}

const EMPTY_RUGZAK: Tekst = Tekst::RugzakLeegKoopSpul;

/// Whether spul here comes from the player's own rugzak (a player's plek)
/// rather than from the full catalogue (Pixelplein's own Plekken).
pub fn from_rugzak(details: &PlekDetails) -> bool {
    details.info.owner.is_some()
}

/// Size of a picture in the rugzak.
const ICON: u32 = 64;
fn spawn_pick(grid: &mut ChildSpawnerCommands, def: &str, name: &str) {
    grid.spawn((
        ClickButton,
        BuildButton::Pick(def.to_owned()),
        Node {
            width: Val::Px(86.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(3.0),
            padding: UiRect::all(Val::Px(4.0)),
            overflow: Overflow::clip(),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        crate::uikit::Look::Button,
    ))
    .with_children(|card| {
        card.spawn((
            Node {
                width: Val::Px(ICON as f32 + 4.0),
                height: Val::Px(ICON as f32 + 4.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            crate::uikit::Look::Picture,
        ))
        .with_children(|frame| {
            frame.spawn((
                ItemIcon::new(Some(def), ICON),
                Node {
                    width: Val::Px(ICON as f32),
                    height: Val::Px(ICON as f32),
                    ..default()
                },
            ));
            frame
                .spawn((
                    PickBadge(def.to_owned()),
                    Node {
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        top: Val::Px(2.0),
                        right: Val::Px(2.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    crate::uikit::Look::Badge,
                ))
                .with_children(|badge| {
                    badge.spawn((
                        PickLabel(def.to_owned()),
                        label("", 11.0, palette::PANEL_TEXT),
                    ));
                });
        });
        card.spawn((
            label(name, 11.0, palette::PANEL_TEXT),
            TextLayout::justify(Justify::Center),
        ));
    });
}

/// The badge on a rugzak picture: how many you have, in your own plek.
pub fn count_text(owned: bool, count: usize) -> Option<String> {
    (owned && count > 0).then(|| tekst!(AantalKeer, n = count))
}

#[derive(Component)]
struct ToolHint;

#[derive(Component)]
struct ToggleLabel;

/// The see-through copy and the selection marks.
#[derive(Component, Clone)]
struct Ghost;

#[derive(Resource)]
struct GhostMaterials {
    fits: Handle<ColorMaterial>,
    blocked: Handle<ColorMaterial>,
    mark: Handle<ColorMaterial>,
}

/// The rugzak and the selection.
pub struct BuildPlugin;

impl Plugin for BuildPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        if !app.is_plugin_added::<IconPlugin>() {
            app.add_plugins(IconPlugin);
        }
        app.init_resource::<Building>()
            .add_message::<BuildClicked>()
            .add_message::<AantrekWens>()
            .add_systems(Startup, (spawn_panel, make_materials))
            .add_systems(
                Update,
                (
                    reset_on_new_room,
                    press_buttons,
                    build_clicks,
                    keys,
                    forget_gone_items,
                    drop_used_up,
                )
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panel, show_owner_row, colour_buttons, draw_ghost)
                    .in_set(room::RoomSystems::Views),
            );
    }
}

fn button(label: &str, action: BuildButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(28.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        crate::uikit::Look::Button,
        children![(
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(palette::PANEL_TEXT),
        )],
    )
}

fn label(text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn spawn_panel(mut commands: Commands, bars: Option<Res<crate::uikit::Toolbars>>) {
    commands
        .spawn((
            BuildRoot,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(12.0),
                bottom: Val::Px(80.0),
                display: Display::None,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(8.0),
                ..default()
            },
        ))
        .with_children(|column| {
            column
                .spawn((
                    BuildPanel,
                    Solid,
                    Node {
                        row_gap: Val::Px(8.0),
                        ..crate::uikit::window_node(320.0)
                    },
                    crate::uikit::Look::Panel,
                ))
                .with_children(|panel| {
                    crate::uikit::spawn_window_bar(
                        panel,
                        crate::uikit::Accent::Blue,
                        crate::uikit::PixelIcon::Rugzak,
                        Tekst::Rugzak.tekst(),
                        PanelTitle,
                        BuildButton::Toggle,
                    );
                    panel
                        .spawn((Node {
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(6.0),
                            max_height: Val::Vh(55.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },))
                        .with_children(|grid| {
                            for def in catalogue().iter_all().filter(|d| d.for_everyone()) {
                                spawn_pick(grid, &def.key, &def.name);
                            }
                        });
                    panel.spawn((
                        TryHint,
                        label(
                            Tekst::ProberenGratisUitleg.tekst(),
                            12.0,
                            palette::PANEL_HINT,
                        ),
                        Node {
                            display: Display::None,
                            max_width: Val::Px(260.0),
                            ..default()
                        },
                    ));
                    panel.spawn((
                        EmptyHint,
                        label(EMPTY_RUGZAK.tekst(), 13.0, palette::PANEL_HINT),
                        Node {
                            display: Display::None,
                            max_width: Val::Px(260.0),
                            ..default()
                        },
                    ));
                    panel
                        .spawn((
                            SelectionRow,
                            Node {
                                display: Display::None,
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(6.0),
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            row.spawn((SelectionName, label("", 14.0, palette::PANEL_TEXT)));
                            row.spawn(Node {
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|buttons| {
                                buttons.spawn(button(
                                    Tekst::Draai.tekst(),
                                    BuildButton::Rotate,
                                    74.0,
                                ));
                                buttons.spawn(button(
                                    Tekst::Verplaats.tekst(),
                                    BuildButton::Move,
                                    84.0,
                                ));
                                buttons.spawn(button(
                                    Tekst::PakOp.tekst(),
                                    BuildButton::Pickup,
                                    74.0,
                                ));
                            });
                            row.spawn((
                                DestinationRow,
                                Node {
                                    display: Display::None,
                                    ..default()
                                },
                            ))
                            .with_children(|buttons| {
                                buttons.spawn(button(
                                    Tekst::KiesBestemming.tekst(),
                                    BuildButton::Destination,
                                    244.0,
                                ));
                            });
                        });
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|buttons| {
                            buttons.spawn(button(Tekst::Ongedaan.tekst(), BuildButton::Undo, 98.0));
                            buttons.spawn((
                                button(Tekst::Aantrekken.tekst(), BuildButton::Aantrekken, 110.0),
                                crate::uikit::Tip(Tekst::AantrekkenTip.tekst().to_owned()),
                            ));
                            buttons
                                .spawn((
                                    OwnerRow,
                                    Node {
                                        display: Display::None,
                                        ..default()
                                    },
                                ))
                                .with_children(|row| {
                                    row.spawn(button(
                                        Tekst::AllesOppakken.tekst(),
                                        BuildButton::PickupAll,
                                        140.0,
                                    ));
                                });
                        });
                    panel.spawn((
                        ToolHint,
                        label("", 13.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(260.0),
                            ..default()
                        },
                    ));
                });
        });
    // The tool in the werkbalk, only where you may build.
    let toggle = crate::uikit::spawn_tool(
        &mut commands,
        bars.as_deref(),
        crate::uikit::Bar::Bottom,
        crate::uikit::slot::BOUWEN,
        crate::uikit::PixelIcon::Bouw,
        (BuildButton::Toggle, BuildTool),
    );
    commands.entity(toggle).insert(Node {
        display: Display::None,
        ..crate::uikit::tool_node(crate::uikit::Bar::Bottom)
    });
    commands.entity(toggle).with_child((
        ToggleLabel,
        label(Tekst::Bouwen.tekst(), 14.0, palette::PANEL_TEXT),
    ));
}

/// The Bouwen tool in the werkbalk.
#[derive(Component)]
struct BuildTool;

fn make_materials(mut commands: Commands, materials: Option<ResMut<Assets<ColorMaterial>>>) {
    let Some(mut materials) = materials else {
        return;
    };
    let mut see_through = |color: Color| {
        materials.add(ColorMaterial {
            color,
            alpha_mode: AlphaMode2d::Blend,
            ..default()
        })
    };
    commands.insert_resource(GhostMaterials {
        fits: see_through(Color::srgba(1.0, 1.0, 1.0, 0.6)),
        blocked: see_through(Color::srgba(1.0, 0.25, 0.2, 0.65)),
        mark: see_through(Color::WHITE),
    });
}

/// Whether the player may pick up everything here at once: the owner, or
/// where nobody owns the plek but the player may build (the Proefplek,
/// or playing without a server). The server checks it again.
fn may_pick_up_all(details: &PlekDetails, current: &CurrentRoom) -> bool {
    details.info.is_owner || (details.info.owner.is_none() && current.may_build)
}

/// Shows "Alles oppakken" to whoever may use it.
fn show_owner_row(
    details: Res<PlekDetails>,
    current: Res<CurrentRoom>,
    mut rows: Query<&mut Node, With<OwnerRow>>,
) {
    if !details.is_changed() && !current.is_changed() {
        return;
    }
    let display = if may_pick_up_all(&details, &current) {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut rows {
        node.display = display;
    }
}

/// A new plek, or rights taken away, ends building.
fn reset_on_new_room(current: Res<CurrentRoom>, mut building: ResMut<Building>) {
    let stop = current.is_changed() || (building.open && !current.may_build);
    if stop && *building != Building::default() {
        *building = Building::default();
    }
}

/// Takes back the last change that can still be taken back.
fn undo_last(
    building: &mut Building,
    spul: &RoomSpul,
    rugzak: &MyRugzak,
    details: &PlekDetails,
) -> Option<BuildRequest> {
    while let Some(undo) = building.history.pop() {
        if let Some(request) = undo_request(&undo, spul, rugzak, from_rugzak(details)) {
            building.tool = Tool::None;
            return Some(request);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&BuildButton>,
    current: Res<CurrentRoom>,
    spul: Res<RoomSpul>,
    rugzak: Res<MyRugzak>,
    details: Res<PlekDetails>,
    mut building: ResMut<Building>,
    mut requests: MessageWriter<BuildRequest>,
    mut destinations: MessageWriter<DestinationWanted>,
    mut aantrekken: MessageWriter<AantrekWens>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        if *action != BuildButton::PickupAll {
            building.confirm_all = false;
        }
        match action {
            BuildButton::Toggle => {
                building.open = !building.open && current.may_build;
                building.tool = Tool::None;
            }
            BuildButton::Pick(def) => {
                building.tool = match &building.tool {
                    Tool::Place { def: held, .. } if held == def => Tool::None,
                    _ => Tool::Place {
                        def: def.clone(),
                        rot: 0,
                    },
                };
            }
            BuildButton::Rotate => {
                if let Some(request) = building.rotate() {
                    building.remember(&request, &spul, &rugzak);
                    requests.write(request);
                }
            }
            BuildButton::Move => {
                if let Tool::Selected(id) = building.tool {
                    building.tool = Tool::Move { id, rot: 0 };
                }
            }
            BuildButton::Pickup => {
                if let Tool::Selected(id) = building.tool {
                    let request = BuildRequest::Pickup { id };
                    building.remember(&request, &spul, &rugzak);
                    requests.write(request);
                    building.tool = Tool::None;
                }
            }
            BuildButton::Undo => {
                if let Some(request) = undo_last(&mut building, &spul, &rugzak, &details) {
                    requests.write(request);
                }
            }
            BuildButton::PickupAll => {
                if building.confirm_all {
                    building.confirm_all = false;
                    building.tool = Tool::None;
                    // Too much to take back one by one.
                    building.history.clear();
                    requests.write(BuildRequest::PickupAll);
                } else {
                    building.confirm_all = true;
                }
            }
            BuildButton::Destination => {
                if let Tool::Selected(id) = building.tool {
                    destinations.write(DestinationWanted(id));
                }
            }
            BuildButton::Aantrekken => {
                if let Tool::Place { def, .. } = &building.tool
                    && let Some(id) = rugzak.first(def)
                {
                    aantrekken.write(AantrekWens(ItemId(id)));
                    building.tool = Tool::None;
                }
            }
        }
    }
}

fn build_clicks(
    mut clicks: MessageReader<BuildClicked>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    spul: Res<RoomSpul>,
    details: Res<PlekDetails>,
    rugzak: Res<MyRugzak>,
    mut building: ResMut<Building>,
    mut requests: MessageWriter<BuildRequest>,
) {
    let shift = keys.is_some_and(|k| k.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]));
    for BuildClicked(tile) in clicks.read() {
        building.confirm_all = false;
        let start = building.row_start;
        let Some(request) = building.click(*tile, &spul) else {
            continue;
        };
        let wanted = match request {
            // Shift: a whole row from the last one put down.
            BuildRequest::Place { def, pos, rot } if shift && start.is_some() => {
                let start = start.unwrap_or(pos);
                row_tiles(start, pos, &def, rot)
                    .into_iter()
                    .map(|pos| BuildRequest::Place {
                        def: def.clone(),
                        pos,
                        rot,
                    })
                    .collect()
            }
            other => vec![other],
        };
        // In a player's plek the spul comes out of the rugzak, a different
        // item for each.
        let mut owned = Vec::new();
        let mut owned_ids: Option<Vec<u64>> = None;
        for request in wanted {
            let request = match request {
                BuildRequest::Place { def, pos, rot } if from_rugzak(&details) => {
                    let ids = owned_ids.get_or_insert_with(|| rugzak.all(&def)).clone();
                    let Some(&id) = ids.get(owned.len()) else {
                        building.tool = Tool::None;
                        break;
                    };
                    owned.push(id);
                    BuildRequest::PlaceOwned { id, pos, rot }
                }
                other => other,
            };
            if let BuildRequest::Place { pos, .. } | BuildRequest::PlaceOwned { pos, .. } = request
            {
                building.row_start = Some(pos);
            }
            building.remember(&request, &spul, &rugzak);
            requests.write(request);
        }
    }
}

/// Puts down what was in hand once the rugzak has no more of it.
fn drop_used_up(rugzak: Res<MyRugzak>, details: Res<PlekDetails>, mut building: ResMut<Building>) {
    if !rugzak.is_changed() && !details.is_changed() {
        return;
    }
    if let Tool::Place { def, .. } = &building.tool
        && from_rugzak(&details)
        && rugzak.count(def) == 0
    {
        building.tool = Tool::None;
    }
}

#[allow(clippy::too_many_arguments)]
fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    ui: Option<Res<PointerOnUi>>,
    spul: Res<RoomSpul>,
    rugzak: Res<MyRugzak>,
    details: Res<PlekDetails>,
    mut building: ResMut<Building>,
    mut requests: MessageWriter<BuildRequest>,
) {
    if !building.open {
        return;
    }
    let on_ui = ui.is_some_and(|ui| ui.any);
    if mouse.just_pressed(MouseButton::Right)
        && !on_ui
        && let Some(request) = building.rotate()
    {
        building.remember(&request, &spul, &rugzak);
        requests.write(request);
    }
    let ctrl = keys.any_pressed([
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
    ]);
    if ctrl
        && keys.just_pressed(KeyCode::KeyZ)
        && let Some(request) = undo_last(&mut building, &spul, &rugzak, &details)
    {
        requests.write(request);
    }
    if keys.just_pressed(KeyCode::Escape) {
        if building.tool == Tool::None {
            building.open = false;
        } else {
            building.tool = Tool::None;
        }
    }
}

/// A selected item that someone picked up is no longer selected.
fn forget_gone_items(spul: Res<RoomSpul>, mut building: ResMut<Building>) {
    if !spul.is_changed() {
        return;
    }
    if let Tool::Selected(id) | Tool::Move { id, .. } = building.tool
        && spul.furniture.get(id).is_none()
    {
        building.tool = Tool::None;
    }
}

fn item_name(spul: &RoomSpul, id: u64) -> String {
    let name = spul
        .defs
        .get(&id)
        .and_then(|key| catalogue().get(key))
        .map_or_else(|| Tekst::Spul.tekst().to_owned(), |def| def.name.clone());
    match spul.targets.get(&id) {
        Some(room) => tekst!(GaatPlek, name, room),
        None => name,
    }
}

/// Whether item `id` is a deurmat, which can point at a plek.
fn is_doormat(spul: &RoomSpul, id: u64) -> bool {
    spul.defs
        .get(&id)
        .and_then(|key| catalogue().get(key))
        .is_some_and(|def| def.interaction == pixelplein_protocol::Interaction::Doormat)
}

/// The hint under the rugzak.
pub fn hint(tool: &Tool, spul: &RoomSpul) -> String {
    match tool {
        Tool::None => Tekst::KiesIetsRugzakKlik.tekst().to_owned(),
        Tool::Place { def, .. } => {
            let name = catalogue()
                .get(def)
                .map_or(Tekst::Het.tekst(), |d| d.name.as_str());
            tekst!(KlikVloerNeerZetten, name)
        }
        Tool::Move { id, .. } => tekst!(KlikWaarHeenMoet, name = item_name(spul, *id)),
        Tool::Selected(_) => Tekst::RechtsKlikkenDraaitOok.tekst().to_owned(),
    }
}

#[allow(clippy::type_complexity)]
fn show_panel(
    building: Res<Building>,
    current: Res<CurrentRoom>,
    details: Res<PlekDetails>,
    spul: Res<RoomSpul>,
    rugzak: Res<MyRugzak>,
    mut nodes: ParamSet<(
        Query<&mut Node, Or<(With<BuildRoot>, With<BuildTool>)>>,
        Query<&mut Node, With<BuildPanel>>,
        Query<&mut Node, With<SelectionRow>>,
        Query<&mut Node, With<DestinationRow>>,
        Query<(&mut Node, &BuildButton)>,
        Query<&mut Node, With<EmptyHint>>,
        Query<&mut Node, With<TryHint>>,
        Query<(&mut Node, &PickBadge)>,
    )>,
    mut texts: ParamSet<(
        Query<&mut Text, With<SelectionName>>,
        Query<&mut Text, With<ToolHint>>,
        Query<&mut Text, With<ToggleLabel>>,
        Query<(&mut Text, &PickLabel)>,
        Query<&mut Text, With<PanelTitle>>,
    )>,
) {
    if !building.is_changed()
        && !current.is_changed()
        && !details.is_changed()
        && !spul.is_changed()
        && !rugzak.is_changed()
    {
        return;
    }
    let owned = from_rugzak(&details);
    for (mut node, action) in &mut nodes.p4() {
        if let BuildButton::Pick(def) = action {
            // Pixelplein's own Plekken use each kind in its own colours.
            // Gratis kleding uit de Proefplek trek je niet aan.
            let free = !def.contains('#') && !is_kleding(def);
            let display = if owned && rugzak.count(def) > 0 || !owned && free {
                Display::Flex
            } else {
                Display::None
            };
            node.display = display;
        }
        if *action == BuildButton::Aantrekken {
            let kleding = matches!(&building.tool, Tool::Place { def, .. } if is_kleding(def));
            node.display = if owned && kleding {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
    for mut node in &mut nodes.p5() {
        node.display = if owned && rugzak.0.is_empty() {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut node in &mut nodes.p6() {
        node.display = if owned { Display::None } else { Display::Flex };
    }
    for mut text in &mut texts.p4() {
        let title = panel_title(owned);
        if text.0 != title {
            title.clone_into(&mut text.0);
        }
    }
    for (mut text, PickLabel(def)) in &mut texts.p3() {
        let wanted = count_text(owned, rugzak.count(def)).unwrap_or_default();
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
    for (mut node, PickBadge(def)) in &mut nodes.p7() {
        let display = if count_text(owned, rugzak.count(def)).is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = show(current.may_build);
    }
    for mut node in &mut nodes.p1() {
        node.display = show(building.open);
    }
    let selected = match building.tool {
        Tool::Selected(id) => Some(id),
        _ => None,
    };
    for mut node in &mut nodes.p2() {
        node.display = show(selected.is_some());
    }
    for mut node in &mut nodes.p3() {
        node.display = show(selected.is_some_and(|id| is_doormat(&spul, id)));
    }
    if let Some(id) = selected {
        for mut text in &mut texts.p0() {
            text.0 = item_name(&spul, id);
        }
    }
    for mut text in &mut texts.p1() {
        text.0 = if building.confirm_all {
            Tekst::AllesOppakkenZeker.tekst().to_owned()
        } else {
            hint(&building.tool, &spul)
        };
    }
    for mut text in &mut texts.p2() {
        text.0 = if building.open {
            Tekst::Klaar.tekst()
        } else {
            Tekst::Bouwen.tekst()
        }
        .to_owned();
    }
}

fn colour_buttons(
    building: Res<Building>,
    mut buttons: Query<(&BuildButton, &mut crate::uikit::On)>,
) {
    for (action, mut on) in &mut buttons {
        let active = match (action, &building.tool) {
            (BuildButton::Pick(key), Tool::Place { def, .. }) => key == def,
            (BuildButton::Move, Tool::Move { .. }) => true,
            (BuildButton::Toggle, _) => building.open,
            (BuildButton::PickupAll, _) => building.confirm_all,
            _ => false,
        };
        on.set_if_neq(crate::uikit::On(active));
    }
}

/// How far in front of everything else the copy is drawn, so it shows
/// through walls and spul.
const GHOST_LIFT: f32 = 400.0;

/// Draws the see-through copy under the pointer and marks the selected
/// item.
#[allow(clippy::too_many_arguments)]
fn draw_ghost(
    mut commands: Commands,
    building: Res<Building>,
    hovered: Res<HoveredTile>,
    spul: Res<RoomSpul>,
    current: Res<CurrentRoom>,
    ghosts: Query<Entity, With<Ghost>>,
    materials: Option<Res<GhostMaterials>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    if !building.is_changed() && !hovered.is_changed() && !spul.is_changed() {
        return;
    }
    for ghost in &ghosts {
        commands.entity(ghost).despawn();
    }
    let (Some(materials), Some(mut meshes), Some(layout)) =
        (materials, meshes, current.layout.as_ref())
    else {
        return;
    };
    if !building.open {
        return;
    }
    let marked = match building.tool {
        Tool::Selected(id) | Tool::Move { id, .. } => Some(id),
        _ => None,
    };
    if let Some(item) = marked.and_then(|id| spul.furniture.get(id)) {
        let ring = meshes.add(marker_mesh().build());
        for tile in footprint(&item.shape, item.pos, item.rot) {
            commands.spawn((
                Ghost,
                Mesh2d(ring.clone()),
                MeshMaterial2d(materials.mark.clone()),
                Transform::from_translation(tile_translation(tile, item.z, layer::MARKER)),
            ));
        }
    }
    let (key, rot, ignore) = match &building.tool {
        Tool::Place { def, rot } => (def.clone(), *rot, None),
        Tool::Move { id, rot } => match spul.defs.get(id) {
            Some(key) => (key.clone(), *rot, Some(*id)),
            None => return,
        },
        _ => return,
    };
    let (Some(def), Some(pos)) = (catalogue().get(&key), hovered.0) else {
        return;
    };
    let shape = def.shape();
    let fits = spul
        .furniture
        .can_place(layout, &shape, pos, rot, ignore, &[]);
    let z = fits.unwrap_or_else(|_| layout.height(pos).unwrap_or(0));
    let material = if fits.is_ok() {
        &materials.fits
    } else {
        &materials.blocked
    };
    let item = Item { shape, pos, rot, z };
    spawn_item(
        &mut commands,
        &mut meshes,
        material,
        def,
        &item,
        0,
        GHOST_LIFT,
        Ghost,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::ItemState;

    #[test]
    fn the_free_proefplek_spul_does_not_look_like_a_rugzak() {
        assert_eq!(panel_title(true), "Rugzak");
        assert_eq!(panel_title(false), "Proberen (gratis)");
        assert!(Tekst::ProberenGratisUitleg.tekst().contains("Markt"));
    }

    fn spul_with_table() -> RoomSpul {
        RoomSpul::from_items(&[ItemState {
            id: ItemId(7),
            def: "tafel".into(),
            pos: TilePos::new(2, 2),
            z: 0,
            rot: 0,
            ..ItemState::default()
        }])
    }

    #[test]
    fn clicks_select_place_and_move() {
        let spul = spul_with_table();
        let mut building = Building {
            open: true,
            tool: Tool::None,
            ..Building::default()
        };
        // A click on the table selects it, a click next to it lets go.
        assert_eq!(building.click(TilePos::new(3, 3), &spul), None);
        assert_eq!(building.tool, Tool::Selected(7));
        assert_eq!(building.click(TilePos::new(5, 5), &spul), None);
        assert_eq!(building.tool, Tool::None);

        // Moving: the next click says where, then it stays selected.
        building.tool = Tool::Move { id: 7, rot: 0 };
        assert_eq!(building.rotate(), None);
        assert_eq!(
            building.click(TilePos::new(5, 1), &spul),
            Some(BuildRequest::Move {
                id: 7,
                pos: TilePos::new(5, 1),
                rot: 2
            })
        );
        assert_eq!(building.tool, Tool::Selected(7));
        assert_eq!(building.rotate(), Some(BuildRequest::Rotate { id: 7 }));

        // Placing keeps the item in hand for the next one.
        building.tool = Tool::Place {
            def: "stoel".into(),
            rot: 6,
        };
        assert_eq!(building.rotate(), None);
        assert_eq!(
            building.click(TilePos::new(1, 1), &spul),
            Some(BuildRequest::Place {
                def: "stoel".into(),
                pos: TilePos::new(1, 1),
                rot: 0
            })
        );
        assert!(matches!(building.tool, Tool::Place { rot: 0, .. }));
    }

    #[test]
    fn hints_read_well() {
        let spul = spul_with_table();
        for tool in [
            Tool::None,
            Tool::Place {
                def: "lamp".into(),
                rot: 0,
            },
            Tool::Move { id: 7, rot: 0 },
            Tool::Selected(7),
        ] {
            let text = hint(&tool, &spul);
            assert!(text.is_ascii(), "{text}");
            assert!(text.len() < 90, "{text}");
        }
        assert!(hint(&Tool::Move { id: 7, rot: 0 }, &spul).contains("Tafel"));
    }

    #[test]
    fn a_row_goes_straight_one_next_to_the_other() {
        let start = TilePos::new(1, 1);
        // Mostly along x: a row of chairs, the shorter way is ignored.
        assert_eq!(
            row_tiles(start, TilePos::new(4, 2), "stoel", 0),
            [TilePos::new(2, 1), TilePos::new(3, 1), TilePos::new(4, 1)]
        );
        // Back along y.
        assert_eq!(
            row_tiles(TilePos::new(3, 5), TilePos::new(3, 2), "stoel", 0),
            [TilePos::new(3, 4), TilePos::new(3, 3), TilePos::new(3, 2)]
        );
        // A bank is two wide, turned it is two long.
        assert_eq!(
            row_tiles(start, TilePos::new(6, 1), "bank", 0),
            [TilePos::new(3, 1), TilePos::new(5, 1)]
        );
        assert_eq!(
            row_tiles(start, TilePos::new(1, 5), "bank", 2),
            [TilePos::new(1, 3), TilePos::new(1, 5)]
        );
        // Never more than the server allows at once, nothing on the spot.
        assert_eq!(
            row_tiles(start, TilePos::new(30, 1), "stoel", 0).len(),
            MAX_ROW
        );
        assert!(row_tiles(start, start, "stoel", 0).is_empty());
    }

    #[test]
    fn changes_can_be_taken_back() {
        let spul = spul_with_table();
        let rugzak = MyRugzak::default();
        let mut building = Building::default();

        // Moving the table: undo moves it back.
        building.remember(
            &BuildRequest::Move {
                id: 7,
                pos: TilePos::new(5, 5),
                rot: 2,
            },
            &spul,
            &rugzak,
        );
        assert_eq!(
            building.history.last(),
            Some(&Undo::Move {
                id: 7,
                pos: TilePos::new(2, 2),
                rot: 0
            })
        );
        // Picking it up: undo puts a table there again.
        let undo = undo_for(&BuildRequest::Pickup { id: 7 }, &spul, &rugzak).expect("undo");
        assert_eq!(
            undo_request(&undo, &RoomSpul::default(), &rugzak, false),
            Some(BuildRequest::Place {
                def: "tafel".into(),
                pos: TilePos::new(2, 2),
                rot: 0
            })
        );
        // In a player's plek it comes out of the rugzak, if it is there.
        assert_eq!(undo_request(&undo, &spul, &rugzak, true), None);
        let rugzak = MyRugzak(vec![pixelplein_protocol::RugzakItem {
            id: ItemId(40),
            def: "tafel".into(),
        }]);
        assert_eq!(
            undo_request(&undo, &spul, &rugzak, true),
            Some(BuildRequest::PlaceOwned {
                id: 40,
                pos: TilePos::new(2, 2),
                rot: 0
            })
        );
        // Putting something down: undo picks up what stands there now.
        let undo = undo_for(
            &BuildRequest::Place {
                def: "tafel".into(),
                pos: TilePos::new(2, 2),
                rot: 0,
            },
            &RoomSpul::default(),
            &rugzak,
        )
        .expect("undo");
        assert_eq!(
            undo_request(&undo, &spul, &rugzak, false),
            Some(BuildRequest::Pickup { id: 7 })
        );
        // Refused by the server: nothing there, nothing to undo.
        assert_eq!(
            undo_request(&undo, &RoomSpul::default(), &rugzak, false),
            None
        );
        // Using spul is not building.
        assert_eq!(undo_for(&BuildRequest::Use { id: 7 }, &spul, &rugzak), None);
    }

    #[test]
    fn undo_skips_what_cannot_be_undone() {
        let spul = spul_with_table();
        let rugzak = MyRugzak::default();
        let details = PlekDetails::default();
        let mut building = Building {
            history: vec![
                Undo::Move {
                    id: 7,
                    pos: TilePos::new(1, 1),
                    rot: 0,
                },
                // An item that is gone already.
                Undo::Move {
                    id: 99,
                    pos: TilePos::new(1, 1),
                    rot: 0,
                },
            ],
            ..Building::default()
        };
        assert_eq!(
            undo_last(&mut building, &spul, &rugzak, &details),
            Some(BuildRequest::Move {
                id: 7,
                pos: TilePos::new(1, 1),
                rot: 0
            })
        );
        assert!(building.history.is_empty());
        assert_eq!(undo_last(&mut building, &spul, &rugzak, &details), None);
    }
}
