//! The look editor (design M6) and the actions menu. A button
//! "Uiterlijk" at the bottom left opens a window to change skin, body
//! colour, pattern, hat and eyes. On the left of the window the avatar
//! stands big on a floor tile, as it will look; two buttons turn it round
//! and "Verras me" picks a whole new look. On the right every choice is
//! there to click: colour dots for skin and clothes, and small pictures of
//! the avatar itself for each pattern, hat and pair of eyes. On a phone
//! the pictures move under the preview, so the window stays narrow. The button "Acties" next to it opens a
//! panel with every gesture: waving, dancing, sitting, jumping, clapping,
//! pointing, the faces and sleeping. The chat knows them too, as `/zwaai`
//! and so on ([`crate::chat::gesture_command`]).
//!
//! A change shows on the player's own avatar at once. The new look goes to
//! the server ([`LookChosen`]) a moment after the last click, so clicking
//! through the colours sends one message, not ten. In the browser the look
//! is also saved, so it is still there next time.

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, BODY_COLOURS, Eyes, GestureKind, Hat, Pattern, SKIN_TONES};

use crate::mobiel::Compact;
use crate::palette;
use crate::portret::{self, Crop, TURNS};
use crate::room::{self, CurrentRoom, GestureChosen, LookChosen, MyLook};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use crate::uikit::{self, Accent, Corners, Look, On, PixelIcon, Tip};
use pixelplein_tekst::{Tekst, tekst};

/// Seconds without clicks before a new look is sent.
pub const SEND_DELAY: f32 = 0.35;

/// One property of the look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Skin,
    Body,
    Pattern,
    Hat,
    Eyes,
}

impl Field {
    pub const ALL: [Self; 5] = [Self::Skin, Self::Body, Self::Pattern, Self::Hat, Self::Eyes];

    /// The label in the editor.
    pub fn label(self) -> &'static str {
        match self {
            Self::Skin => Tekst::Huid.tekst(),
            Self::Body => Tekst::Kleding.tekst(),
            Self::Pattern => Tekst::Patroon.tekst(),
            Self::Hat => Tekst::Hoofd.tekst(),
            Self::Eyes => Tekst::Ogen.tekst(),
        }
    }

    /// How many choices there are.
    pub fn count(self) -> usize {
        match self {
            Self::Skin => usize::from(SKIN_TONES),
            Self::Body => usize::from(BODY_COLOURS),
            Self::Pattern => Pattern::ALL.len(),
            Self::Hat => Hat::ALL.len(),
            Self::Eyes => Eyes::ALL.len(),
        }
    }

    /// Which picture shows a choice, or `None` for a colour dot.
    pub fn crop(self) -> Option<Crop> {
        match self {
            Self::Skin | Self::Body => None,
            Self::Pattern => Some(Crop::Body),
            Self::Hat | Self::Eyes => Some(Crop::Head),
        }
    }
}

/// Which choice of `field` `appearance` has, counted from 0.
pub fn chosen(appearance: &Appearance, field: Field) -> usize {
    match field {
        Field::Skin => usize::from(appearance.skin),
        Field::Body => usize::from(appearance.body),
        Field::Pattern => Pattern::ALL
            .iter()
            .position(|p| *p == appearance.pattern)
            .unwrap_or(0),
        Field::Hat => Hat::ALL
            .iter()
            .position(|h| *h == appearance.hat)
            .unwrap_or(0),
        Field::Eyes => Eyes::ALL
            .iter()
            .position(|e| *e == appearance.eyes)
            .unwrap_or(0),
    }
}

/// `appearance` with choice `index` of `field`; out of range wraps round.
pub fn with_choice(appearance: Appearance, field: Field, index: usize) -> Appearance {
    let index = index % field.count();
    let mut next = appearance;
    match field {
        Field::Skin => next.skin = index as u8,
        Field::Body => next.body = index as u8,
        Field::Pattern => next.pattern = Pattern::ALL[index],
        Field::Hat => next.hat = Hat::ALL[index],
        Field::Eyes => next.eyes = Eyes::ALL[index],
    }
    next
}

