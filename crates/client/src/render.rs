//! Draws the room: floor slabs with two by two flat squares per tile;
//! half-high walls with a baseboard, a flat panel per tile and a light cap
//! along the two back edges; the door and the hover marker. Everything is
//! built from flat-coloured meshes in the style "Grote koppen" (design
//! 2.2): flat tones only, no seams, no light lines.

use bevy::prelude::*;
use pixelplein_protocol::FloorEdge;
use pixelplein_world::{HALF_STEP_PIXELS, Height, RoomLayout, TILE_HEIGHT, TILE_WIDTH, TilePos};

use crate::bekleding;
use crate::input::HoveredTile;
use crate::iso::{WALL_DEPTH, layer, tile_translation};
use crate::palette;
use crate::room::{self, CurrentRoom, PlekDetails};
use crate::shape::ShapeBuilder;

const HALF_W: f32 = (TILE_WIDTH / 2) as f32;
const HALF_H: f32 = (TILE_HEIGHT / 2) as f32;
const STEP: f32 = HALF_STEP_PIXELS as f32;

/// Thickness of the floor slab below a tile at height 0, as most plekken
/// have it.
pub const SLAB: f32 = 8.0;

/// Thickness of the floor slab for the edge the owner chose.
pub fn slab(edge: FloorEdge) -> f32 {
    match edge {
        FloorEdge::None => 0.0,
        FloorEdge::Thin => 4.0,
        FloorEdge::Normal => SLAB,
        FloorEdge::Thick => 20.0,
    }
}
/// Height of the walls above the highest floor.
const WALL_HEIGHT: f32 = 96.0;
/// The lighter cap along the top of a wall.
const WALL_BAND: f32 = 5.0;
/// The baseboard along the bottom of a wall.
const PLINTH: f32 = 8.0;
/// The panel on a wall: from and to this high, inset this much of a tile.
const PANEL: (f32, f32) = (14.0, 38.0);
const PANEL_INSET: f32 = 0.12;
/// Height of the door opening.
const DOOR_HEIGHT: f32 = 50.0;

/// How much lower the water lies than the edge of the pool.
pub const WATER_SINK: f32 = 7.0;
const WATER: Color = Color::srgb(0.478, 0.765, 0.898);
const WATER_LIGHT: Color = Color::srgb(0.561, 0.816, 0.925);
const GLINT: Color = Color::srgb(0.839, 0.949, 0.980);
/// The inside walls of the pool, under the edge: light tiles.
const POOL_WALL_LEFT: Color = Color::srgb(0.749, 0.878, 0.961);
const POOL_WALL_RIGHT: Color = Color::srgb(0.843, 0.925, 0.973);

/// Corners of a tile's top face around its centre, in world space (`y` up):
/// top, right, bottom, left.
pub fn diamond(scale: f32) -> [Vec2; 4] {
    [
        Vec2::new(0.0, HALF_H * scale),
        Vec2::new(HALF_W * scale, 0.0),
        Vec2::new(0.0, -HALF_H * scale),
        Vec2::new(-HALF_W * scale, 0.0),
    ]
}

/// A floor tile at height `z`: a top face of two by two flat squares in
/// two tones, and the two front sides of its slab, reaching down to height
/// 0 and `slab` below it. Every `odd` tile (by `x + y`) starts with the
/// other tone, so the squares run on across tiles.
pub fn floor_tile_mesh(
    z: Height,
    odd: bool,
    colours: &palette::FloorColours,
    slab: f32,
) -> ShapeBuilder {
    floor_tile_mesh_at(z, TilePos::new(i16::from(odd), 0), 0, colours, slab)
}

/// A floor tile at `pos` and height `z` with vloerpatroon `pattern` (see
/// [`bekleding::vloer`]) on top and the two front sides of its slab, which
/// reaches `slab` below height 0.
pub fn floor_tile_mesh_at(
    z: Height,
    pos: TilePos,
    pattern: u8,
    colours: &palette::FloorColours,
    slab: f32,
) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let [top, right, bottom, left] = diamond(1.0);
    let down = Vec2::new(0.0, -(slab + f32::from(z.max(0)) * STEP));
    shape.quad(left, bottom, bottom + down, left + down, colours.side_left);
    shape.quad(
        bottom,
        right,
        right + down,
        bottom + down,
        colours.side_right,
    );
    // Corners of the top face: `at(u, v)` with `u` towards the right corner
    // and `v` towards the left, from the top corner.
    let at = |u: f32, v: f32| top + (right - top) * u + (left - top) * v;
    bekleding::vloer(
        &mut shape,
        at,
        i32::from(pos.x),
        i32::from(pos.y),
        pattern,
        colours,
    );
    shape
}

