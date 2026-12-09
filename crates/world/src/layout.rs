//! Room floor plans, read from a text grid.
//!
//! ```text
//! xxxxxx
//! x00000
//! x00000
//! x00111
//! d00111
//! ```
//!
//! Each character is one tile: `x` is no tile, `0`–`9` is a floor at that
//! level, `d` is the door (at level 0), `w` is water (at level 0: only
//! avatars that may swim go in). Row `r`, column `c` is tile
//! `x = c, y = r`. Rows may have different lengths; missing tiles count as
//! `x`. Leading and trailing blank lines and trailing spaces are ignored.

use std::collections::VecDeque;
use std::fmt;

use crate::iso::{ScreenPos, tile_to_screen};
use crate::path::{Terrain, neighbours};
use crate::{Height, TILE_HEIGHT, TILE_WIDTH, TilePos};

/// Largest width and depth of a layout, in tiles.
pub const MAX_LAYOUT_SIZE: usize = 128;

/// Why a layout text was refused. Positions are tile positions (`x` =
/// column, `y` = row, both from 0, rows counted from the first non-blank
/// line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// The text has no rows.
    Empty,
    /// The layout is wider or deeper than [`MAX_LAYOUT_SIZE`].
    TooLarge { width: usize, depth: usize },
    /// A character that is not `x`, `0`–`9`, `d` or `w`.
    InvalidChar { pos: TilePos, ch: char },
    /// There is no door.
    NoDoor,
    /// There is more than one door.
    MultipleDoors { first: TilePos, second: TilePos },
    /// A floor tile that cannot be reached by walking from the door.
    Unreachable { pos: TilePos },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "layout is empty"),
            Self::TooLarge { width, depth } => write!(
                f,
                "layout is {width}x{depth} tiles, the maximum is {MAX_LAYOUT_SIZE}x{MAX_LAYOUT_SIZE}"
            ),
            Self::InvalidChar { pos, ch } => write!(f, "invalid character {ch:?} at {pos}"),
            Self::NoDoor => write!(f, "layout has no door"),
            Self::MultipleDoors { first, second } => {
                write!(f, "layout has more than one door: {first} and {second}")
            }
            Self::Unreachable { pos } => write!(f, "tile {pos} cannot be reached from the door"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// A validated floor plan: a height per tile, one door, every tile reachable
/// from the door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomLayout {
    width: i16,
    depth: i16,
    /// Row-major heights in half steps; `None` is no tile.
    tiles: Vec<Option<Height>>,
    /// Row-major: whether the tile is water.
    water: Vec<bool>,
    door: TilePos,
}

impl RoomLayout {
    /// Reads and validates a layout. See the module docs for the format.
    pub fn parse(text: &str) -> Result<Self, LayoutError> {
        let layout = Self::parse_with_islands(text)?;
        if let Some(pos) = layout.first_unreachable() {
            return Err(LayoutError::Unreachable { pos });
        }
        Ok(layout)
    }

