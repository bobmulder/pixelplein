//! Drawing spul (design M7). Every item in `assets/data/spul.ron` is drawn
//! from a few flat-shaded boxes and blobs in code, in the same pastel style
//! as the floor: there are no image assets.
//!
//! An item is drawn in one piece, at the depth of its front tile, so it
//! covers whatever stands behind it. Flat items you walk over (a rug, a
//! floor tile) are drawn per tile just above the floor instead, so avatars
//! on them stay in front.

use std::sync::OnceLock;

use bevy::prelude::*;
use pixelplein_protocol::{Catalogue, DICE_ROLLING, ItemDef};
use pixelplein_world::{HALF_STEP_PIXELS, Item, TILE_HEIGHT, TILE_WIDTH, TilePos, footprint};

use crate::iso::{layer, tile_depth, tile_translation};
use crate::palette::{self, darker, lighter};
use crate::room::{self, CurrentRoom, RoomSpul};
use crate::shape::ShapeBuilder;

const HALF_W: f32 = (TILE_WIDTH / 2) as f32;
const HALF_H: f32 = (TILE_HEIGHT / 2) as f32;
const STEP: f32 = HALF_STEP_PIXELS as f32;

/// The built-in catalogue, read once.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::builtin)
}

/// A point on or above the floor, in tiles from the centre of an item's
/// first tile and pixels up, as a world offset.
fn point(x: f32, y: f32, up: f32) -> Vec2 {
    Vec2::new((x - y) * HALF_W, -(x + y) * HALF_H + up)
}

/// Which side of an item a piece belongs to. Pieces on the side that faces
/// away from the viewer are drawn first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// At the back: a backrest or a headboard.
    Back,
    Body,
    /// On the front face: doors.
    Front,
}

#[derive(Clone, Copy, Debug)]
enum Form {
    /// A box from `u0..u1`, `v0..v1` (tiles) and `h0..h1` (half steps).
    Block {
        u: (f32, f32),
        v: (f32, f32),
        h: (f32, f32),
    },
    /// A round blob around `(u, v)` at height `h`, `r` tiles wide.
    Ball { u: f32, v: f32, h: f32, r: f32 },
    /// A flat round spot lying at height `h`, such as a pip on a dice.
    Dot { u: f32, v: f32, h: f32, r: f32 },
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    form: Form,
    color: Color,
    side: Side,
}

fn block(u: (f32, f32), v: (f32, f32), h: (f32, f32), color: Color) -> Piece {
    Piece {
        form: Form::Block { u, v, h },
        color,
        side: Side::Body,
    }
}

fn ball(u: f32, v: f32, h: f32, r: f32, color: Color) -> Piece {
    Piece {
        form: Form::Ball { u, v, h, r },
        color,
        side: Side::Body,
    }
}

fn dot(u: f32, v: f32, h: f32, r: f32, color: Color) -> Piece {
    Piece {
        form: Form::Dot { u, v, h, r },
        color,
        side: Side::Body,
    }
}

fn back(mut piece: Piece) -> Piece {
    piece.side = Side::Back;
    piece
}

fn front(mut piece: Piece) -> Piece {
    piece.side = Side::Front;
    piece
}

const WOOD: Color = Color::srgb(0.851, 0.604, 0.384);
const WOOD_LIGHT: Color = Color::srgb(0.902, 0.690, 0.478);
const DARK: Color = Color::srgb(0.290, 0.271, 0.376);
const CUSHION: Color = Color::srgb(0.431, 0.608, 0.902);
const RED: Color = Color::srgb(0.878, 0.314, 0.290);
const POT: Color = Color::srgb(0.878, 0.478, 0.310);
const LEAF: Color = Color::srgb(0.365, 0.722, 0.416);
const LEAF_LIGHT: Color = Color::srgb(0.486, 0.796, 0.478);
const SHADE: Color = Color::srgb(1.000, 0.847, 0.431);
const RUG: Color = Color::srgb(0.949, 0.608, 0.682);
const RUG_EDGE: Color = Color::srgb(0.788, 0.388, 0.494);
const TILE: Color = Color::srgb(0.941, 0.867, 0.706);
const LINEN: Color = Color::srgb(0.984, 0.965, 0.925);
const SCREEN: Color = Color::srgb(0.749, 0.878, 0.961);
const BOARD: Color = Color::srgb(1.000, 0.976, 0.933);
const SHADE_OFF: Color = Color::srgb(0.788, 0.765, 0.722);
const BULB: Color = Color::srgb(1.000, 0.965, 0.847);
const LAMP_ON: Color = Color::srgb(1.000, 0.847, 0.431);
const DICE: Color = Color::srgb(0.984, 0.965, 0.925);
const PIP: Color = Color::srgb(0.169, 0.137, 0.251);
const SHADOW: Color = Color::srgb(0.612, 0.576, 0.690);
const PLATE: Color = Color::srgb(0.353, 0.392, 0.533);
const GLOW: Color = Color::srgb(0.498, 0.878, 0.941);
const MAT: Color = Color::srgb(0.659, 0.459, 0.310);

