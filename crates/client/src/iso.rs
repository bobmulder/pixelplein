//! From the room grid to Bevy world space.
//!
//! `pixelplein-world` works in screen pixels with `y` growing downwards.
//! Bevy's 2D world has `y` growing upwards, so the client flips `y` and
//! keeps everything else: one world unit is one screen pixel at zoom 1.
//!
//! Draw order is the `z` of the translation. Everything on a tile is drawn
//! after every tile with a smaller `x + y` (the painter's order of 2:1
//! isometry); within a tile the floor comes first, then flat spul, the
//! hover marker, other spul and the avatar.

use bevy::math::{Vec2, Vec3};
use pixelplein_world::{Height, ScreenPos, TilePos, tile_to_screen};

/// `z` distance between two diagonal rows of tiles.
const ROW_DEPTH: f32 = 2.0;

/// Layers within one diagonal row, as offsets from the row's depth.
pub mod layer {
    pub const FLOOR: f32 = 0.0;
    /// A tile coloured in Kleurvlak.
    pub const COLOURED: f32 = 0.1;
    /// Flat spul you walk over, such as a rug.
    pub const FLAT_SPUL: f32 = 0.25;
    pub const MARKER: f32 = 0.5;
    /// Other spul, at the row of its front tile.
    pub const ITEM: f32 = 0.75;
    /// Someone sitting or lying on spul, in the row of its front tile:
    /// over the spul, under what of it stands on its near side.
    pub const SITTER: f32 = 0.9;
    /// The tall parts of spul on its near side, such as a backrest
    /// turned to the viewer: over who sits on it, under who stands in
    /// the same row beside it.
    pub const NEAR_SPUL: f32 = 0.95;
    pub const AVATAR: f32 = 1.0;
}

/// Walls stand behind every floor tile. Rooms are at most 128 by 128
/// tiles, so floors stay above `0` and below `ROW_DEPTH * 254 + 1`.
pub const WALL_DEPTH: f32 = -10.0;

/// Converts a `world` screen position to a Bevy world point.
pub fn screen_to_world(screen: ScreenPos) -> Vec2 {
    Vec2::new(screen.x, -screen.y)
}

/// Converts a Bevy world point to a `world` screen position.
pub fn world_to_screen(world: Vec2) -> ScreenPos {
    ScreenPos::new(world.x, -world.y)
}

/// Depth of the diagonal row `x + y`.
pub fn row_depth(row: i32) -> f32 {
    row as f32 * ROW_DEPTH
}

/// Depth of a tile's row.
pub fn tile_depth(pos: TilePos) -> f32 {
    row_depth(i32::from(pos.x) + i32::from(pos.y))
}

/// Where to put something standing on `pos` at height `z`, in `layer`.
pub fn tile_translation(pos: TilePos, z: Height, layer: f32) -> Vec3 {
    screen_to_world(tile_to_screen(pos, z)).extend(tile_depth(pos) + layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn y_is_flipped() {
        let t = tile_translation(TilePos::new(1, 0), 0, 0.0);
        assert_eq!(t.truncate(), Vec2::new(32.0, -16.0));
        let round = world_to_screen(screen_to_world(ScreenPos::new(3.0, 4.0)));
        assert_eq!(round, ScreenPos::new(3.0, 4.0));
    }

    #[test]
    fn tiles_in_front_are_drawn_later() {
        let back = tile_translation(TilePos::new(2, 2), 4, layer::AVATAR);
        let front = tile_translation(TilePos::new(3, 2), 0, layer::FLOOR);
        assert!(front.z > back.z);
        assert!(row_depth(0) > WALL_DEPTH);
    }
}
