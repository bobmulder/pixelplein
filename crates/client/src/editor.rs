//! The look editor (design M6) and the actions menu. A button
//! "Uiterlijk" at the bottom left opens a window to change how your
//! avatar looks. On the left of the window the avatar stands big on a
//! floor tile, as it will look; two buttons turn it round and "Verras me"
//! picks a whole new look. On the right three tabs hold every choice
//! ([`crate::keuzes`]): **Lijf** (skin, hairstyle, hair colour, eyes),
//! **Kleding** (shirt, jacket, trousers or dress, shoes, from your
//! kledingkast) and **Extra** (hats and accessories). Colours are dots,
//! everything else is a small picture of the avatar itself with that
//! choice. Clothing you buy in the Markt shows up here by itself. On a
//! phone the tabs go under the preview, so the window stays narrow.
//!
//! The button "Acties" next to it opens a panel with every gesture:
//! waving, dancing, sitting, jumping, clapping, pointing, the faces and
//! sleeping. The chat knows them too, as `/zwaai` and so on
//! ([`crate::chat::gesture_command`]).
//!
//! A change shows on the player's own avatar at once. The new look goes to
//! the server ([`LookChosen`]) a moment after the last click, so clicking
//! through the colours sends one message, not ten. In the browser the look
//! is also saved, so it is still there next time.

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, GestureKind};

use crate::keuzes::{self, Beeld, Keuze, Rij, Tab};
use crate::kleding::MijnKleding;
use crate::mobiel::Compact;
use crate::palette;
use crate::portret::{self, Crop, TURNS};
use crate::room::{self, CurrentRoom, GestureChosen, LookChosen, MyLook};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use crate::uikit::{self, Accent, Corners, Look, On, PixelIcon, Tip};
use pixelplein_tekst::Tekst;

/// Seconds without clicks before a new look is sent.
pub const SEND_DELAY: f32 = 0.35;

/// What a button in the editor does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorButton {
    /// Opens and closes the look editor.
    Toggle,
    /// Opens and closes the actions menu.
    Actions,
    /// Shows one tab of choices.
    Tab(Tab),
    /// One choice.
    Choose(Keuze),
    /// Turns the preview a step: -1 or 1.
    Turn(i8),
    /// A whole new look at random.
    Surprise,
    Gesture(GestureKind),
}

/// The look editor window.
#[derive(Component)]
struct EditorPanel;

/// The actions menu.
#[derive(Component)]
struct ActionsPanel;

/// The label of `kind` on its button in the actions menu.
pub fn gesture_label(kind: GestureKind) -> &'static str {
    match kind {
        GestureKind::Wave => Tekst::Zwaai,
        GestureKind::Dance => Tekst::Dans,
        GestureKind::Sit => Tekst::Zit,
        GestureKind::Jump => Tekst::Spring,
        GestureKind::Clap => Tekst::Klap,
        GestureKind::Point => Tekst::Wijs,
        GestureKind::Laugh => Tekst::Lach,
        GestureKind::Wink => Tekst::Knipoog,
        GestureKind::Surprised => Tekst::Verbaasd,
        GestureKind::Sad => Tekst::Verdrietig,
        GestureKind::Angry => Tekst::Boos,
        GestureKind::Sleep => Tekst::Slaap,
        GestureKind::Throw => Tekst::Gooi,
        GestureKind::Punch => Tekst::Stoot,
    }
    .tekst()
}

/// Buttons in one row of the actions menu.
const ACTION_COLUMNS: usize = 3;
/// Width of a button in the actions menu.
const ACTION_WIDTH: f32 = 92.0;

/// Screen pixels per picture pixel of the preview, on a wide screen and on
/// a phone.
const PREVIEW_SCALE: f32 = 3.0;
const PREVIEW_SCALE_COMPACT: f32 = 2.0;
/// Room around the preview on its floor-coloured square.
const PREVIEW_PAD: f32 = 8.0;
/// Width of the column with the choices on a wide screen: ten colour dots.
const CHOICES_WIDTH: f32 = 424.0;
/// Height of the rows under the tabs on a wide screen; more scrolls.
const ROWS_HEIGHT: f32 = 420.0;
/// A colour dot.
const DOT: f32 = 34.0;
/// Room between dots and between pictures.
const GAP: f32 = 6.0;