/// A water tile at height `z`: the slab sides of a floor tile, the
/// water [`WATER_SINK`] lower than the floor around it, and the pool's
/// inside wall along each back edge whose neighbour is no water. The
/// floor in front covers the lower front edges, so the water looks
/// sunken. `light` tiles are a tone lighter, `glint` ones catch the sun.
pub fn water_tile_mesh(
    z: Height,
    inside: Walls,
    light: bool,
    glint: bool,
    slab: f32,
) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let [top, right, bottom, left] = diamond(1.0);
    let down = Vec2::new(0.0, -(slab + f32::from(z.max(0)) * STEP));
    let sink = Vec2::new(0.0, -WATER_SINK);
    shape.quad(left, bottom, bottom + down, left + down, POOL_WALL_LEFT);
    shape.quad(bottom, right, right + down, bottom + down, POOL_WALL_RIGHT);
    shape.quad(
        top + sink,
        right + sink,
        bottom + sink,
        left + sink,
        if light { WATER_LIGHT } else { WATER },
    );
    if glint {
        let c = sink + Vec2::new(-4.0, 2.0);
        shape.quad(
            c + Vec2::new(-7.0, 0.0),
            c + Vec2::new(0.0, 1.5),
            c + Vec2::new(7.0, 0.0),
            c + Vec2::new(0.0, -1.5),
            GLINT,
        );
    }
    if inside.left {
        shape.quad(left, top, top + sink, left + sink, POOL_WALL_LEFT);
    }
    if inside.right {
        shape.quad(top, right, right + sink, top + sink, POOL_WALL_RIGHT);
    }
    shape
}

/// Which back edges of a tile have a wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Walls {
    /// The edge towards `x - 1` (top left on screen).
    pub left: bool,
    /// The edge towards `y - 1` (top right on screen).
    pub right: bool,
}

/// A tile gets a wall on its top-left edge when it is the first tile of its
/// row, and on its top-right edge when it is the first of its column. That
/// puts walls along the whole back of any room shape.
pub fn walls_for(layout: &RoomLayout, pos: TilePos) -> Walls {
    let (left, right) = layout.walls(pos);
    Walls { left, right }
}

/// The walls of a tile at height `z`, as tall as needed for their tops to
/// line up at [`WALL_HEIGHT`] above `max_z`: the face, a baseboard, a flat
/// panel a tone darker and a light cap. The right side is a shade darker.
pub fn wall_mesh(
    walls: Walls,
    z: Height,
    max_z: Height,
    colours: &palette::WallColours,
) -> ShapeBuilder {
    wall_mesh_with(walls, z, max_z, 0, colours)
}

/// [`wall_mesh`] with behang `pattern` (see [`bekleding::behang`]) instead
/// of the panel.
pub fn wall_mesh_with(
    walls: Walls,
    z: Height,
    max_z: Height,
    pattern: u8,
    colours: &palette::WallColours,
) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let [top, right, _, left] = diamond(1.0);
    let height = WALL_HEIGHT + f32::from(max_z - z) * STEP;
    let body = Vec2::new(0.0, height - WALL_BAND);
    let full = Vec2::new(0.0, height);
    let plinth = Vec2::new(0.0, PLINTH);
    let (p0, p1) = (Vec2::new(0.0, PANEL.0), Vec2::new(0.0, PANEL.1));
    let mut side = |a: Vec2, b: Vec2, face: Color, base: Color, panel: Color, cap: Color| {
        shape.quad(a, b, b + body, a + body, face);
        if !bekleding::behang(&mut shape, a, b, PLINTH, body.y, pattern, face) {
            let (pa, pb) = (a.lerp(b, PANEL_INSET), a.lerp(b, 1.0 - PANEL_INSET));
            shape.quad(pa + p0, pb + p0, pb + p1, pa + p1, panel);
        }
        shape.quad(a, b, b + plinth, a + plinth, base);
        shape.quad(a + body, b + body, b + full, a + full, cap);
    };
    if walls.left {
        side(
            left,
            top,
            colours.left,
            colours.plinth_left,
            colours.seam_left,
            colours.top,
        );
    }
    if walls.right {
        side(
            top,
            right,
            colours.right,
            colours.plinth_right,
            colours.seam_right,
            colours.edge,
        );
    }
    shape
}