/// Four legs under a top of `w` by `l` tiles, each `t` thick, `h` high.
fn legs(w: f32, l: f32, inset: f32, t: f32, h: f32, color: Color) -> Vec<Piece> {
    let mut legs = Vec::new();
    for u in [inset, w - inset - t] {
        for v in [inset, l - inset - t] {
            legs.push(block((u, u + t), (v, v + t), (0.0, h), color));
        }
    }
    // Back legs first, so the front ones cover them.
    legs.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
    legs
}

fn depth(piece: &Piece) -> f32 {
    match piece.form {
        Form::Block { u, v, .. } => u.0 + u.1 + v.0 + v.1,
        Form::Ball { u, v, .. } | Form::Dot { u, v, .. } => 2.0 * (u + v),
    }
}

/// Where the pips of a dice showing `number` are, from its centre.
fn pips(number: u8) -> &'static [(f32, f32)] {
    const C: (f32, f32) = (0.0, 0.0);
    const A: (f32, f32) = (-1.0, -1.0);
    const B: (f32, f32) = (1.0, 1.0);
    const D: (f32, f32) = (-1.0, 1.0);
    const E: (f32, f32) = (1.0, -1.0);
    match number {
        1 => &[C],
        2 => &[A, B],
        3 => &[A, C, B],
        4 => &[A, D, E, B],
        5 => &[A, D, C, E, B],
        6 => &[A, D, (-1.0, 0.0), (1.0, 0.0), E, B],
        _ => &[],
    }
}