/// The big picture of the avatar.
#[derive(Component)]
struct Preview;

/// The colour inside a dot; its corners follow [`Corners`].
#[derive(Component)]
struct DotColour;

/// The preview and the choices: side by side on a wide screen, the
/// choices under the preview on a phone.
#[derive(Component)]
struct EditorBody;

/// The column with the tabs and the choices.
#[derive(Component)]
struct ChoicesColumn;

/// The rows of the open tab; they are built again when they change.
#[derive(Component)]
struct TabRows;

/// Room the window leaves free beside it on a phone.
const SCREEN_MARGIN: f32 = 16.0;

/// The pictures, made once and painted again when the look changes.
#[derive(Resource, Default)]
struct Pictures {
    preview: Handle<Image>,
    /// The example pictures on the buttons of the open tab.
    examples: Vec<(Keuze, Crop, Handle<Image>)>,
    /// Which of [`TURNS`] the preview looks.
    turn: usize,
    /// The look the pictures show, or `None` to paint them again.
    painted: Option<(Appearance, usize)>,
}

/// The open tab, and the rows its buttons were built from.
#[derive(Resource)]
struct Tabs {
    open: Tab,
    built: Option<(Tab, Vec<Rij>)>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            open: Tab::Lijf,
            built: None,
        }
    }
}

/// A look waiting to be sent, with the time since the last change.
#[derive(Resource, Default)]
struct PendingLook(Option<f32>);

/// The editor panel and its button.
pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.init_resource::<PendingLook>()
            .init_resource::<Pictures>()
            .init_resource::<Tabs>()
            .init_resource::<Compact>()
            .add_systems(Startup, spawn_editor)
            .add_systems(
                Update,
                (
                    press_buttons,
                    colour_tools,
                    send_when_settled,
                    build_rows,
                    mark_choices,
                    paint_pictures,
                    fit_to_screen,
                    round_dots,
                )
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            );
    }
}

fn button(label: &str, action: EditorButton, width: f32) -> impl Bundle {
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
        Look::Button,
        children![(
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(palette::PANEL_TEXT),
        )],
    )
}

/// A button with only an icon; `tip` says what it does.
fn icon_button(icon: PixelIcon, action: EditorButton, tip: &str) -> impl Bundle {
    (
        ClickButton,
        action,
        Look::Button,
        Tip(tip.to_owned()),
        Node {
            width: Val::Px(uikit::BUTTON_HEIGHT + 4.0),
            ..uikit::button_node(None)
        },
        children![uikit::icon_node(icon, 2.0)],
    )
}

/// An empty picture of `size`, to paint into later.
fn blank(size: UVec2) -> Image {
    crate::icoon::pixel_image(size, vec![0; (size.x * size.y * 4) as usize])
}

/// The node that shows a picture at `scale` screen pixels per pixel.
fn picture_node(size: UVec2, scale: f32) -> Node {
    Node {
        width: Val::Px(size.x as f32 * scale),
        height: Val::Px(size.y as f32 * scale),
        flex_shrink: 0.0,
        ..default()
    }
}

/// One row: its heading and a button for every choice.
fn spawn_row(
    column: &mut ChildSpawnerCommands,
    rij: &Rij,
    pictures: &mut Pictures,
    images: &mut Option<ResMut<Assets<Image>>>,
) {
    column.spawn(uikit::bold(rij.kop, 13.0, uikit::MUTED));
    column
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(GAP),
            row_gap: Val::Px(GAP),
            margin: UiRect::bottom(Val::Px(6.0)),
            ..default()
        })
        .with_children(|row| {
            for (keuze, beeld) in &rij.keuzes {
                let action = EditorButton::Choose(*keuze);
                let tip = Tip(keuzes::naam(*keuze));
                match *beeld {
                    Beeld::Rondje(colour) => {
                        row.spawn((
                            ClickButton,
                            action,
                            tip,
                            Look::Tile,
                            Node {
                                width: Val::Px(DOT),
                                // The shadow side of the tile is under the dot.
                                height: Val::Px(DOT + 5.0),
                                padding: UiRect::all(Val::Px(3.0)),
                                ..default()
                            },
                            children![(
                                DotColour,
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    border_radius: BorderRadius::all(Val::Px(99.0)),
                                    ..default()
                                },
                                BackgroundColor(colour),
                            )],
                        ));
                    }
                    Beeld::Plaatje(crop) => {
                        let size = crop.size();
                        let mut picture =
                            row.spawn((ClickButton, action, tip, Look::Tile, Node::default()));
                        picture.with_children(|tile| {
                            let mut inner = tile.spawn((Look::Picture, picture_node(size, 1.0)));
                            if let Some(images) = images.as_mut() {
                                let handle = images.add(blank(size));
                                pictures.examples.push((*keuze, crop, handle.clone()));
                                inner.insert(ImageNode::new(handle));
                            }
                        });
                    }
                }
            }
        });
}