impl Field {
    /// The name of choice `index`, for its tooltip.
    pub fn choice_name(self, index: usize) -> String {
        value_name(&with_choice(Appearance::default(), self, index), self)
    }
}

/// `appearance` with `field` moved `delta` choices on, wrapping around.
pub fn step(appearance: Appearance, field: Field, delta: i32) -> Appearance {
    let len = field.count() as i64;
    let at = (chosen(&appearance, field) as i64 + i64::from(delta)).rem_euclid(len);
    with_choice(appearance, field, at as usize)
}

/// What the editor shows as the current choice for `field`.
pub fn value_name(appearance: &Appearance, field: Field) -> String {
    match field {
        Field::Skin => tekst!(Tint, n = appearance.skin + 1),
        Field::Body => palette::BODY_NAMES
            .get(usize::from(appearance.body))
            .map_or("?", |name| name.tekst())
            .to_owned(),
        Field::Pattern => match appearance.pattern {
            Pattern::Plain => Tekst::Effen.tekst(),
            Pattern::Stripes => Tekst::Strepen.tekst(),
            Pattern::Dots => Tekst::Stippen.tekst(),
        }
        .to_owned(),
        Field::Hat => match appearance.hat {
            Hat::None => Tekst::Niets.tekst(),
            Hat::Cap => Tekst::Pet.tekst(),
            Hat::Beanie => Tekst::Muts.tekst(),
            Hat::Crown => Tekst::Kroontje.tekst(),
            Hat::Headphones => Tekst::Koptelefoon.tekst(),
        }
        .to_owned(),
        Field::Eyes => match appearance.eyes {
            Eyes::Dots => Tekst::Stipjes.tekst(),
            Eyes::Round => Tekst::Rond.tekst(),
            Eyes::Sleepy => Tekst::Slaperig.tekst(),
            Eyes::Happy => Tekst::Blij.tekst(),
        }
        .to_owned(),
    }
}

/// What a button in the editor does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorButton {
    /// Opens and closes the look editor.
    Toggle,
    /// Opens and closes the actions menu.
    Actions,
    /// Choice `.1` of a field.
    Choose(Field, usize),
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

/// The rows with pictures (pattern, hat, eyes): beside the preview on a
/// wide screen, under it on a phone.
#[derive(Component)]
struct PictureRows;

/// The column right of the preview.
#[derive(Component)]
struct ChoicesColumn;

/// The words on "Verras me"; on a phone only its dice shows.
#[derive(Component)]
struct SurpriseLabel;

/// Room the window leaves free beside it on a phone.
const SCREEN_MARGIN: f32 = 16.0;