/// The pieces of an item showing `state`, facing `+v` (rotation 0), in
/// drawing order.
fn pieces(key: &str, state: u8) -> Vec<Piece> {
    match key {
        "stoel" => {
            let mut p = legs(1.0, 1.0, 0.18, 0.1, 0.55, darker(WOOD, 0.2));
            p.push(block((0.15, 0.85), (0.15, 0.85), (0.55, 1.0), WOOD));
            p.push(back(block((0.15, 0.85), (0.12, 0.24), (0.55, 3.2), WOOD)));
            p
        }
        "kruk" => vec![
            block((0.42, 0.58), (0.42, 0.58), (0.0, 0.8), DARK),
            block((0.22, 0.78), (0.22, 0.78), (0.8, 1.0), RED),
        ],
        "bank" => {
            let mut p = legs(2.0, 1.0, 0.12, 0.12, 0.55, DARK);
            p.push(block((0.08, 1.92), (0.15, 0.85), (0.55, 1.0), CUSHION));
            p.push(back(block(
                (0.08, 1.92),
                (0.12, 0.28),
                (0.55, 3.0),
                CUSHION,
            )));
            p
        }
        "tafel" => {
            let mut p = legs(2.0, 2.0, 0.15, 0.14, 2.6, darker(WOOD, 0.15));
            p.push(block((0.05, 1.95), (0.05, 1.95), (2.6, 3.0), WOOD_LIGHT));
            p
        }
        "kast" => vec![
            block((0.06, 1.94), (0.1, 0.9), (0.0, 6.0), WOOD),
            front(block((0.12, 0.96), (0.9, 0.93), (0.4, 5.6), WOOD_LIGHT)),
            front(block((1.04, 1.88), (0.9, 0.93), (0.4, 5.6), WOOD_LIGHT)),
        ],
        "plant" => vec![
            block((0.3, 0.7), (0.3, 0.7), (0.0, 1.4), POT),
            ball(0.5, 0.5, 2.3, 0.34, LEAF),
            ball(0.4, 0.6, 3.0, 0.26, LEAF_LIGHT),
            ball(0.6, 0.45, 3.5, 0.2, LEAF),
        ],
        "lamp" if state == 0 => vec![
            block((0.3, 0.7), (0.3, 0.7), (0.0, 0.3), DARK),
            block((0.46, 0.54), (0.46, 0.54), (0.3, 4.5), DARK),
            block((0.25, 0.75), (0.25, 0.75), (4.4, 6.0), SHADE_OFF),
        ],
        "lamp" => vec![
            // A pool of light on the floor, then the lamp and its bulb.
            dot(0.5, 0.5, 0.05, 0.8, lighter(SHADE, 0.3)),
            dot(0.5, 0.5, 0.06, 0.5, lighter(SHADE, 0.6)),
            block((0.3, 0.7), (0.3, 0.7), (0.0, 0.3), DARK),
            block((0.46, 0.54), (0.46, 0.54), (0.3, 4.5), DARK),
            block((0.25, 0.75), (0.25, 0.75), (4.4, 6.0), LAMP_ON),
            ball(0.5, 0.5, 4.15, 0.2, BULB),
        ],
        "dobbelsteen" if state == DICE_ROLLING => vec![
            dot(0.5, 0.5, 0.05, 0.26, SHADOW),
            block((0.3, 0.7), (0.3, 0.7), (1.0, 1.8), DICE),
        ],
        "dobbelsteen" => {
            let mut p = vec![block((0.25, 0.75), (0.25, 0.75), (0.0, 1.0), DICE)];
            let number = if (1..=6).contains(&state) { state } else { 1 };
            for &(du, dv) in pips(number) {
                p.push(dot(0.5 + du * 0.14, 0.5 + dv * 0.14, 1.0, 0.065, PIP));
            }
            p
        }
        "bed" => vec![
            block((0.05, 0.95), (0.05, 1.95), (0.0, 1.4), WOOD),
            block((0.1, 0.9), (0.2, 1.9), (1.4, 2.0), LINEN),
            block((0.08, 0.92), (0.9, 1.92), (1.45, 2.05), CUSHION),
            block((0.2, 0.8), (0.25, 0.65), (2.0, 2.4), LINEN),
            back(block((0.05, 0.95), (0.02, 0.16), (0.0, 4.0), WOOD)),
        ],
        "wand" => vec![
            block((0.0, 2.0), (0.4, 0.6), (0.0, 5.6), SCREEN),
            block((0.0, 2.0), (0.4, 0.6), (5.6, 6.0), lighter(SCREEN, 0.4)),
        ],
        "bord" => vec![
            block((0.45, 0.55), (0.45, 0.55), (0.0, 3.0), DARK),
            block((0.1, 0.9), (0.42, 0.58), (2.6, 5.0), palette::ACCENT),
            front(block((0.16, 0.84), (0.58, 0.6), (2.75, 4.85), BOARD)),
        ],
        // Anything new in the catalogue without a drawing: a plain box.
        _ => Vec::new(),
    }
}

/// Maps a point of the unturned item (`u` along its width, `v` along its
/// length) to tiles from its first tile's centre, for rotation `rot`.
fn turn(u: f32, v: f32, w: f32, l: f32, rot: u8) -> (f32, f32) {
    let (x, y) = match rot {
        2 => (l - v, u),
        4 => (w - u, l - v),
        6 => (v, w - u),
        _ => (u, v),
    };
    (x - 0.5, y - 0.5)
}

/// The silhouette of a box, pushed one pixel outwards on every side, for
/// its coloured outline.
fn outline_hexagon(corners: [Vec2; 6]) -> [Vec2; 6] {
    let centre = corners.iter().copied().sum::<Vec2>() / 6.0;
    corners.map(|p| {
        let dx = if p.x > centre.x + 0.5 {
            1.0
        } else if p.x < centre.x - 0.5 {
            -1.0
        } else {
            0.0
        };
        let dy = if p.y < centre.y { -1.0 } else { 1.0 };
        p + Vec2::new(dx, dy)
    })
}