fn spawn_editor(
    mut commands: Commands,
    bars: Option<Res<uikit::Toolbars>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut pictures: ResMut<Pictures>,
) {
    use crate::uikit::{Bar, slot, spawn_tool};
    for (action, icon, place, label) in [
        (
            EditorButton::Toggle,
            PixelIcon::Uiterlijk,
            slot::UITERLIJK,
            Tekst::Uiterlijk.tekst(),
        ),
        (
            EditorButton::Actions,
            PixelIcon::Ster,
            slot::ACTIES,
            Tekst::Acties.tekst(),
        ),
    ] {
        let tool = spawn_tool(
            &mut commands,
            bars.as_deref(),
            Bar::Bottom,
            place,
            icon,
            action,
        );
        commands.entity(tool).with_child((
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(palette::PANEL_TEXT),
        ));
    }
    let stage = Crop::Stage.size();
    // The editor and the actions menu, just above the werkbalk.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                bottom: Val::Px(uikit::ABOVE_TOOLBAR),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: Val::Px(8.0),
                ..default()
            },
            // On a phone the window is as wide as the screen, in the middle.
            crate::mobiel::Verschuif {
                left: Some(Val::Px(SCREEN_MARGIN / 2.0)),
                ..default()
            },
        ))
        .with_children(|column| {
            column
                .spawn((
                    EditorPanel,
                    uikit::panel(Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        padding: UiRect::all(Val::Px(uikit::WINDOW_PADDING)),
                        ..default()
                    }),
                ))
                .with_children(|window| {
                    uikit::spawn_title_bar(
                        window,
                        Accent::Pink,
                        Some(PixelIcon::Uiterlijk),
                        Tekst::Uiterlijk.tekst(),
                        |right| {
                            right.spawn((EditorButton::Toggle, uikit::close_button()));
                        },
                    );
                    window
                        .spawn((
                            EditorBody,
                            Node {
                                column_gap: Val::Px(12.0),
                                row_gap: Val::Px(12.0),
                                margin: UiRect::top(Val::Px(6.0)),
                                ..default()
                            },
                        ))
                        .with_children(|body| {
                            // The preview and the buttons under it.
                            body.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(12.0),
                                align_items: AlignItems::Stretch,
                                flex_shrink: 0.0,
                                ..default()
                            })
                            .with_children(|left| {
                                left.spawn((
                                    Look::Picture,
                                    Node {
                                        padding: UiRect::all(Val::Px(PREVIEW_PAD)),
                                        justify_content: JustifyContent::Center,
                                        ..default()
                                    },
                                ))
                                .with_children(|square| {
                                    let mut preview =
                                        square.spawn((Preview, picture_node(stage, PREVIEW_SCALE)));
                                    if let Some(images) = images.as_mut() {
                                        pictures.preview = images.add(blank(stage));
                                        preview.insert(ImageNode::new(pictures.preview.clone()));
                                    }
                                });
                                left.spawn(Node {
                                    column_gap: Val::Px(8.0),
                                    justify_content: JustifyContent::SpaceBetween,
                                    ..default()
                                })
                                .with_children(|buttons| {
                                    buttons.spawn(icon_button(
                                        PixelIcon::DraaiLinks,
                                        EditorButton::Turn(-1),
                                        Tekst::DraaiLinks.tekst(),
                                    ));
                                    buttons.spawn((
                                        ClickButton,
                                        EditorButton::Surprise,
                                        Look::Button,
                                        Tip(Tekst::VerrasMeTip.tekst().to_owned()),
                                        Node {
                                            flex_grow: 1.0,
                                            ..uikit::button_node(None)
                                        },
                                        children![
                                            uikit::icon_node(PixelIcon::Dobbel, 2.0),
                                            uikit::label(Tekst::VerrasMe.tekst()),
                                        ],
                                    ));
                                    buttons.spawn(icon_button(
                                        PixelIcon::DraaiRechts,
                                        EditorButton::Turn(1),
                                        Tekst::DraaiRechts.tekst(),
                                    ));
                                });
                            });
                            body.spawn((
                                ChoicesColumn,
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(8.0),
                                    width: Val::Px(CHOICES_WIDTH),
                                    flex_shrink: 1.0,
                                    ..default()
                                },
                            ))
                            .with_children(|choices| {
                                choices
                                    .spawn(Node {
                                        column_gap: Val::Px(4.0),
                                        ..default()
                                    })
                                    .with_children(|tabs| {
                                        for tab in Tab::ALL {
                                            tabs.spawn((
                                                uikit::tab(tab.naam()),
                                                EditorButton::Tab(tab),
                                            ));
                                        }
                                    });
                                choices.spawn((
                                    TabRows,
                                    Node {
                                        flex_direction: FlexDirection::Column,
                                        row_gap: Val::Px(6.0),
                                        height: Val::Px(ROWS_HEIGHT),
                                        overflow: Overflow::scroll_y(),
                                        ..default()
                                    },
                                ));
                            });
                        });
                });
            column
                .spawn((
                    ActionsPanel,
                    Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    let gap = 6.0;
                    let width = ACTION_COLUMNS as f32 * (ACTION_WIDTH + gap) - gap;
                    panel
                        .spawn(Node {
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(gap),
                            row_gap: Val::Px(gap),
                            width: Val::Px(width),
                            ..default()
                        })
                        .with_children(|grid| {
                            for kind in GestureKind::ALL {
                                grid.spawn(button(
                                    gesture_label(kind),
                                    EditorButton::Gesture(kind),
                                    ACTION_WIDTH,
                                ));
                            }
                        });
                    panel.spawn((
                        Text::new(Tekst::ActiesHint.tekst()),
                        TextFont::from_font_size(12.0),
                        TextColor(palette::PANEL_HINT),
                        Node {
                            width: Val::Px(width),
                            ..default()
                        },
                    ));
                });
        });
}