    /// Like [`RoomLayout::parse`], but parts that cannot be reached from
    /// the door by walking are allowed: an owner connects them with
    /// teleport plates. Still exactly one door.
    pub fn parse_with_islands(text: &str) -> Result<Self, LayoutError> {
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
        let first = lines.iter().position(|l| !l.is_empty());
        let last = lines.iter().rposition(|l| !l.is_empty());
        let rows = match (first, last) {
            (Some(a), Some(b)) => &lines[a..=b],
            _ => return Err(LayoutError::Empty),
        };

        let width = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        let depth = rows.len();
        if width > MAX_LAYOUT_SIZE || depth > MAX_LAYOUT_SIZE {
            return Err(LayoutError::TooLarge { width, depth });
        }
        // Both are at most MAX_LAYOUT_SIZE, so they fit in i16.
        let (w, d) = (to_i16(width), to_i16(depth));

        let mut tiles = vec![None; width * depth];
        let mut water = vec![false; width * depth];
        let mut door: Option<TilePos> = None;
        for (row, line) in rows.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                let pos = TilePos::new(to_i16(col), to_i16(row));
                let tile = match ch {
                    'x' | 'X' => None,
                    'd' | 'D' => {
                        if let Some(first) = door {
                            return Err(LayoutError::MultipleDoors { first, second: pos });
                        }
                        door = Some(pos);
                        Some(0)
                    }
                    '0'..='9' => ch.to_digit(10).map(|n| to_i16(n as usize) * 2),
                    'w' | 'W' => {
                        water[row * width + col] = true;
                        Some(0)
                    }
                    _ => return Err(LayoutError::InvalidChar { pos, ch }),
                };
                tiles[row * width + col] = tile;
            }
        }
        let door = door.ok_or(LayoutError::NoDoor)?;

        let layout = Self {
            width: w,
            depth: d,
            tiles,
            water,
            door,
        };
        Ok(layout)
    }

    /// Whether every floor tile can be reached from the door by walking.
    pub fn all_reachable(&self) -> bool {
        self.first_unreachable().is_none()
    }

    /// Number of columns (`x` runs from 0 to `width - 1`).
    pub fn width(&self) -> i16 {
        self.width
    }

    /// Number of rows (`y` runs from 0 to `depth - 1`).
    pub fn depth(&self) -> i16 {
        self.depth
    }

    /// Where avatars enter the room.
    pub fn door(&self) -> TilePos {
        self.door
    }

    /// Height of the floor at `pos` in half steps, or `None` if there is no
    /// tile there.
    pub fn height(&self, pos: TilePos) -> Option<Height> {
        self.index(pos).and_then(|i| self.tiles[i])
    }

    /// Whether `pos` is a floor tile.
    pub fn is_tile(&self, pos: TilePos) -> bool {
        self.height(pos).is_some()
    }

    /// Whether `pos` is water: a tile only avatars that may swim go on.
    pub fn is_water(&self, pos: TilePos) -> bool {
        self.index(pos).is_some_and(|i| self.water[i])
    }

    /// Whether the layout has any water.
    pub fn has_water(&self) -> bool {
        self.water.contains(&true)
    }

    /// Whether `pos` has a wall on its edge towards `x - 1` (the first tile
    /// of its row) and on its edge towards `y - 1` (the first of its
    /// column). That puts walls along the whole back of any room shape.
    pub fn walls(&self, pos: TilePos) -> (bool, bool) {
        if !self.is_tile(pos) {
            return (false, false);
        }
        (
            (0..pos.x).all(|x| !self.is_tile(TilePos::new(x, pos.y))),
            (0..pos.y).all(|y| !self.is_tile(TilePos::new(pos.x, y))),
        )
    }

    /// The layout in the text format of [`RoomLayout::parse`], which reads
    /// it back as the same layout, with the same width and depth.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for y in 0..self.depth {
            let row: String = (0..self.width)
                .map(|x| {
                    let pos = TilePos::new(x, y);
                    match self.height(pos) {
                        _ if pos == self.door => 'd',
                        None => 'x',
                        Some(_) if self.is_water(pos) => 'w',
                        Some(h) => {
                            let level = u32::try_from((h / 2).clamp(0, 9)).unwrap_or(0);
                            char::from_digit(level, 10).unwrap_or('0')
                        }
                    }
                })
                .collect();
            text.push_str(&row);
            text.push('\n');
        }
        text
    }

    /// All floor tiles, row by row.
    pub fn tiles(&self) -> impl Iterator<Item = (TilePos, Height)> + '_ {
        (0..self.depth).flat_map(move |y| {
            (0..self.width).filter_map(move |x| {
                let pos = TilePos::new(x, y);
                self.height(pos).map(|h| (pos, h))
            })
        })
    }

    /// The tile a click at `screen` lands on, taking heights into account:
    /// of all tiles whose top face contains the point, the one drawn in
    /// front (largest `x + y`) wins.
    pub fn pick(&self, screen: ScreenPos) -> Option<TilePos> {
        let half_w = (TILE_WIDTH / 2) as f32;
        let half_h = (TILE_HEIGHT / 2) as f32;
        self.tiles()
            .filter(|&(pos, z)| {
                let c = tile_to_screen(pos, z);
                (screen.x - c.x).abs() / half_w + (screen.y - c.y).abs() / half_h <= 1.0
            })
            .max_by_key(|&(pos, z)| (i32::from(pos.x) + i32::from(pos.y), z))
            .map(|(pos, _)| pos)
    }

    fn index(&self, pos: TilePos) -> Option<usize> {
        if (0..self.width).contains(&pos.x) && (0..self.depth).contains(&pos.y) {
            let (x, y, w) = (pos.x as usize, pos.y as usize, self.width as usize);
            Some(y * w + x)
        } else {
            None
        }
    }

    /// Flood fill from the door with the walking rules.
    fn first_unreachable(&self) -> Option<TilePos> {
        let mut seen = vec![false; self.tiles.len()];
        let mut queue = VecDeque::from([self.door]);
        if let Some(i) = self.index(self.door) {
            seen[i] = true;
        }
        while let Some(pos) = queue.pop_front() {
            for next in neighbours(self, pos) {
                if let Some(i) = self.index(next)
                    && !seen[i]
                {
                    seen[i] = true;
                    queue.push_back(next);
                }
            }
        }
        self.tiles()
            .map(|(pos, _)| pos)
            .find(|&pos| self.index(pos).is_some_and(|i| !seen[i]))
    }
}

