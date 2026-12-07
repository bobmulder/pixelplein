//! Isometric projection between the tile grid and screen pixels.
//!
//! The screen position of a tile is the centre of its top face. Screen `y`
//! grows downwards; a higher tile is drawn higher up (smaller `y`).

use crate::{HALF_STEP_PIXELS, Height, TILE_HEIGHT, TILE_WIDTH, TilePos};

/// A point on screen, in pixels, relative to the centre of tile (0, 0) at
/// height 0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenPos {
    pub x: f32,
    pub y: f32,
}

impl ScreenPos {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

const HALF_W: f32 = (TILE_WIDTH / 2) as f32;
const HALF_H: f32 = (TILE_HEIGHT / 2) as f32;
const STEP: f32 = HALF_STEP_PIXELS as f32;

/// Centre of the top face of `pos` at height `z` (half steps):
/// `sx = (x - y) * 32`, `sy = (x + y) * 16 - z * 16`.
pub fn tile_to_screen(pos: TilePos, z: Height) -> ScreenPos {
    let (x, y) = (f32::from(pos.x), f32::from(pos.y));
    ScreenPos::new((x - y) * HALF_W, (x + y) * HALF_H - f32::from(z) * STEP)
}

/// The tile whose diamond at height `z` contains `screen`, the inverse of
/// [`tile_to_screen`]. Points on an edge between two diamonds go to the tile
/// with the larger coordinate. Returns `None` outside the `i16` range.
///
/// Picking a tile in a room with height differences, where a high tile can
/// hide one behind it, is [`crate::RoomLayout::pick`].
pub fn screen_to_tile(screen: ScreenPos, z: Height) -> Option<TilePos> {
    let u = screen.x / HALF_W;
    let v = (screen.y + f32::from(z) * STEP) / HALF_H;
    // u = x - y and v = x + y, so x = (u + v) / 2 and y = (v - u) / 2.
    let x = ((u + v) / 2.0 + 0.5).floor();
    let y = ((v - u) / 2.0 + 0.5).floor();
    let range = f32::from(i16::MIN)..=f32::from(i16::MAX);
    if !range.contains(&x) || !range.contains(&y) {
        return None;
    }
    // In range and integral, so the cast is exact.
    #[allow(clippy::cast_possible_truncation)]
    Some(TilePos::new(x as i16, y as i16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn origin_and_axes() {
        assert_eq!(
            tile_to_screen(TilePos::new(0, 0), 0),
            ScreenPos::new(0.0, 0.0)
        );
        assert_eq!(
            tile_to_screen(TilePos::new(1, 0), 0),
            ScreenPos::new(32.0, 16.0)
        );
        assert_eq!(
            tile_to_screen(TilePos::new(0, 1), 0),
            ScreenPos::new(-32.0, 16.0)
        );
        // One whole level (two half steps) lifts a tile by a full tile height.
        assert_eq!(
            tile_to_screen(TilePos::new(0, 0), 2),
            ScreenPos::new(0.0, -32.0)
        );
    }

    #[test]
    fn corners_of_a_diamond_pick_that_tile() {
        let pos = TilePos::new(4, 7);
        let c = tile_to_screen(pos, 0);
        // Just inside each of the four corners.
        for (dx, dy) in [(31.0, 0.0), (-31.0, 0.0), (0.0, 15.0), (0.0, -15.0)] {
            assert_eq!(
                screen_to_tile(ScreenPos::new(c.x + dx, c.y + dy), 0),
                Some(pos)
            );
        }
        // Just outside: the neighbours.
        assert_eq!(
            screen_to_tile(ScreenPos::new(c.x, c.y + 17.0), 0),
            Some(TilePos::new(5, 8))
        );
        assert_eq!(
            screen_to_tile(ScreenPos::new(c.x + 33.0, c.y), 0),
            Some(TilePos::new(5, 6))
        );
    }

    #[test]
    fn far_away_points_have_no_tile() {
        assert_eq!(screen_to_tile(ScreenPos::new(0.0, 1.0e9), 0), None);
    }

    proptest! {
        /// Round trip: tile -> screen -> tile.
        #[test]
        fn tile_screen_round_trip(x in -1000i16..1000, y in -1000i16..1000, z in -20i16..40) {
            let pos = TilePos::new(x, y);
            prop_assert_eq!(screen_to_tile(tile_to_screen(pos, z), z), Some(pos));
        }

        /// Round trip for clicks: any point inside a diamond picks that tile,
        /// and that tile's centre lies within half a tile of the click.
        #[test]
        fn click_inside_diamond(
            x in -500i16..500, y in -500i16..500, z in 0i16..20,
            u in -0.49f32..0.49, v in -0.49f32..0.49,
        ) {
            let c = tile_to_screen(TilePos::new(x, y), z);
            let click = ScreenPos::new(c.x + (u - v) * HALF_W, c.y + (u + v) * HALF_H);
            let tile = screen_to_tile(click, z);
            prop_assert_eq!(tile, Some(TilePos::new(x, y)));
        }
    }
}