/// The look editor and the actions menu, and which of the two each is.
type Panels<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, Has<ActionsPanel>),
    Or<(With<EditorPanel>, With<ActionsPanel>)>,
>;

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&EditorButton>,
    mut panels: Panels,
    mut look: ResMut<MyLook>,
    mut pending: ResMut<PendingLook>,
    mut pictures: ResMut<Pictures>,
    mut tabs: ResMut<Tabs>,
    kast: Option<Res<MijnKleding>>,
    current: Res<CurrentRoom>,
    mut gestures: MessageWriter<GestureChosen>,
) {
    let leeg = MijnKleding::default();
    let kast = kast.as_deref().unwrap_or(&leeg);
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        match *action {
            EditorButton::Toggle | EditorButton::Actions => {
                // One of the two panels at a time.
                let actions = *action == EditorButton::Actions;
                for (mut node, is_actions) in &mut panels {
                    node.display = if is_actions == actions && node.display == Display::None {
                        Display::Flex
                    } else {
                        Display::None
                    };
                }
            }
            EditorButton::Tab(tab) => tabs.open = tab,
            EditorButton::Choose(keuze) => {
                let next = keuzes::kies(look.0, keuze, kast);
                if next != look.0 {
                    look.0 = next;
                    pending.0 = Some(0.0);
                }
            }
            EditorButton::Turn(delta) => {
                let len = TURNS.len() as i64;
                pictures.turn = (pictures.turn as i64 + i64::from(delta)).rem_euclid(len) as usize;
            }
            EditorButton::Surprise => {
                look.0 = keuzes::verras(look.0, kast, crate::random_below);
                pending.0 = Some(0.0);
            }
            EditorButton::Gesture(kind) => {
                if current.own.is_some() {
                    gestures.write(GestureChosen(kind));
                }
            }
        }
    }
}

