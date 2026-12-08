//! Tekenen op het whiteboard. A double click on a whiteboard opens a
//! drawing sheet: pick a marker colour or the gum, fine or thick, and draw
//! with the mouse or a finger. Everyone in the plek sees the dots appear
//! on the board in the room while you draw (see
//! [`pixelplein_protocol::tekening`]).
//!
//! Whoever may build in the plek can wipe the board; everyone can report
//! a drawing that is not okay, against whoever drew on it last. Online
//! only.

use std::collections::BTreeMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;
use pixelplein_protocol::tekening::{COLOURS, Dot, Drawing, HEIGHT, MAX_DOTS, WIDTH};
use pixelplein_protocol::{ClientMsg, Interaction, ItemId, ServerMsg};

use crate::net::{Incoming, Outgoing, Session};
use crate::palette;
use crate::room::{self, BuildRequest, CurrentRoom, RoomSpul};
use crate::spul::{catalogue, drawing_shape, item_translation};
use crate::touch::{TouchPointer, physical_pointer};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// The drawing on one whiteboard, and who drew on it last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bord {
    pub drawing: Drawing,
    pub by: Option<String>,
}

/// The drawings on the whiteboards in the plek, by item id.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct Borden(pub BTreeMap<u64, Bord>);

/// Seconds between two batches of dots to the server while drawing.
pub const SEND_EVERY: f32 = 0.15;

/// The drawing sheet and what is chosen on it.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct Whiteboard {
    /// The whiteboard the sheet is open on.
    pub open: Option<u64>,
    /// The colour of the marker; 0 is the gum.
    pub colour: u8,
    pub thick: bool,
    /// The first click on Schoonvegen; the second wipes.
    pub wipe_armed: bool,
    /// An answer of the server to show.
    pub message: String,
    /// The last pixel of the stroke being drawn.
    last: Option<(i32, i32)>,
    /// Dots drawn here, not yet sent.
    pending: Vec<Dot>,
}

impl Default for Whiteboard {
    fn default() -> Self {
        Self {
            open: None,
            colour: 1,
            thick: false,
            wipe_armed: false,
            message: String::new(),
            last: None,
            pending: Vec::new(),
        }
    }
}

impl Whiteboard {
    /// Draws a line from the end of the stroke to pixel `(x, y)` on
    /// `drawing`, and keeps the dots that changed to send.
    pub fn stroke_to(&mut self, drawing: &mut Drawing, x: i32, y: i32) {
        let from = self.last.unwrap_or((x, y));
        for (px, py) in line(from, (x, y)) {
            for (bx, by) in brush(self.thick || self.colour == 0) {
                self.dab(drawing, px + bx, py + by);
            }
        }
        self.last = Some((x, y));
    }

    fn dab(&mut self, drawing: &mut Drawing, x: i32, y: i32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x >= WIDTH || y >= HEIGHT || drawing.get(x, y) == self.colour {
            return;
        }
        let Ok(i) = u16::try_from(y * WIDTH + x) else {
            return;
        };
        let dot = (i, self.colour);
        drawing.apply(&[dot]);
        self.pending.push(dot);
    }

    /// The mouse button went up: the next press starts a new stroke.
    pub fn end_stroke(&mut self) {
        self.last = None;
    }

    /// The dots to send, in batches the server takes, each pixel once.
    pub fn take_batches(&mut self) -> Vec<Vec<Dot>> {
        let mut last: BTreeMap<u16, u8> = BTreeMap::new();
        for (i, c) in self.pending.drain(..) {
            last.insert(i, c);
        }
        let dots: Vec<Dot> = last.into_iter().collect();
        dots.chunks(MAX_DOTS).map(<[Dot]>::to_vec).collect()
    }
}

/// The pixels of a brush, around its centre.
fn brush(thick: bool) -> &'static [(i32, i32)] {
    if thick {
        &[(0, 0), (1, 0), (0, 1), (1, 1), (-1, 0), (0, -1)]
    } else {
        &[(0, 0)]
    }
}

