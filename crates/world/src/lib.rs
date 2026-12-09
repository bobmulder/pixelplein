//! Pure game logic for Pixelplein: room grid, height map, isometric
//! projection, pathfinding and the room simulation step.
//!
//! This crate does no IO and has no async code, so everything in it can be
//! covered by plain unit tests.
//!
//! # Heights
//!
//! Heights (`z`) are counted in **half steps**: a floor digit `n` in a layout
//! is a height of `2 * n` half steps. Items (later milestones) may stand at
//! half heights. On screen one half step is [`HALF_STEP_PIXELS`] pixels.

mod iso;
mod items;
mod layout;
mod path;
mod room;

pub use iso::{ScreenPos, screen_to_tile, tile_to_screen};
pub use items::{
    Floor, Furniture, Item, ItemShape, MAX_STACK_HEIGHT, PlaceError, footprint, front,
    valid_rotation,
};
pub use layout::{LayoutError, MAX_LAYOUT_SIZE, RoomLayout};
pub use path::{Terrain, can_step, find_path, neighbours};
pub use room::{
    Avatar, BalStap, DIAGONAL_PARTS, GLIJ_PARTS, Glij, Rolled, Room, RoomError, STRAIGHT_PARTS,
    Step, WALK_PARTS, roll_offset, step_parts,
};

/// Width of one floor tile on screen, in pixels (2:1 isometric projection).
pub const TILE_WIDTH: u32 = 64;

/// Height of one floor tile on screen, in pixels (2:1 isometric projection).
pub const TILE_HEIGHT: u32 = 32;

/// Screen pixels per half step of height.
pub const HALF_STEP_PIXELS: u32 = 16;

/// Height in half steps. See the crate docs.
pub type Height = i16;

/// The highest climb, in half steps, an avatar can make in one step (one
/// whole floor level). Going down has no limit.
pub const MAX_STEP_UP: Height = 2;

/// A tile on the room grid. `x` grows to the bottom right of the screen, `y`
/// to the bottom left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TilePos {
    pub x: i16,
    pub y: i16,
}

impl TilePos {
    pub const fn new(x: i16, y: i16) -> Self {
        Self { x, y }
    }

    /// The tile `dx, dy` away, or `None` if that leaves the `i16` range.
    pub fn offset(self, dx: i16, dy: i16) -> Option<Self> {
        Some(Self::new(self.x.checked_add(dx)?, self.y.checked_add(dy)?))
    }

    /// Whether `other` is one of the eight neighbours of this tile.
    pub fn is_adjacent(self, other: Self) -> bool {
        let dx = (i32::from(self.x) - i32::from(other.x)).abs();
        let dy = (i32::from(self.y) - i32::from(other.y)).abs();
        dx <= 1 && dy <= 1 && (dx, dy) != (0, 0)
    }
}

impl std::fmt::Display for TilePos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_use_two_to_one_isometry() {
        assert_eq!(TILE_WIDTH, 2 * TILE_HEIGHT);
        assert_eq!(TILE_HEIGHT, 2 * HALF_STEP_PIXELS);
    }

    #[test]
    fn adjacency_covers_eight_neighbours() {
        let p = TilePos::new(3, 3);
        let count = (2..=4)
            .flat_map(|x| (2..=4).map(move |y| TilePos::new(x, y)))
            .filter(|&q| p.is_adjacent(q))
            .count();
        assert_eq!(count, 8);
        assert!(!p.is_adjacent(p));
        assert!(!p.is_adjacent(TilePos::new(5, 3)));
    }

    #[test]
    fn offset_does_not_overflow() {
        assert_eq!(TilePos::new(i16::MAX, 0).offset(1, 0), None);
        assert_eq!(TilePos::new(1, 1).offset(-1, 1), Some(TilePos::new(0, 2)));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn tile_pos_serializes_as_object() -> Result<(), serde_json::Error> {
        let json = serde_json::to_string(&TilePos::new(5, -7))?;
        assert_eq!(json, r#"{"x":5,"y":-7}"#);
        assert_eq!(serde_json::from_str::<TilePos>(&json)?, TilePos::new(5, -7));
        Ok(())
    }
}