/// The door opening in the wall on the door tile's top-left (or, if that
/// side is open floor, top-right) edge: a dark frame around a plum opening.
pub fn door_mesh(walls: Walls, colours: &palette::WallColours) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let [top, right, _, left] = diamond(1.0);
    let (a, b) = if walls.left || !walls.right {
        (left, top)
    } else {
        (top, right)
    };
    let (a, b) = (a.lerp(b, 0.15), a.lerp(b, 0.85));
    let up = Vec2::new(0.0, DOOR_HEIGHT);
    shape.quad(a, b, b + up, a + up, colours.edge);
    let (ia, ib) = (a.lerp(b, 0.08), a.lerp(b, 0.92));
    let inner = Vec2::new(0.0, DOOR_HEIGHT - 3.0);
    shape.quad(ia, ib, ib + inner, ia + inner, palette::DOOR);
    shape
}

/// An orange ring around a tile, for the tile under the cursor.
pub fn marker_mesh() -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let outer = diamond(1.0);
    let inner = diamond(0.86);
    for i in 0..4 {
        let j = (i + 1) % 4;
        shape.quad(outer[i], outer[j], inner[j], inner[i], palette::ACCENT);
    }
    shape
}

/// Marks every entity that belongs to the drawn room.
#[derive(Component)]
pub struct RoomPiece;

/// The hover marker.
#[derive(Component)]
pub struct HoverMarker;

/// Draws the room and the hover marker.
pub struct IsoRenderPlugin;

impl Plugin for IsoRenderPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_systems(Startup, spawn_marker).add_systems(
            Update,
            (rebuild_room, move_marker, bekleding::teken_uitzicht).in_set(room::RoomSystems::Views),
        );
    }
}

/// Wat de vloer en muren bepaalt: muurkleur, vloerkleur, muren verborgen,
/// vloerrand, behang en vloerpatroon. Verandert er iets, dan tekenen we opnieuw.
type Getekend = (u8, u8, bool, FloorEdge, u8, u8);

/// Draws the floor and walls of the current plek again whenever it changes.
fn rebuild_room(
    mut commands: Commands,
    current: Res<CurrentRoom>,
    details: Res<PlekDetails>,
    mut drawn: Local<Option<Getekend>>,
    pieces: Query<Entity, With<RoomPiece>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let info = &details.info;
    let options = &info.options;
    let look = (
        info.wall,
        info.floor,
        options.hide_walls,
        options.edge,
        info.wall_pattern,
        info.floor_pattern,
    );
    if !current.is_changed() && *drawn == Some(look) {
        return;
    }
    *drawn = Some(look);
    let slab = slab(options.edge);
    let floor_colours = palette::floor_colours(info.floor);
    let wall_colours = palette::wall_colours(info.wall);
    for piece in &pieces {
        commands.entity(piece).despawn();
    }
    let Some(layout) = &current.layout else {
        return;
    };
    // Colours live in the vertices, so one white material draws everything.
    let white = materials.add(ColorMaterial::from(Color::WHITE));
    let max_z = layout.tiles().map(|(_, z)| z).max().unwrap_or(0);

    for (pos, z) in layout.tiles() {
        let mesh = if layout.is_water(pos) {
            let dry = |x: i32, y: i32| {
                x < 0 || y < 0 || !layout.is_water(TilePos::new(x as i16, y as i16))
            };
            let (x, y) = (i32::from(pos.x), i32::from(pos.y));
            let inside = Walls {
                left: dry(x - 1, y),
                right: dry(x, y - 1),
            };
            let glint = (x * 7 + y * 3) % 5 == 0;
            meshes.add(water_tile_mesh(z, inside, (x * 3 + y) % 5 == 0, glint, slab).build())
        } else {
            meshes.add(floor_tile_mesh_at(z, pos, info.floor_pattern, &floor_colours, slab).build())
        };
        commands.spawn((
            RoomPiece,
            Mesh2d(mesh),
            MeshMaterial2d(white.clone()),
            Transform::from_translation(tile_translation(pos, z, layer::FLOOR)),
        ));

        let walls = walls_for(layout, pos);
        if walls != Walls::default() && !look.2 {
            let mut at = tile_translation(pos, z, 0.0);
            at.z = WALL_DEPTH;
            commands.spawn((
                RoomPiece,
                Mesh2d(meshes.add(
                    wall_mesh_with(walls, z, max_z, info.wall_pattern, &wall_colours).build(),
                )),
                MeshMaterial2d(white.clone()),
                Transform::from_translation(at),
            ));
            if pos == layout.door() {
                at.z = WALL_DEPTH + 0.5;
                commands.spawn((
                    RoomPiece,
                    Mesh2d(meshes.add(door_mesh(walls, &wall_colours).build())),
                    MeshMaterial2d(white.clone()),
                    Transform::from_translation(at),
                ));
            }
        }
    }
}