/// A box from `x0..x1`, `y0..y1` (tiles) and `h0..h1` (pixels): a
/// one-pixel coloured outline, its two front faces (left lighter than
/// right: light comes from the top left), its top and a light rim along the
/// top's front edges.
fn iso_box(shape: &mut ShapeBuilder, x: (f32, f32), y: (f32, f32), h: (f32, f32), color: Color) {
    let (x0, x1, y0, y1, h0, h1) = (x.0, x.1, y.0, y.1, h.0, h.1);
    shape.polygon(
        &outline_hexagon([
            point(x0, y1, h0),
            point(x1, y1, h0),
            point(x1, y0, h0),
            point(x1, y0, h1),
            point(x0, y0, h1),
            point(x0, y1, h1),
        ]),
        palette::outline(color),
    );
    if h1 > h0 {
        shape.quad(
            point(x0, y1, h0),
            point(x1, y1, h0),
            point(x1, y1, h1),
            point(x0, y1, h1),
            darker(color, 0.2),
        );
        shape.quad(
            point(x1, y0, h0),
            point(x1, y1, h0),
            point(x1, y1, h1),
            point(x1, y0, h1),
            darker(color, 0.38),
        );
    }
    shape.quad(
        point(x0, y0, h1),
        point(x1, y0, h1),
        point(x1, y1, h1),
        point(x0, y1, h1),
        color,
    );
    let rim = lighter(color, 0.45);
    let down = Vec2::new(0.0, -1.0);
    shape.line(point(x0, y1, h1), point(x1, y1, h1), down, rim);
    if h1 - h0 > 2.0 {
        shape.line(
            point(x1, y1, h1) + down,
            point(x1, y1, h0 + 1.0),
            Vec2::new(-1.0, 0.0),
            lighter(darker(color, 0.2), 0.25),
        );
    }
}

/// The mesh of an item of kind `def` showing `state`, turned to `rot`,
/// around the centre of its first tile at the height it stands on.
pub fn item_shape(def: &ItemDef, rot: u8, state: u8) -> ShapeBuilder {
    let (w, l) = (f32::from(def.width), f32::from(def.length));
    let mut list = pieces(&def.key, state);
    if list.is_empty() {
        let top = f32::from(def.height.max(1));
        list.push(block((0.1, w - 0.1), (0.1, l - 0.1), (0.0, top), WOOD));
    }
    // The back is behind for rotations 0 and 6, in front for 2 and 4.
    let order = if matches!(rot, 2 | 4) {
        [Side::Front, Side::Body, Side::Back]
    } else {
        [Side::Back, Side::Body, Side::Front]
    };
    let mut shape = ShapeBuilder::new();
    for side in order {
        for piece in list.iter().filter(|p| p.side == side) {
            match piece.form {
                Form::Block { u, v, h } => {
                    let (ax, ay) = turn(u.0, v.0, w, l, rot);
                    let (bx, by) = turn(u.1, v.1, w, l, rot);
                    iso_box(
                        &mut shape,
                        (ax.min(bx), ax.max(bx)),
                        (ay.min(by), ay.max(by)),
                        (h.0 * STEP, h.1 * STEP),
                        piece.color,
                    );
                }
                Form::Ball { u, v, h, r } => {
                    let (x, y) = turn(u, v, w, l, rot);
                    let centre = point(x, y, h * STEP);
                    let radius = r * HALF_W;
                    shape.marble(centre, radius, radius * 0.85, piece.color);
                }
                Form::Dot { u, v, h, r } => {
                    let (x, y) = turn(u, v, w, l, rot);
                    let radius = r * HALF_W;
                    shape.ellipse(point(x, y, h * STEP), radius, radius * 0.5, piece.color);
                }
            }
        }
    }
    shape
}

