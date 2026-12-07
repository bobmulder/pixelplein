//! Pure game logic for Pixelplein: room grid, height map, isometric
//! projection, pathfinding and item placement.
//!
//! This crate does no IO and has no async code, so everything in it can be
//! covered by plain unit tests. The real contents arrive in milestone M1.

/// Width of one floor tile on screen, in pixels (2:1 isometric projection).
pub const TILE_WIDTH: u32 = 64;

/// Height of one floor tile on screen, in pixels (2:1 isometric projection).
pub const TILE_HEIGHT: u32 = 32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_use_two_to_one_isometry() {
        assert_eq!(TILE_WIDTH, 2 * TILE_HEIGHT);
    }
}