/// The tool of the open panel lights up.
#[allow(clippy::type_complexity)]
fn colour_tools(
    panels: Query<(&Node, Has<ActionsPanel>), Or<(With<EditorPanel>, With<ActionsPanel>)>>,
    mut tools: Query<(&EditorButton, &mut On)>,
) {
    let open = |actions: bool| {
        panels
            .iter()
            .any(|(node, is_actions)| is_actions == actions && node.display != Display::None)
    };
    for (action, mut on) in &mut tools {
        let active = match action {
            EditorButton::Toggle => open(false),
            EditorButton::Actions => open(true),
            _ => continue,
        };
        on.set_if_neq(On(active));
    }
}

fn send_when_settled(
    time: Res<Time>,
    look: Res<MyLook>,
    mut pending: ResMut<PendingLook>,
    mut chosen: MessageWriter<LookChosen>,
) {
    let Some(idle) = pending.0.as_mut() else {
        return;
    };
    *idle += time.delta_secs();
    if *idle >= SEND_DELAY {
        pending.0 = None;
        chosen.write(LookChosen(look.0));
        crate::storage::save_look(&look.0);
    }
}

/// Builds the buttons of the open tab again when its rows change: another
/// tab, new clothes in the kledingkast, or a piece with more colours on.
fn build_rows(
    mut commands: Commands,
    look: Res<MyLook>,
    kast: Option<Res<MijnKleding>>,
    mut tabs: ResMut<Tabs>,
    mut pictures: ResMut<Pictures>,
    mut images: Option<ResMut<Assets<Image>>>,
    container: Query<Entity, With<TabRows>>,
) {
    let Ok(container) = container.single() else {
        return;
    };
    let leeg = MijnKleding::default();
    let kast = kast.as_deref().unwrap_or(&leeg);
    let open = tabs.open;
    let rijen = keuzes::rijen(open, &look.0, kast);
    if tabs
        .built
        .as_ref()
        .is_some_and(|(tab, built)| *tab == open && *built == rijen)
    {
        return;
    }
    // The old example pictures go.
    for (_, _, handle) in pictures.examples.drain(..) {
        if let Some(images) = images.as_mut() {
            images.remove(&handle);
        }
    }
    pictures.painted = None;
    let mut entity = commands.entity(container);
    entity.despawn_related::<Children>();
    entity.with_children(|column| {
        for rij in &rijen {
            spawn_row(column, rij, &mut pictures, &mut images);
        }
        if open != Tab::Lijf {
            column.spawn((
                Text::new(Tekst::MeerKledingInMarkt.tekst()),
                TextFont::from_font_size(12.0),
                TextColor(palette::PANEL_HINT),
            ));
        }
    });
    tabs.built = Some((open, rijen));
}

/// The open tab and the choices of the current look are lit.
fn mark_choices(look: Res<MyLook>, tabs: Res<Tabs>, mut choices: Query<(&EditorButton, &mut On)>) {
    for (action, mut on) in &mut choices {
        match *action {
            EditorButton::Choose(keuze) => on.set_if_neq(On(keuzes::gekozen(&look.0, keuze))),
            EditorButton::Tab(tab) => on.set_if_neq(On(tab == tabs.open)),
            _ => false,
        };
    }
}

/// Paints the preview and the examples again when the look or the turn
/// changed, while the window is open.
fn paint_pictures(
    look: Res<MyLook>,
    kast: Option<Res<MijnKleding>>,
    mut pictures: ResMut<Pictures>,
    images: Option<ResMut<Assets<Image>>>,
    panel: Query<&Node, With<EditorPanel>>,
) {
    let Some(mut images) = images else {
        return;
    };
    if panel.iter().all(|node| node.display == Display::None) {
        return;
    }
    let want = (look.0, pictures.turn);
    let before = pictures.painted;
    if before == Some(want) {
        return;
    }
    let facing = TURNS[pictures.turn];
    if let Some(mut image) = images.get_mut(&pictures.preview) {
        image.data = Some(portret::paint_look(&look.0, facing, Crop::Stage));
    }
    // A turn alone leaves the examples as they are.
    if before.is_none_or(|(old, _)| old != look.0) {
        let leeg = MijnKleding::default();
        let kast = kast.as_deref().unwrap_or(&leeg);
        for (keuze, crop, handle) in &pictures.examples {
            let mut example = keuzes::kies(look.0, *keuze, kast);
            // A hairstyle shows best without a hat.
            if matches!(keuze, Keuze::Kapsel(_)) {
                example.hat = pixelplein_protocol::Hat::None;
                example.kleding.hoofd = None;
            }
            if let Some(mut image) = images.get_mut(handle) {
                image.data = Some(portret::paint_look(&example, TURNS[0], *crop));
            }
        }
    }
    pictures.painted = Some(want);
}