/// One tile of a flat item (a rug, a floor tile): tile `(dx, dy)` of an item
/// `w` by `l` tiles on the floor, around that tile's centre.
pub fn flat_tile_shape(def: &ItemDef, w: i16, l: i16, dx: i16, dy: i16) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let up = 1.0;
    let corners = |inset: f32| {
        let (a, b) = (-0.5 + inset, 0.5 - inset);
        [
            point(a, a, up),
            point(b, a, up),
            point(b, b, up),
            point(a, b, up),
        ]
    };
    if def.key == "kleed" {
        shape.polygon(&corners(0.0), RUG);
        // A border along the outer edges of the rug.
        let t = 0.14;
        let edges = [
            (dx == 0, (-0.5, -0.5 + t), (-0.5, 0.5)),
            (dx == w - 1, (0.5 - t, 0.5), (-0.5, 0.5)),
            (dy == 0, (-0.5, 0.5), (-0.5, -0.5 + t)),
            (dy == l - 1, (-0.5, 0.5), (0.5 - t, 0.5)),
        ];
        for (on, (x0, x1), (y0, y1)) in edges {
            if on {
                shape.quad(
                    point(x0, y0, up),
                    point(x1, y0, up),
                    point(x1, y1, up),
                    point(x0, y1, up),
                    RUG_EDGE,
                );
            }
        }
    } else if def.key == "teleportplaat" {
        let centre = point(0.0, 0.0, up);
        shape.polygon(&corners(0.04), PLATE);
        shape.ellipse(centre, HALF_W * 0.8, HALF_H * 0.8, darker(GLOW, 0.3));
        shape.ellipse(centre, HALF_W * 0.6, HALF_H * 0.6, GLOW);
        shape.ellipse(centre, HALF_W * 0.3, HALF_H * 0.3, lighter(GLOW, 0.6));
    } else if def.key == "deurmat" {
        shape.polygon(&corners(0.06), darker(MAT, 0.2));
        shape.polygon(&corners(0.12), MAT);
        // Bristle stripes across the mat.
        for i in 0..3 {
            let y = -0.28 + 0.22 * i as f32;
            shape.quad(
                point(-0.3, y, up),
                point(0.3, y, up),
                point(0.3, y + 0.1, up),
                point(-0.3, y + 0.1, up),
                lighter(MAT, 0.3),
            );
        }
    } else {
        shape.polygon(&corners(0.02), darker(TILE, 0.15));
        shape.polygon(&corners(0.08), TILE);
        shape.polygon(&corners(0.3), lighter(TILE, 0.4));
    }
    shape
}

/// Whether an item is drawn flat, per tile.
pub fn is_flat(def: &ItemDef) -> bool {
    def.height == 0 && def.walkable
}

/// Marks every entity that draws spul.
#[derive(Component, Clone)]
pub struct SpulPiece;

/// Where to draw an item: its first tile at its height, at the depth of
/// its front tile, a little higher the higher it is stacked.
pub fn item_translation(item: &Item) -> Vec3 {
    let (w, l) = item.shape.size(item.rot);
    let front = TilePos::new(item.pos.x + w - 1, item.pos.y + l - 1);
    let mut at = tile_translation(item.pos, item.z, 0.0);
    at.z = tile_depth(front) + layer::ITEM + f32::from(item.z.max(0)) * 0.004;
    at
}

/// Spawns the entities that draw `item` of kind `def`, `lift` further to
/// the front than it belongs.
#[allow(clippy::too_many_arguments)]
pub fn spawn_item(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<ColorMaterial>,
    def: &ItemDef,
    item: &Item,
    state: u8,
    lift: f32,
    extra: impl Bundle + Clone,
) {
    let lift = Vec3::new(0.0, 0.0, lift);
    if is_flat(def) {
        let (w, l) = item.shape.size(item.rot);
        for tile in footprint(&item.shape, item.pos, item.rot) {
            let (dx, dy) = (tile.x - item.pos.x, tile.y - item.pos.y);
            let mesh = meshes.add(flat_tile_shape(def, w, l, dx, dy).build());
            commands.spawn((
                Mesh2d(mesh),
                MeshMaterial2d(material.clone()),
                Transform::from_translation(
                    tile_translation(
                        tile,
                        item.z,
                        layer::FLAT_SPUL + f32::from(item.z.max(0)) * 0.004,
                    ) + lift,
                ),
                extra.clone(),
            ));
        }
    } else {
        let mesh = meshes.add(item_shape(def, item.rot, state).build());
        commands.spawn((
            Mesh2d(mesh),
            MeshMaterial2d(material.clone()),
            Transform::from_translation(item_translation(item) + lift),
            extra,
        ));
    }
}

#[derive(Resource)]
struct SpulMaterial(Handle<ColorMaterial>);

/// Draws the spul of the current plek.
pub struct SpulPlugin;

impl Plugin for SpulPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_systems(Startup, make_material)
            .add_systems(Update, redraw_spul.in_set(room::RoomSystems::Views));
    }
}

fn make_material(mut commands: Commands, materials: Option<ResMut<Assets<ColorMaterial>>>) {
    if let Some(mut materials) = materials {
        commands.insert_resource(SpulMaterial(
            materials.add(ColorMaterial::from(Color::WHITE)),
        ));
    }
}