impl Terrain for RoomLayout {
    fn height(&self, pos: TilePos) -> Option<Height> {
        RoomLayout::height(self, pos)
    }
}

/// For values bounded by [`MAX_LAYOUT_SIZE`] or a single digit.
fn to_i16(n: usize) -> i16 {
    i16::try_from(n).unwrap_or(i16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "\
xxxxxx
x00000
x00000
x00111
d00111
";

    #[test]
    fn parses_the_design_example() -> Result<(), LayoutError> {
        let l = RoomLayout::parse(EXAMPLE)?;
        assert_eq!((l.width(), l.depth()), (6, 5));
        assert_eq!(l.door(), TilePos::new(0, 4));
        assert_eq!(l.height(TilePos::new(0, 0)), None);
        assert_eq!(l.height(TilePos::new(1, 1)), Some(0));
        assert_eq!(l.height(TilePos::new(5, 4)), Some(2));
        assert_eq!(l.height(TilePos::new(0, 4)), Some(0));
        assert_eq!(l.height(TilePos::new(6, 0)), None);
        assert_eq!(l.height(TilePos::new(-1, 0)), None);
        assert_eq!(l.tiles().count(), 6 * 5 - 6 - 3);
        Ok(())
    }

    #[test]
    fn ragged_rows_blank_lines_and_crlf() -> Result<(), LayoutError> {
        let l = RoomLayout::parse("\r\n\nd00  \r\n0\r\n\n")?;
        assert_eq!((l.width(), l.depth()), (3, 2));
        assert_eq!(l.door(), TilePos::new(0, 0));
        assert_eq!(l.height(TilePos::new(0, 1)), Some(0));
        assert_eq!(l.height(TilePos::new(1, 1)), None);
        Ok(())
    }

    #[test]
    fn leading_spaces_are_invalid() {
        assert_eq!(
            RoomLayout::parse(" d0"),
            Err(LayoutError::InvalidChar {
                pos: TilePos::new(0, 0),
                ch: ' '
            })
        );
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(RoomLayout::parse(""), Err(LayoutError::Empty));
        assert_eq!(RoomLayout::parse("\n  \n"), Err(LayoutError::Empty));
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            RoomLayout::parse("d0\n0?"),
            Err(LayoutError::InvalidChar {
                pos: TilePos::new(1, 1),
                ch: '?'
            })
        );
    }

    #[test]
    fn rejects_missing_and_double_doors() {
        assert_eq!(RoomLayout::parse("000\n000"), Err(LayoutError::NoDoor));
        assert_eq!(
            RoomLayout::parse("d00\n00d"),
            Err(LayoutError::MultipleDoors {
                first: TilePos::new(0, 0),
                second: TilePos::new(2, 1)
            })
        );
    }

    #[test]
    fn rejects_islands() {
        assert_eq!(
            RoomLayout::parse("d0x0"),
            Err(LayoutError::Unreachable {
                pos: TilePos::new(3, 0)
            })
        );
    }

    #[test]
    fn islands_are_allowed_when_asked() -> Result<(), LayoutError> {
        let l = RoomLayout::parse_with_islands("d0x0\nxxx0\n0x22")?;
        assert!(!l.all_reachable());
        assert!(l.is_tile(TilePos::new(3, 0)));
        assert!(RoomLayout::parse("d00")?.all_reachable());
        // Still one door.
        assert_eq!(
            RoomLayout::parse_with_islands("0x0"),
            Err(LayoutError::NoDoor)
        );
        Ok(())
    }

    #[test]
    fn rejects_tiles_behind_a_cliff() {
        // From level 0 one cannot climb straight to level 2.
        assert_eq!(
            RoomLayout::parse("d02"),
            Err(LayoutError::Unreachable {
                pos: TilePos::new(2, 0)
            })
        );
        // Stairs are fine.
        assert!(RoomLayout::parse("d0123").is_ok());
    }

    #[test]
    fn rejects_diagonal_only_connections() {
        // (1,1) touches the door only diagonally, past two holes.
        assert_eq!(
            RoomLayout::parse("dx\nx0"),
            Err(LayoutError::Unreachable {
                pos: TilePos::new(1, 1)
            })
        );
    }

    #[test]
    fn rejects_oversized_layouts() {
        let wide = format!("d{}", "0".repeat(MAX_LAYOUT_SIZE));
        assert_eq!(
            RoomLayout::parse(&wide),
            Err(LayoutError::TooLarge {
                width: MAX_LAYOUT_SIZE + 1,
                depth: 1
            })
        );
    }

    #[test]
    fn errors_have_messages() {
        let msg = LayoutError::Unreachable {
            pos: TilePos::new(3, 4),
        }
        .to_string();
        assert_eq!(msg, "tile (3, 4) cannot be reached from the door");
    }

    #[test]
    fn water_is_a_tile_at_level_zero() -> Result<(), LayoutError> {
        let layout = RoomLayout::parse("x111\nd0ww\nx0ww\n")?;
        assert!(layout.has_water());
        assert!(layout.is_water(TilePos::new(2, 1)));
        assert!(!layout.is_water(TilePos::new(1, 1)));
        assert!(!layout.is_water(TilePos::new(9, 9)));
        assert_eq!(layout.height(TilePos::new(3, 2)), Some(0));
        assert_eq!(layout.to_text(), "x111\nd0ww\nx0ww\n");
        assert!(!RoomLayout::parse("d00\n")?.has_water());
        Ok(())
    }

    #[test]
    fn to_text_reads_back_as_the_same_layout() -> Result<(), LayoutError> {
        for text in [EXAMPLE, "xxx\nxxx\nx0d\n", "d0123\n", "x0\nd0x\n"] {
            let layout = RoomLayout::parse(text)?;
            let again = RoomLayout::parse(&layout.to_text())?;
            assert_eq!(again, layout, "{text:?}");
        }
        assert_eq!(RoomLayout::parse("xx\nd1")?.to_text(), "xx\nd1\n");
        Ok(())
    }

    #[test]
    fn pick_finds_flat_and_raised_tiles() -> Result<(), LayoutError> {
        let l = RoomLayout::parse("d01\n000\n000")?;
        let on_floor = tile_to_screen(TilePos::new(1, 1), 0);
        assert_eq!(l.pick(on_floor), Some(TilePos::new(1, 1)));
        // (2,0) is at level 1, so it is drawn one tile height up.
        let raised = tile_to_screen(TilePos::new(2, 0), 2);
        assert_eq!(l.pick(raised), Some(TilePos::new(2, 0)));
        assert_eq!(l.pick(ScreenPos::new(1000.0, 1000.0)), None);
        Ok(())
    }

    #[test]
    fn pick_raised_tile_covers_the_one_behind() -> Result<(), LayoutError> {
        // (1,1) at level 1 is drawn exactly on top of (0,0) at level 0.
        let l = RoomLayout::parse("d0\n01")?;
        assert_eq!(
            tile_to_screen(TilePos::new(1, 1), 2),
            tile_to_screen(TilePos::new(0, 0), 0)
        );
        assert_eq!(
            l.pick(tile_to_screen(TilePos::new(0, 0), 0)),
            Some(TilePos::new(1, 1))
        );
        Ok(())
    }
}