/// On a phone the preview is smaller, the choices go under it and the
/// window is as wide as the screen, so it fits a narrow screen.
#[allow(clippy::type_complexity)]
fn fit_to_screen(
    compact: Res<Compact>,
    screens: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<Preview>>,
        Query<&mut Node, With<ChoicesColumn>>,
        Query<&mut Node, With<EditorPanel>>,
        Query<&mut Node, With<EditorBody>>,
        Query<&mut Node, With<TabRows>>,
    )>,
    mut placed: Local<Option<bool>>,
) {
    let small = compact.0;
    // As wide as the screen allows on a phone; on a wide screen it fits.
    let max_width = match screens.single() {
        Ok(screen) if small => Val::Px((screen.width() - SCREEN_MARGIN).max(0.0)),
        _ => Val::Auto,
    };
    for mut node in &mut nodes.p2() {
        if node.max_width != max_width {
            node.max_width = max_width;
        }
    }
    if *placed == Some(small) {
        return;
    }
    *placed = Some(small);
    let scale = if small {
        PREVIEW_SCALE_COMPACT
    } else {
        PREVIEW_SCALE
    };
    let stage = Crop::Stage.size();
    for mut node in &mut nodes.p0() {
        node.width = Val::Px(stage.x as f32 * scale);
        node.height = Val::Px(stage.y as f32 * scale);
    }
    for mut node in &mut nodes.p1() {
        node.width = if small {
            Val::Auto
        } else {
            Val::Px(CHOICES_WIDTH)
        };
        node.min_width = Val::Px(0.0);
    }
    for mut node in &mut nodes.p3() {
        node.flex_direction = if small {
            FlexDirection::Column
        } else {
            FlexDirection::Row
        };
    }
    // On a phone the whole window scrolls when it is too high.
    for mut node in &mut nodes.p4() {
        node.height = if small {
            Val::Auto
        } else {
            Val::Px(ROWS_HEIGHT)
        };
    }
}