/// The pixels on a straight line from `a` to `b`, both included.
pub fn line(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let (mut x, mut y) = a;
    let (dx, dy) = ((b.0 - x).abs(), -(b.1 - y).abs());
    let (sx, sy) = ((b.0 - x).signum(), (b.1 - y).signum());
    let mut err = dx + dy;
    let mut out = vec![(x, y)];
    while (x, y) != b {
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
        out.push((x, y));
    }
    out
}

/// What a button of the sheet does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum BordButton {
    Colour(u8),
    Gum,
    Fine,
    Thick,
    Wipe,
    Report,
    Close,
}

#[derive(Component)]
struct SheetPanel;

#[derive(Component)]
struct Title;

#[derive(Component)]
struct Hint;

/// The picture of the drawing on the sheet.
#[derive(Component)]
struct Canvas;

#[derive(Resource)]
struct CanvasImage(Handle<Image>);

/// A mesh that draws a drawing on a board in the plek.
#[derive(Component)]
struct BoardPicture;

#[derive(Resource)]
struct BoardMaterial(Handle<ColorMaterial>);

/// The whiteboards. Online only.
pub struct WhiteboardPlugin;

impl Plugin for WhiteboardPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<BuildRequest>()
            .init_resource::<Borden>()
            .init_resource::<Whiteboard>()
            .add_systems(Startup, (spawn_sheet, make_material))
            .add_systems(
                Update,
                (receive, open, press_buttons, paint, send)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show, colour_buttons, size_canvas, draw_boards).in_set(room::RoomSystems::Views),
            );
    }
}

/// Pixels per drawing pixel on the sheet, for a window `width` logical
/// pixels wide: as big as fits, between 6 and 12.
pub fn cell_size(width: f32) -> f32 {
    ((width - 60.0) / WIDTH as f32).floor().clamp(6.0, 12.0)
}

const BUTTON: Color = Color::srgb(0.27, 0.33, 0.45);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.43, 0.57);

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn button(parent: &mut ChildSpawnerCommands, label: &str, action: BordButton, width: f32) {
    parent
        .spawn((
            ClickButton,
            action,
            Node {
                width: Val::Px(width),
                height: Val::Px(28.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BUTTON),
        ))
        .with_children(|b| {
            b.spawn(text(label, 13.0, palette::PANEL_TEXT));
        });
}

fn blank_image() -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: WIDTH as u32,
            height: HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// The pixels of `drawing` as RGBA bytes, row by row.
pub fn drawing_bytes(drawing: &Drawing) -> Vec<u8> {
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let rgb = COLOURS[usize::from(drawing.get(x, y))];
            let [_, r, g, b] = rgb.to_be_bytes();
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    out
}

fn make_material(mut commands: Commands, materials: Option<ResMut<Assets<ColorMaterial>>>) {
    if let Some(mut materials) = materials {
        commands.insert_resource(BoardMaterial(
            materials.add(ColorMaterial::from(Color::WHITE)),
        ));
    }
}

fn spawn_sheet(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let image = images.map(|mut images| images.add(blank_image()));
    if let Some(image) = &image {
        commands.insert_resource(CanvasImage(image.clone()));
    }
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
                    SheetPanel,
                    Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    panel.spawn((Title, text("", 16.0, palette::PANEL_TEXT)));
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(4.0),
                            row_gap: Val::Px(4.0),
                            flex_wrap: FlexWrap::Wrap,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|row| {
                            for c in 1..COLOURS.len() {
                                let c = u8::try_from(c).unwrap_or(1);
                                row.spawn((
                                    ClickButton,
                                    BordButton::Colour(c),
                                    Node {
                                        width: Val::Px(26.0),
                                        height: Val::Px(26.0),
                                        border: UiRect::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                    BorderColor::all(palette::INK),
                                    BackgroundColor(palette::hex(COLOURS[usize::from(c)])),
                                ));
                            }
                            button(row, Tekst::BordGum.tekst(), BordButton::Gum, 52.0);
                            button(row, Tekst::BordFijn.tekst(), BordButton::Fine, 52.0);
                            button(row, Tekst::BordDik.tekst(), BordButton::Thick, 52.0);
                        });
                    let mut canvas = panel.spawn((
                        ClickButton,
                        Canvas,
                        Node {
                            width: Val::Px(WIDTH as f32 * 8.0),
                            height: Val::Px(HEIGHT as f32 * 8.0),
                            border: UiRect::all(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(palette::INK),
                        BackgroundColor(Color::WHITE),
                    ));
                    if let Some(image) = image {
                        canvas.insert(ImageNode::new(image));
                    }
                    panel.spawn((
                        Hint,
                        text("", 13.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(WIDTH as f32 * 8.0),
                            ..default()
                        },
                    ));
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            button(r, Tekst::BordSchoonvegen.tekst(), BordButton::Wipe, 150.0);
                            button(r, Tekst::Meld.tekst(), BordButton::Report, 64.0);
                            button(r, Tekst::Sluit.tekst(), BordButton::Close, 64.0);
                        });
                });
        });
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut borden: ResMut<Borden>,
    mut board: ResMut<Whiteboard>,
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::RoomSnapshot { .. } | ServerMsg::Welcome { .. } => {
                borden.0.clear();
                *board = Whiteboard {
                    colour: board.colour,
                    thick: board.thick,
                    ..Whiteboard::default()
                };
            }
            ServerMsg::Drawing { id, pixels, by } => {
                let drawing = Drawing::decode(pixels).unwrap_or_default();
                // Our own dots that are not sent yet stay on top.
                let mut drawing = drawing;
                if board.open == Some(id.0) {
                    drawing.apply(&board.pending);
                }
                borden.0.insert(
                    id.0,
                    Bord {
                        drawing,
                        by: by.clone(),
                    },
                );
            }
            ServerMsg::DrawingDots { id, dots, by } => {
                let entry = borden.0.entry(id.0).or_default();
                entry.drawing.apply(dots);
                entry.by = Some(by.clone());
            }
            ServerMsg::ItemRemoved { id } => {
                borden.0.remove(&id.0);
                if board.open == Some(id.0) {
                    board.open = None;
                }
            }
            ServerMsg::Notice { text } if board.open.is_some() => {
                board.message = text.clone();
            }
            ServerMsg::Error { message, .. } if board.open.is_some() => {
                board.message = message.clone();
            }
            _ => {}
        }
    }
}

