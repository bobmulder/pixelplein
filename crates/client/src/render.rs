//! Draws the room: pastel floor slabs in a soft chequerboard, each tile
//! with a light rim on its back edges and a seam on its front edges;
//! half-high walls with a baseboard, a seam per tile and a cap along the
//! two back edges; the door and the hover marker. Everything is built from
//! flat-coloured meshes (design 2.2, style "Zondagmiddag"); the camera
//! renders them on a pixel grid, so the one-pixel lines stay crisp.

use bevy::prelude::*;
use pixelplein_world::{HALF_STEP_PIXELS, Height, RoomLayout, TILE_HEIGHT, TILE_WIDTH, TilePos};

use crate::input::HoveredTile;
use crate::iso::{WALL_DEPTH, layer, tile_translation};
use crate::palette;
use crate::room::{self, CurrentRoom, PlekDetails};
use crate::shape::ShapeBuilder;

const HALF_W: f32 = (TILE_WIDTH / 2) as f32;
const HALF_H: f32 = (TILE_HEIGHT / 2) as f32;
const STEP: f32 = HALF_STEP_PIXELS as f32;

/// Thickness of the floor slab below a tile at height 0.
const SLAB: f32 = 8.0;
/// Height of the walls above the highest floor.
const WALL_HEIGHT: f32 = 96.0;
/// The lighter cap along the top of a wall.
const WALL_BAND: f32 = 4.0;
/// The baseboard along the bottom of a wall.
const PLINTH: f32 = 10.0;
/// One pixel up, down and sideways.
const UP: Vec2 = Vec2::new(0.0, 1.0);
const DOWN: Vec2 = Vec2::new(0.0, -1.0);
const RIGHT: Vec2 = Vec2::new(1.0, 0.0);
/// Height of the door opening.
const DOOR_HEIGHT: f32 = 50.0;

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

/// A floor tile at height `z`: a top face with a light rim along its back
/// edges and a seam along its front edges, and the two front sides of its
/// slab, reaching down to height 0. Every `odd` tile (by `x + y`) is a
/// touch darker, for a soft chequerboard.
pub fn floor_tile_mesh(z: Height, odd: bool, colours: &palette::FloorColours) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let [top, right, bottom, left] = diamond(1.0);
    let down = Vec2::new(0.0, -(SLAB + f32::from(z.max(0)) * STEP));
    shape.quad(left, bottom, bottom + down, left + down, colours.side_left);
    shape.quad(
        bottom,
        right,
        right + down,
        bottom + down,
        colours.side_right,
    );
    shape.line(left + down, bottom + down, UP, colours.edge);
    shape.line(bottom + down, right + down, UP, colours.edge);

    let face = if odd { colours.checker } else { colours.top };
    shape.polygon(&[top, right, bottom, left], face);
    shape.line(left, bottom, UP, colours.grid);
    shape.line(bottom, right, UP, colours.grid);
    shape.line(top, left, DOWN, colours.highlight);
    shape.line(top, right, DOWN, colours.highlight);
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
    if !layout.is_tile(pos) {
        return Walls::default();
    }
    Walls {
        left: (0..pos.x).all(|x| !layout.is_tile(TilePos::new(x, pos.y))),
        right: (0..pos.y).all(|y| !layout.is_tile(TilePos::new(pos.x, y))),
    }
}

/// The walls of a tile at height `z`, as tall as needed for their tops to
/// line up at [`WALL_HEIGHT`] above `max_z`: the face, a baseboard, a seam
/// where the tile starts and a light cap with a dark line on top.
pub fn wall_mesh(
    walls: Walls,
    z: Height,
    max_z: Height,
    colours: &palette::WallColours,
) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let [top, right, _, left] = diamond(1.0);
    let height = WALL_HEIGHT + f32::from(max_z - z) * STEP;
    let body = Vec2::new(0.0, height - WALL_BAND);
    let full = Vec2::new(0.0, height);
    let plinth = Vec2::new(0.0, PLINTH);
    let mut panel = |a: Vec2, b: Vec2, face: Color, base: Color, seam: Color| {
        shape.quad(a, b, b + body, a + body, face);
        shape.quad(a, b, b + plinth, a + plinth, base);
        shape.line(a + plinth, b + plinth, UP, palette::darker(base, 0.2));
        shape.line(a + plinth + UP, a + body, RIGHT, seam);
        shape.quad(a + body, b + body, b + full, a + full, colours.top);
        shape.line(a + full, b + full, UP, colours.edge);
    };
    if walls.left {
        panel(
            left,
            top,
            colours.left,
            colours.plinth_left,
            colours.seam_left,
        );
    }
    if walls.right {
        panel(
            top,
            right,
            colours.right,
            colours.plinth_right,
            colours.seam_right,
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
            (rebuild_room, move_marker).in_set(room::RoomSystems::Views),
        );
    }
}

/// Draws the floor and walls of the current plek again whenever it changes.
fn rebuild_room(
    mut commands: Commands,
    current: Res<CurrentRoom>,
    details: Res<PlekDetails>,
    mut drawn: Local<Option<(u8, u8)>>,
    pieces: Query<Entity, With<RoomPiece>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let colours = (details.info.wall, details.info.floor);
    if !current.is_changed() && *drawn == Some(colours) {
        return;
    }
    *drawn = Some(colours);
    let floor_colours = palette::floor_colours(colours.1);
    let wall_colours = palette::wall_colours(colours.0);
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
        let odd = (i32::from(pos.x) + i32::from(pos.y)) % 2 == 1;
        let mesh = meshes.add(floor_tile_mesh(z, odd, &floor_colours).build());
        commands.spawn((
            RoomPiece,
            Mesh2d(mesh),
            MeshMaterial2d(white.clone()),
            Transform::from_translation(tile_translation(pos, z, layer::FLOOR)),
        ));

        let walls = walls_for(layout, pos);
        if walls != Walls::default() {
            let mut at = tile_translation(pos, z, 0.0);
            at.z = WALL_DEPTH;
            commands.spawn((
                RoomPiece,
                Mesh2d(meshes.add(wall_mesh(walls, z, max_z, &wall_colours).build())),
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
    fn meshes_have_the_expected_faces() {
        // Two sides, two slab edges, the top, two seams, two rims: 9 quads.
        assert_eq!(
            floor_tile_mesh(0, false, &palette::floor_colours(0)).triangle_count(),
            18
        );
        let both = Walls {
            left: true,
            right: true,
        };
        assert_eq!(
            wall_mesh(both, 0, 2, &palette::wall_colours(3)).triangle_count(),
            24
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