/// Colour dots are round or square, as the windows are.
fn round_dots(corners: Option<Res<Corners>>, mut dots: Query<(&mut Node, Ref<DotColour>)>) {
    let changed = corners.as_ref().is_some_and(|c| c.is_changed());
    let round = corners.is_none_or(|c| c.round);
    for (mut node, dot) in &mut dots {
        if changed || dot.is_added() {
            node.border_radius = BorderRadius::all(Val::Px(if round { 99.0 } else { 3.0 }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::Hat;

    #[test]
    fn every_gesture_has_a_button() {
        let labels: std::collections::HashSet<_> =
            GestureKind::ALL.iter().map(|&k| gesture_label(k)).collect();
        assert_eq!(labels.len(), GestureKind::ALL.len());
        for label in labels {
            assert!(label.is_ascii(), "{label} needs a character the font lacks");
        }
    }

    fn editor_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MijnKleding>()
            .add_plugins(EditorPlugin);
        app.update();
        app
    }

    fn press(app: &mut App, action: EditorButton) {
        let mut buttons = app.world_mut().query::<(Entity, &EditorButton)>();
        let button = buttons
            .iter(app.world())
            .find(|(_, a)| **a == action)
            .map(|(e, _)| e)
            .unwrap_or_else(|| panic!("the button {action:?} exists"));
        app.world_mut().write_message(ButtonClicked(button));
        app.update();
    }

    fn has_button(app: &mut App, action: EditorButton) -> bool {
        let mut buttons = app.world_mut().query::<&EditorButton>();
        buttons.iter(app.world()).any(|a| *a == action)
    }

    fn preview_bytes(app: &App) -> Vec<u8> {
        let pictures = app.world().resource::<Pictures>();
        let images = app.world().resource::<Assets<Image>>();
        let image = images.get(&pictures.preview).expect("the preview image");
        image.data.clone().unwrap_or_default()
    }

    #[test]
    fn a_click_on_a_picture_chooses_it_and_the_preview_follows() {
        let mut app = editor_app();
        app.world_mut().resource_mut::<MyLook>().0 = Appearance::default();
        press(&mut app, EditorButton::Toggle);
        let plain = preview_bytes(&app);
        assert!(plain.iter().any(|b| *b != 0), "the preview is painted");

        // Hats are on the tab Extra.
        assert!(!has_button(
            &mut app,
            EditorButton::Choose(Keuze::Hoed(Hat::Crown))
        ));
        press(&mut app, EditorButton::Tab(Tab::Extra));
        press(&mut app, EditorButton::Choose(Keuze::Hoed(Hat::Crown)));
        assert_eq!(app.world().resource::<MyLook>().0.hat, Hat::Crown);
        assert_ne!(preview_bytes(&app), plain);
        // The crown and the tab are lit, the other hats and tabs are not.
        let mut choices = app.world_mut().query::<(&EditorButton, &On)>();
        for (action, on) in choices.iter(app.world()) {
            match *action {
                EditorButton::Choose(Keuze::Hoed(hat)) => {
                    assert_eq!(on.0, hat == Hat::Crown, "{hat:?}");
                }
                EditorButton::Tab(tab) => assert_eq!(on.0, tab == Tab::Extra, "{tab:?}"),
                _ => {}
            }
        }

        // Turning shows another side of the same look.
        let front = preview_bytes(&app);
        press(&mut app, EditorButton::Turn(1));
        assert_ne!(preview_bytes(&app), front);
        assert_eq!(app.world().resource::<MyLook>().0.hat, Hat::Crown);

        let before = app.world().resource::<MyLook>().0;
        press(&mut app, EditorButton::Surprise);
        let after = app.world().resource::<MyLook>().0;
        assert_ne!(after, before);
        assert!(after.is_valid());
    }

    #[test]
    fn hair_stays_when_the_clothes_change_and_new_clothes_show_up() {
        use pixelplein_protocol::kleding::{Stuk, Vak, kleding};
        let mut app = editor_app();
        app.world_mut().resource_mut::<MyLook>().0 = Appearance::default();
        press(&mut app, EditorButton::Toggle);
        press(&mut app, EditorButton::Choose(Keuze::Kapsel(4)));
        press(&mut app, EditorButton::Choose(Keuze::Haarkleur(6)));
        let haar = app.world().resource::<MyLook>().0.haar;
        press(&mut app, EditorButton::Tab(Tab::Kleding));
        press(&mut app, EditorButton::Choose(Keuze::Kleur(7)));
        press(&mut app, EditorButton::Tab(Tab::Lijf));
        press(&mut app, EditorButton::Choose(Keuze::Huid(2)));
        assert_eq!(app.world().resource::<MyLook>().0.haar, haar);

        // A bought jacket appears on the tab Kleding by itself.
        let jas = kleding()
            .iter()
            .find(|k| k.vak() == Vak::Jas && !k.is_gratis())
            .expect("a jacket for sale");
        let keuze = EditorButton::Choose(Keuze::Stuk(Vak::Jas, Some(jas.id)));
        press(&mut app, EditorButton::Tab(Tab::Kleding));
        assert!(!has_button(&mut app, keuze));
        app.world_mut().resource_mut::<MijnKleding>().0.push(Stuk {
            id: jas.id,
            kleur: 0,
        });
        app.update();
        press(&mut app, keuze);
        assert_eq!(
            app.world().resource::<MyLook>().0.kleding.jas.map(|s| s.id),
            Some(jas.id)
        );
    }

    #[test]
    fn on_a_phone_the_choices_go_under_the_preview() {
        let mut app = editor_app();
        let direction = |app: &mut App| {
            let mut body = app.world_mut().query_filtered::<&Node, With<EditorBody>>();
            body.single(app.world()).expect("one body").flex_direction
        };
        assert_eq!(direction(&mut app), FlexDirection::Row);
        app.world_mut().resource_mut::<Compact>().0 = true;
        app.update();
        assert_eq!(direction(&mut app), FlexDirection::Column);
        app.world_mut().resource_mut::<Compact>().0 = false;
        app.update();
        assert_eq!(direction(&mut app), FlexDirection::Row);
    }
}