/// Draws all spul again whenever it changes. A plek holds at most a few
/// hundred items of a few dozen triangles, so this stays cheap.
fn redraw_spul(
    mut commands: Commands,
    spul: Res<RoomSpul>,
    current: Res<CurrentRoom>,
    pieces: Query<Entity, With<SpulPiece>>,
    material: Option<Res<SpulMaterial>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    if !spul.is_changed() && !current.is_changed() {
        return;
    }
    for piece in &pieces {
        commands.entity(piece).despawn();
    }
    let (Some(material), Some(mut meshes)) = (material, meshes) else {
        return;
    };
    for (id, item) in spul.furniture.iter() {
        let Some(def) = spul.defs.get(&id).and_then(|key| catalogue().get(key)) else {
            continue;
        };
        spawn_item(
            &mut commands,
            &mut meshes,
            &material.0,
            def,
            item,
            spul.state(id),
            0.0,
            SpulPiece,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_in_the_catalogue_has_a_drawing() {
        for def in catalogue().iter() {
            if is_flat(def) {
                let shape = flat_tile_shape(def, 2, 2, 0, 0);
                assert!(shape.triangle_count() >= 2, "{}", def.key);
            } else {
                assert!(
                    !pieces(&def.key, 0).is_empty(),
                    "{} has no drawing",
                    def.key
                );
                for rot in [0, 2, 4, 6] {
                    for state in [0, 1, 6, DICE_ROLLING] {
                        assert!(
                            item_shape(def, rot, state).triangle_count() >= 6,
                            "{}",
                            def.key
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn turning_keeps_pieces_on_the_footprint() {
        // Every corner of every block lands inside the turned footprint.
        for def in catalogue().iter() {
            let (w, l) = (f32::from(def.width), f32::from(def.length));
            for rot in [0u8, 2, 4, 6] {
                let (fw, fl) = if rot % 4 == 2 { (l, w) } else { (w, l) };
                for piece in pieces(&def.key, 0) {
                    if let Form::Block { u, v, .. } = piece.form {
                        for (pu, pv) in [(u.0, v.0), (u.1, v.1)] {
                            let (x, y) = turn(pu, pv, w, l, rot);
                            assert!(
                                (-0.5..=fw - 0.5).contains(&x) && (-0.5..=fl - 0.5).contains(&y),
                                "{} rot {rot}: ({x}, {y})",
                                def.key
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_lamp_and_the_dice_show_their_state() {
        let lamp = catalogue().get("lamp").expect("lamp");
        assert_ne!(
            item_shape(lamp, 0, 0).triangle_count(),
            item_shape(lamp, 0, 1).triangle_count(),
            "on looks different from off"
        );
        let dice = catalogue().get("dobbelsteen").expect("dice");
        let counts: Vec<usize> = (1..=6)
            .map(|n| item_shape(dice, 0, n).triangle_count())
            .collect();
        assert!(
            counts.windows(2).all(|w| w[0] < w[1]),
            "more pips: {counts:?}"
        );
        for n in 1..=6 {
            assert_eq!(pips(n).len(), usize::from(n));
        }
    }

    #[test]
    fn a_chair_back_faces_away_from_where_you_look() {
        // Rotation 0 looks towards +y, so the back is at small y.
        let (_, y) = turn(0.5, 0.18, 1.0, 1.0, 0);
        assert!(y < 0.0);
        // Rotation 2 looks towards -x, so the back is at large x.
        let (x, _) = turn(0.5, 0.18, 1.0, 1.0, 2);
        assert!(x > 0.0);
    }

    #[test]
    fn items_in_front_are_drawn_later() {
        let def = catalogue().get("tafel").expect("table");
        let at = |x, y, z| Item {
            shape: def.shape(),
            pos: TilePos::new(x, y),
            rot: 0,
            z,
        };
        let back = item_translation(&at(1, 1, 0));
        let front = item_translation(&at(2, 1, 0));
        let stacked = item_translation(&at(1, 1, 3));
        assert!(front.z > back.z);
        assert!(stacked.z > back.z);
        // But below an avatar standing on the next row.
        let avatar = tile_translation(TilePos::new(3, 3), 0, layer::AVATAR);
        assert!(avatar.z > back.z);
    }
}