/// A double click on a whiteboard opens the sheet on it.
fn open(
    mut requests: MessageReader<BuildRequest>,
    spul: Res<RoomSpul>,
    mut board: ResMut<Whiteboard>,
) {
    for request in requests.read() {
        let BuildRequest::Use { id } = request else {
            continue;
        };
        let draws = spul
            .defs
            .get(id)
            .and_then(|key| catalogue().get(key))
            .is_some_and(|def| def.interaction == Interaction::Draw);
        if draws {
            board.open = Some(*id);
            board.message.clear();
            board.wipe_armed = false;
            board.last = None;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&BordButton>,
    canvas: Query<(), With<Canvas>>,
    borden: Res<Borden>,
    mut board: ResMut<Whiteboard>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if canvas.contains(*entity) {
            continue;
        }
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        let Some(id) = board.open else {
            continue;
        };
        if *action != BordButton::Wipe {
            board.wipe_armed = false;
        }
        match *action {
            BordButton::Colour(c) => board.colour = c,
            BordButton::Gum => board.colour = 0,
            BordButton::Fine => board.thick = false,
            BordButton::Thick => board.thick = true,
            BordButton::Wipe if !board.wipe_armed => board.wipe_armed = true,
            BordButton::Wipe => {
                board.wipe_armed = false;
                board.pending.clear();
                outgoing.write(Outgoing(ClientMsg::WipeDrawing { id: ItemId(id) }));
            }
            BordButton::Report => {
                if borden.0.get(&id).is_some_and(|b| !b.drawing.is_empty()) {
                    outgoing.write(Outgoing(ClientMsg::ReportDrawing { id: ItemId(id) }));
                }
            }
            BordButton::Close => {
                for dots in board.take_batches() {
                    outgoing.write(Outgoing(ClientMsg::Draw {
                        id: ItemId(id),
                        dots,
                    }));
                }
                board.open = None;
            }
        }
    }
}

/// Drawing with the mouse or a finger on the canvas.
fn paint(
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    pointer: Res<PointerOnUi>,
    windows: Query<&Window, With<PrimaryWindow>>,
    touch: Option<Res<TouchPointer>>,
    canvas: Query<(Entity, &ComputedNode, &UiGlobalTransform), With<Canvas>>,
    mut borden: ResMut<Borden>,
    mut board: ResMut<Whiteboard>,
) {
    let (Some(mouse), Some(id)) = (mouse, board.open) else {
        return;
    };
    if !mouse.pressed(MouseButton::Left) {
        if board.last.is_some() {
            board.end_stroke();
        }
        return;
    }
    let Ok((entity, node, transform)) = canvas.single() else {
        return;
    };
    // Only a stroke that started on the canvas draws.
    if pointer.pressed != Some(entity) {
        return;
    }
    let Some(cursor) = windows
        .single()
        .ok()
        .and_then(|w| physical_pointer(w, touch.as_deref()))
    else {
        return;
    };
    let Some(at) = node.normalize_point(*transform, cursor) else {
        return;
    };
    // From -0.5..0.5 over the node to a pixel; just outside still counts,
    // so a stroke can run off the edge.
    let x = ((at.x + 0.5) * WIDTH as f32).floor() as i32;
    let y = ((at.y + 0.5) * HEIGHT as f32).floor() as i32;
    let x = x.clamp(-1, WIDTH as i32);
    let y = y.clamp(-1, HEIGHT as i32);
    let mut drawing = borden
        .0
        .get(&id)
        .map(|b| b.drawing.clone())
        .unwrap_or_default();
    let before = drawing.clone();
    board.stroke_to(&mut drawing, x, y);
    if drawing != before {
        borden.0.entry(id).or_default().drawing = drawing;
        board.message.clear();
    }
}

/// Sends what was drawn every [`SEND_EVERY`] seconds.
fn send(
    time: Option<Res<Time>>,
    mut since: Local<f32>,
    mut board: ResMut<Whiteboard>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    *since += time.map_or(SEND_EVERY, |t| t.delta_secs());
    if *since < SEND_EVERY || board.pending.is_empty() {
        return;
    }
    *since = 0.0;
    let Some(id) = board.open else {
        board.pending.clear();
        return;
    };
    for dots in board.take_batches() {
        outgoing.write(Outgoing(ClientMsg::Draw {
            id: ItemId(id),
            dots,
        }));
    }
}

/// What to say under the canvas.
pub fn hint(board: &Whiteboard, bord: Option<&Bord>) -> String {
    if board.wipe_armed {
        return Tekst::BordNogEensSchoonvegen.tekst().to_owned();
    }
    if !board.message.is_empty() {
        return board.message.clone();
    }
    match bord {
        Some(Bord { drawing, by }) if !drawing.is_empty() => match by {
            Some(name) => format!(
                "{} {}",
                tekst!(BordLaatstDoor, name),
                Tekst::BordUitleg.tekst()
            ),
            None => Tekst::BordUitleg.tekst().to_owned(),
        },
        _ => format!("{} {}", Tekst::BordLeeg.tekst(), Tekst::BordUitleg.tekst()),
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    board: Res<Whiteboard>,
    borden: Res<Borden>,
    spul: Res<RoomSpul>,
    current: Res<CurrentRoom>,
    session: Option<Res<Session>>,
    canvas_image: Option<Res<CanvasImage>>,
    images: Option<ResMut<Assets<Image>>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<SheetPanel>>,
        Query<(&BordButton, &mut Node)>,
    )>,
    mut texts: ParamSet<(Query<&mut Text, With<Title>>, Query<&mut Text, With<Hint>>)>,
) {
    if !board.is_changed() && !borden.is_changed() && !current.is_changed() {
        return;
    }
    let display = if board.open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut nodes.p0() {
        if node.display != display {
            node.display = display;
        }
    }
    let Some(id) = board.open else {
        return;
    };
    let bord = borden.0.get(&id);
    let me = session.and_then(|s| s.user.as_ref().map(|u| u.name.clone()));
    let reportable = bord.is_some_and(|b| !b.drawing.is_empty() && b.by.is_some() && b.by != me);
    for (action, mut node) in &mut nodes.p1() {
        let shown = match action {
            BordButton::Wipe => current.may_build,
            BordButton::Report => reportable,
            _ => true,
        };
        let wanted = if shown { Display::Flex } else { Display::None };
        if node.display != wanted {
            node.display = wanted;
        }
    }
    let name = spul
        .defs
        .get(&id)
        .and_then(|key| catalogue().get(key))
        .map_or_else(String::new, |def| def.name.clone());
    for mut text in &mut texts.p0() {
        text.0.clone_from(&name);
    }
    let hint = hint(&board, bord);
    for mut text in &mut texts.p1() {
        if text.0 != hint {
            text.0.clone_from(&hint);
        }
    }
    if let (Some(handle), Some(mut images)) = (canvas_image, images)
        && let Some(mut image) = images.get_mut(&handle.0)
    {
        let blank = Drawing::default();
        let drawing = bord.map_or(&blank, |b| &b.drawing);
        image.data = Some(drawing_bytes(drawing));
    }
}

#[allow(clippy::type_complexity)]
fn colour_buttons(
    pointer: Res<PointerOnUi>,
    board: Res<Whiteboard>,
    mut buttons: Query<(
        Entity,
        &BordButton,
        Option<&mut BackgroundColor>,
        Option<&mut BorderColor>,
    )>,
) {
    for (entity, action, background, border) in &mut buttons {
        let chosen = match action {
            BordButton::Colour(c) => *c == board.colour,
            BordButton::Gum => board.colour == 0,
            BordButton::Fine => !board.thick,
            BordButton::Thick => board.thick,
            BordButton::Wipe => board.wipe_armed,
            _ => false,
        };
        if let BordButton::Colour(_) = action {
            if let Some(mut border) = border {
                let wanted = if chosen {
                    BorderColor::all(palette::ACCENT)
                } else if pointer.button == Some(entity) {
                    BorderColor::all(palette::PANEL_TEXT)
                } else {
                    BorderColor::all(palette::INK)
                };
                border.set_if_neq(wanted);
            }
            continue;
        }
        let wanted = if chosen || pointer.pressed == Some(entity) {
            palette::ACCENT
        } else if pointer.button == Some(entity) {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        if let Some(mut background) = background {
            background.set_if_neq(BackgroundColor(wanted));
        }
    }
}

/// Makes the canvas as big as the window allows.
#[allow(clippy::type_complexity)]
fn size_canvas(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut nodes: ParamSet<(Query<&mut Node, With<Canvas>>, Query<&mut Node, With<Hint>>)>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let cell = cell_size(window.width());
    let (w, h) = (Val::Px(WIDTH as f32 * cell), Val::Px(HEIGHT as f32 * cell));
    for mut node in &mut nodes.p0() {
        if node.width != w || node.height != h {
            node.width = w;
            node.height = h;
        }
    }
    for mut node in &mut nodes.p1() {
        if node.max_width != w {
            node.max_width = w;
        }
    }
}

/// Draws the drawings on the whiteboards in the plek.
fn draw_boards(
    mut commands: Commands,
    borden: Res<Borden>,
    spul: Res<RoomSpul>,
    pictures: Query<Entity, With<BoardPicture>>,
    material: Option<Res<BoardMaterial>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    if !borden.is_changed() && !spul.is_changed() {
        return;
    }
    for picture in &pictures {
        commands.entity(picture).despawn();
    }
    let (Some(material), Some(mut meshes)) = (material, meshes) else {
        return;
    };
    for (id, bord) in &borden.0 {
        let Some(item) = spul.furniture.get(*id) else {
            continue;
        };
        let Some(def) = spul.defs.get(id).and_then(|key| catalogue().get(key)) else {
            continue;
        };
        let Some(shape) = drawing_shape(def, item.rot, &bord.drawing) else {
            continue;
        };
        commands.spawn((
            BoardPicture,
            Mesh2d(meshes.add(shape.build())),
            MeshMaterial2d(material.0.clone()),
            // Just in front of the board, behind anything stacked higher.
            Transform::from_translation(item_translation(item) + Vec3::Z * 0.002),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_no_gaps() {
        let pts = line((0, 0), (5, 2));
        assert_eq!(pts.first(), Some(&(0, 0)));
        assert_eq!(pts.last(), Some(&(5, 2)));
        for w in pts.windows(2) {
            assert!((w[0].0 - w[1].0).abs() <= 1 && (w[0].1 - w[1].1).abs() <= 1);
        }
        assert_eq!(line((3, 3), (3, 3)), vec![(3, 3)]);
    }

    #[test]
    fn a_stroke_draws_and_sends_each_pixel_once() {
        let mut board = Whiteboard::default();
        let mut drawing = Drawing::default();
        board.stroke_to(&mut drawing, 0, 0);
        board.stroke_to(&mut drawing, 4, 0);
        board.stroke_to(&mut drawing, 0, 0);
        for x in 0..=4 {
            assert_eq!(drawing.get(x, 0), 1);
        }
        let batches = board.take_batches();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].len(), 5);
        assert!(board.take_batches().is_empty());

        // Off the edge draws nothing.
        board.end_stroke();
        board.stroke_to(&mut drawing, -1, -1);
        assert!(board.take_batches().is_empty());
    }

    #[test]
    fn the_gum_is_thick_and_makes_white() {
        let mut board = Whiteboard::default();
        let mut drawing = Drawing::default();
        board.thick = true;
        board.stroke_to(&mut drawing, 10, 10);
        assert_eq!(drawing.get(11, 11), 1);
        board.end_stroke();
        board.thick = false;
        board.colour = 0;
        board.stroke_to(&mut drawing, 10, 10);
        assert_eq!(drawing.get(11, 11), 0);
        assert_eq!(drawing.get(10, 10), 0);
    }

    #[test]
    fn many_dots_go_in_batches_the_server_takes() {
        let mut board = Whiteboard::default();
        let mut drawing = Drawing::default();
        for y in 0..HEIGHT as i32 {
            board.end_stroke();
            board.stroke_to(&mut drawing, 0, y);
            board.stroke_to(&mut drawing, WIDTH as i32 - 1, y);
        }
        let batches = board.take_batches();
        assert!(batches.iter().all(|b| b.len() <= MAX_DOTS));
        assert_eq!(batches.iter().map(Vec::len).sum::<usize>(), WIDTH * HEIGHT);
    }

    #[test]
    fn the_hint_says_who_drew() {
        let board = Whiteboard::default();
        assert!(hint(&board, None).starts_with(Tekst::BordLeeg.tekst()));
        let mut drawing = Drawing::default();
        drawing.apply(&[(0, 2)]);
        let bord = Bord {
            drawing,
            by: Some("Noor".into()),
        };
        assert!(hint(&board, Some(&bord)).contains("Noor"));
    }

    #[test]
    fn the_canvas_fits_a_phone_and_grows_on_a_desktop() {
        assert!(cell_size(390.0) * WIDTH as f32 + 28.0 <= 390.0);
        assert_eq!(cell_size(1920.0), 12.0);
    }

    #[test]
    fn a_drawing_shows_on_a_board_facing_us() {
        let def = catalogue().get("whiteboard").expect("whiteboard");
        assert_eq!(def.interaction, Interaction::Draw);
        let mut drawing = Drawing::default();
        assert!(drawing_shape(def, 0, &drawing).is_none());
        drawing.apply(&[(0, 2), (1, 2), (50, 3)]);
        assert!(drawing_shape(def, 0, &drawing).is_some());
        assert!(drawing_shape(def, 6, &drawing).is_some());
        assert!(drawing_shape(def, 2, &drawing).is_none());
        let lamp = catalogue().get("lamp").expect("lamp");
        assert!(drawing_shape(lamp, 0, &drawing).is_none());
    }
}