/// The pictures, made once and painted again when the look changes.
#[derive(Resource, Default)]
struct Pictures {
    preview: Handle<Image>,
    examples: Vec<(Field, usize, Handle<Image>)>,
    /// Which of [`TURNS`] the preview looks.
    turn: usize,
    /// The look the pictures show, or `None` to paint them again.
    painted: Option<(Appearance, usize)>,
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
            .init_resource::<Compact>()
            .add_systems(Startup, spawn_editor)
            .add_systems(
                Update,
                (
                    press_buttons,
                    colour_tools,
                    send_when_settled,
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

/// The colour of dot `index` of `field`.
fn dot_colour(field: Field, index: usize) -> Color {
    match field {
        Field::Skin => palette::SKIN_TONES[index % palette::SKIN_TONES.len()],
        _ => palette::BODY_COLOURS[index % palette::BODY_COLOURS.len()],
    }
}

/// One field: its name and a row with every choice.
fn spawn_field(
    column: &mut ChildSpawnerCommands,
    field: Field,
    pictures: &mut Pictures,
    images: &mut Option<ResMut<Assets<Image>>>,
) {
    column.spawn(uikit::bold(field.label(), 13.0, uikit::MUTED));
    column
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(GAP),
            row_gap: Val::Px(GAP),
            margin: UiRect::bottom(Val::Px(6.0)),
            ..default()
        })
        .with_children(|row| {
            for index in 0..field.count() {
                let action = EditorButton::Choose(field, index);
                let tip = Tip(field.choice_name(index));
                let Some(crop) = field.crop() else {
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
                            BackgroundColor(dot_colour(field, index)),
                        )],
                    ));
                    continue;
                };
                let size = crop.size();
                let mut picture =
                    row.spawn((ClickButton, action, tip, Look::Tile, Node::default()));
                picture.with_children(|tile| {
                    let mut inner = tile.spawn((Look::Picture, picture_node(size, 1.0)));
                    if let Some(images) = images.as_mut() {
                        let handle = images.add(blank(size));
                        pictures.examples.push((field, index, handle.clone()));
                        inner.insert(ImageNode::new(handle));
                    }
                });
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
                        .spawn(Node {
                            column_gap: Val::Px(12.0),
                            margin: UiRect::top(Val::Px(6.0)),
                            ..default()
                        })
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
                                            (SurpriseLabel, uikit::label(Tekst::VerrasMe.tekst())),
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
                                    row_gap: Val::Px(6.0),
                                    width: Val::Px(CHOICES_WIDTH),
                                    flex_shrink: 1.0,
                                    ..default()
                                },
                            ))
                            .with_children(|choices| {
                                for field in [Field::Skin, Field::Body] {
                                    spawn_field(choices, field, &mut pictures, &mut images);
                                }
                                choices
                                    .spawn((
                                        PictureRows,
                                        Node {
                                            flex_direction: FlexDirection::Column,
                                            row_gap: Val::Px(6.0),
                                            ..default()
                                        },
                                    ))
                                    .with_children(|rows| {
                                        for field in [Field::Pattern, Field::Hat, Field::Eyes] {
                                            spawn_field(rows, field, &mut pictures, &mut images);
                                        }
                                    });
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

/// A whole new look, keeping only what the server decides (swimwear).
fn surprise(now: Appearance) -> Appearance {
    // Never the same look twice in a row.
    loop {
        let seed = (u64::from(crate::random_below(u32::MAX)) << 16)
            | u64::from(crate::random_below(1 << 16));
        let next = Appearance {
            swim: now.swim,
            ..Appearance::from_seed(seed)
        };
        if next != now {
            return next;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&EditorButton>,
    mut panels: Panels,
    mut look: ResMut<MyLook>,
    mut pending: ResMut<PendingLook>,
    mut pictures: ResMut<Pictures>,
    current: Res<CurrentRoom>,
    mut gestures: MessageWriter<GestureChosen>,
) {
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
            EditorButton::Choose(field, index) => {
                let next = with_choice(look.0, field, index);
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
                look.0 = surprise(look.0);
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

/// The choices of the current look are lit.
fn mark_choices(look: Res<MyLook>, mut choices: Query<(&EditorButton, &mut On)>) {
    for (action, mut on) in &mut choices {
        if let EditorButton::Choose(field, index) = *action {
            on.set_if_neq(On(chosen(&look.0, field) == index));
        }
    }
}

/// Paints the preview and the examples again when the look or the turn
/// changed, while the window is open.
fn paint_pictures(
    look: Res<MyLook>,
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
        for (field, index, handle) in &pictures.examples {
            let Some(crop) = field.crop() else {
                continue;
            };
            let example = with_choice(look.0, *field, *index);
            if let Some(mut image) = images.get_mut(handle) {
                image.data = Some(portret::paint_look(&example, TURNS[0], crop));
            }
        }
    }
    pictures.painted = Some(want);
}

/// On a phone the preview is smaller, the picture rows go under it and
/// the window is as wide as the screen, so it fits a narrow screen.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn fit_to_screen(
    mut commands: Commands,
    compact: Res<Compact>,
    screens: Query<&Window, With<bevy::window::PrimaryWindow>>,
    panel: Query<Entity, With<EditorPanel>>,
    column: Query<Entity, With<ChoicesColumn>>,
    rows: Query<Entity, With<PictureRows>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<Preview>>,
        Query<&mut Node, With<ChoicesColumn>>,
        Query<&mut Node, With<SurpriseLabel>>,
        Query<&mut Node, With<EditorPanel>>,
    )>,
    mut placed: Local<Option<bool>>,
) {
    let (Ok(window), Ok(column), Ok(rows)) = (panel.single(), column.single(), rows.single())
    else {
        return;
    };
    let small = compact.0;
    // As wide as the screen allows on a phone; on a wide screen it fits.
    let max_width = match screens.single() {
        Ok(screen) if small => Val::Px((screen.width() - SCREEN_MARGIN).max(0.0)),
        _ => Val::Auto,
    };
    for mut node in &mut nodes.p3() {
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
        // On a phone the dots wrap beside the preview.
        node.width = if small {
            Val::Auto
        } else {
            Val::Px(CHOICES_WIDTH)
        };
        node.flex_basis = if small { Val::Px(0.0) } else { Val::Auto };
        node.flex_grow = if small { 1.0 } else { 0.0 };
        node.min_width = Val::Px(0.0);
    }
    for mut node in &mut nodes.p2() {
        node.display = if small { Display::None } else { Display::Flex };
    }
    commands
        .entity(if small { window } else { column })
        .add_child(rows);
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

    #[test]
    fn stepping_wraps_around() {
        let start = Appearance::default();
        assert_eq!(step(start, Field::Body, -1).body, BODY_COLOURS - 1);
        assert_eq!(step(start, Field::Skin, 1).skin, 1);
        assert_eq!(step(start, Field::Hat, -1).hat, Hat::Headphones);
        assert_eq!(step(start, Field::Pattern, 3).pattern, Pattern::Plain);
        assert_eq!(step(start, Field::Eyes, 1).eyes, Eyes::Round);
        // Every step stays valid.
        let mut look = start;
        for i in 0..50 {
            look = step(look, Field::ALL[i % 5], if i % 3 == 0 { -1 } else { 1 });
            assert!(look.is_valid());
        }
    }

    #[test]
    fn every_gesture_has_a_button() {
        let labels: std::collections::HashSet<_> =
            GestureKind::ALL.iter().map(|&k| gesture_label(k)).collect();
        assert_eq!(labels.len(), GestureKind::ALL.len());
        for label in labels {
            assert!(label.is_ascii(), "{label} needs a character the font lacks");
        }
    }

    #[test]
    fn every_choice_has_a_name() {
        for field in Field::ALL {
            let mut look = Appearance::default();
            let mut names = std::collections::HashSet::new();
            for _ in 0..12 {
                let name = value_name(&look, field);
                assert!(!name.is_empty() && name != "?", "{field:?}");
                assert!(name.is_ascii(), "{name} needs a character the font lacks");
                names.insert(name);
                look = step(look, field, 1);
            }
            assert!(names.len() >= 3, "{field:?}");
        }
    }

    fn editor_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Assets<Image>>()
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
            .expect("the button exists");
        app.world_mut().write_message(ButtonClicked(button));
        app.update();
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

        press(&mut app, EditorButton::Choose(Field::Hat, 3));
        assert_eq!(app.world().resource::<MyLook>().0.hat, Hat::Crown);
        assert_ne!(preview_bytes(&app), plain);
        // The crown is lit, the other hats are not.
        let mut choices = app.world_mut().query::<(&EditorButton, &On)>();
        for (action, on) in choices.iter(app.world()) {
            if let EditorButton::Choose(Field::Hat, index) = *action {
                assert_eq!(on.0, index == 3, "hat {index}");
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
    fn on_a_phone_the_pictures_go_under_the_preview() {
        let mut app = editor_app();
        let parent_of_rows = |app: &mut App| {
            let mut rows = app
                .world_mut()
                .query_filtered::<&ChildOf, With<PictureRows>>();
            rows.single(app.world()).expect("one set of rows").parent()
        };
        let mut panel = app
            .world_mut()
            .query_filtered::<Entity, With<EditorPanel>>();
        let window = panel.single(app.world()).expect("one window");
        assert_ne!(parent_of_rows(&mut app), window);
        app.world_mut().resource_mut::<Compact>().0 = true;
        app.update();
        assert_eq!(parent_of_rows(&mut app), window);
        app.world_mut().resource_mut::<Compact>().0 = false;
        app.update();
        assert_ne!(parent_of_rows(&mut app), window);
    }
}