fn spawn_marker(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn((
        HoverMarker,
        Mesh2d(meshes.add(marker_mesh().build())),
        MeshMaterial2d(materials.add(ColorMaterial::from(Color::WHITE))),
        Transform::default(),
        Visibility::Hidden,
    ));
}

fn move_marker(
    hovered: Res<HoveredTile>,
    current: Res<CurrentRoom>,
    mut markers: Query<(&mut Transform, &mut Visibility), With<HoverMarker>>,
) {
    if !hovered.is_changed() && !current.is_changed() {
        return;
    }
    let layout = current.layout.as_ref();
    for (mut transform, mut visibility) in &mut markers {
        match hovered
            .0
            .and_then(|pos| layout?.height(pos).map(|z| (pos, z)))
        {
            Some((pos, z)) => {
                transform.translation = tile_translation(pos, z, layer::MARKER);
                *visibility = Visibility::Visible;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offline::DEMO_LAYOUT;

    #[test]
    fn walls_run_along_the_back() {
        let layout = RoomLayout::parse(DEMO_LAYOUT).expect("demo layout parses");
        // The back corner has both walls.
        assert_eq!(
            walls_for(&layout, TilePos::new(0, 0)),
            Walls {
                left: true,
                right: true
            }
        );
        // The back row has right walls only, the first column left walls only.
        assert_eq!(
            walls_for(&layout, TilePos::new(5, 0)),
            Walls {
                left: false,
                right: true
            }
        );
        assert_eq!(
            walls_for(&layout, TilePos::new(0, 6)),
            Walls {
                left: true,
                right: false
            }
        );
        // The door is in the left wall.
        assert!(walls_for(&layout, layout.door()).left);
        // Inside the room, next to the hole: no walls.
        assert_eq!(walls_for(&layout, TilePos::new(6, 6)), Walls::default());
        assert_eq!(walls_for(&layout, TilePos::new(4, 7)), Walls::default());
    }

    #[test]
    fn the_edge_under_the_floor_grows_from_none_to_thick() {
        let slabs: Vec<f32> = FloorEdge::ALL.into_iter().map(slab).collect();
        assert_eq!(slabs[0], 0.0);
        assert!(slabs.windows(2).all(|w| w[0] < w[1]), "{slabs:?}");
        assert_eq!(slab(FloorEdge::default()), SLAB);
    }

    #[test]
    fn meshes_have_the_expected_faces() {
        // Two sides and four squares on top: 6 quads.
        assert_eq!(
            floor_tile_mesh(0, false, &palette::floor_colours(0), SLAB).triangle_count(),
            12
        );
        let both = Walls {
            left: true,
            right: true,
        };
        assert_eq!(
            wall_mesh(both, 0, 2, &palette::wall_colours(3)).triangle_count(),
            16
        );
        assert_eq!(
            wall_mesh(Walls::default(), 0, 0, &palette::wall_colours(0)).triangle_count(),
            0
        );
        assert_eq!(
            door_mesh(both, &palette::wall_colours(0)).triangle_count(),
            4
        );
        assert_eq!(marker_mesh().triangle_count(), 8);
    }
}
