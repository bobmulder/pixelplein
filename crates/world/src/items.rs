//! Spul in a room: footprints, rotation, stacking and what it does to
//! walking (design 3.4).
//!
//! An item covers `width x length` tiles from its anchor tile (`pos`), with
//! width along x and length along y; a quarter turn (rotation 2 or 6)
//! swaps the two. It stands at height `z` (in half steps) and is `height`
//! half steps tall.
//!
//! - Walkable items (a rug, floor tiles) can be walked on; you stand on top.
//! - Sittable items (a chair, a stool) can be walked onto; you sit on top.
//! - Everything else blocks its tiles.
//! - Only stackable items (a table, a cabinet) take other items on top, and
//!   all tiles under a new item must be equally high.
//! - Wall items (a painting, a clock) hang on the back walls and have
//!   nothing to do with the floor: they go on tiles with a wall behind
//!   them, along that wall, and only other wall items get in their way.
//!   Rotation 0 hangs on the wall towards `y - 1` (running along x), 2 on
//!   the wall towards `x - 1` (running along y).

use std::collections::BTreeMap;
use std::fmt;

use crate::path::Terrain;
use crate::{Height, RoomLayout, TilePos};

/// Highest an item may reach, in half steps above the floor's zero.
pub const MAX_STACK_HEIGHT: Height = 40;

/// The physical properties of a kind of item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemShape {
    /// Tiles along x at rotation 0.
    pub width: u8,
    /// Tiles along y at rotation 0.
    pub length: u8,
    /// Half steps tall (where you stand or sit, or where the next item goes).
    pub height: Height,
    pub sittable: bool,
    pub walkable: bool,
    pub stackable: bool,
    /// Hangs on a wall instead of standing on the floor.
    pub wall: bool,
    /// A one-way gate: you walk through it only towards its front (see
    /// [`front`]), straight in from behind and straight out ahead.
    pub one_way: bool,
}

impl ItemShape {
    /// Width and length after rotation `rot`.
    pub fn size(&self, rot: u8) -> (i16, i16) {
        let (w, l) = (i16::from(self.width.max(1)), i16::from(self.length.max(1)));
        if rot % 4 == 2 { (l, w) } else { (w, l) }
    }
}

/// Whether `rot` is one of the four item rotations 0, 2, 4, 6.
pub fn valid_rotation(rot: u8) -> bool {
    matches!(rot, 0 | 2 | 4 | 6)
}

/// The way an item turned to `rot` faces, one tile on: rotation 0 faces
/// `+y`, 2 `-x`, 4 `-y` and 6 `+x`. A one-way gate lets you through in
/// this direction only.
pub fn front(rot: u8) -> (i16, i16) {
    match rot % 8 {
        2 => (-1, 0),
        4 => (0, -1),
        6 => (1, 0),
        _ => (0, 1),
    }
}

/// The tiles an item of `shape` covers at `pos` with rotation `rot`.
pub fn footprint(shape: &ItemShape, pos: TilePos, rot: u8) -> Vec<TilePos> {
    let (w, l) = shape.size(rot);
    (0..l)
        .flat_map(|dy| (0..w).filter_map(move |dx| pos.offset(dx, dy)))
        .collect()
}

/// An item standing in a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub shape: ItemShape,
    pub pos: TilePos,
    pub rot: u8,
    pub z: Height,
}

impl Item {
    pub fn tiles(&self) -> Vec<TilePos> {
        footprint(&self.shape, self.pos, self.rot)
    }

    pub fn covers(&self, tile: TilePos) -> bool {
        let (w, l) = self.shape.size(self.rot);
        (self.pos.x..self.pos.x + w).contains(&tile.x)
            && (self.pos.y..self.pos.y + l).contains(&tile.y)
    }

    /// Height of the top of the item.
    pub fn top(&self) -> Height {
        self.z + self.shape.height
    }

    /// Whether it hangs on the wall that runs along x (rotation 0 and 4)
    /// rather than the one along y.
    pub fn on_x_wall(&self) -> bool {
        self.rot.is_multiple_of(4)
    }
}

/// Why an item cannot go somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceError {
    /// A tile of the footprint is not floor.
    NotFloor,
    /// The footprint covers the door.
    Door,
    /// Something under it does not take items on top.
    NotStackable,
    /// The tiles under it are not equally high.
    Uneven,
    /// An avatar stands where a blocking item would go.
    Occupied,
    /// It would stand too high.
    TooHigh,
    /// Something stands on top of the item.
    Covered,
    /// No item with that id, or the rotation is not 0, 2, 4 or 6.
    Unknown,
    /// A wall item needs a wall behind every tile.
    NoWall,
    /// Another wall item hangs there already.
    WallTaken,
}

impl fmt::Display for PlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFloor => "not all tiles are floor",
            Self::Door => "the door must stay free",
            Self::NotStackable => "nothing can stand on that",
            Self::Uneven => "the tiles are not equally high",
            Self::Occupied => "someone is standing there",
            Self::TooHigh => "that would stand too high",
            Self::Covered => "something stands on top of it",
            Self::Unknown => "no such item or rotation",
            Self::NoWall => "there is no wall there",
            Self::WallTaken => "something hangs there already",
        })
    }
}

impl std::error::Error for PlaceError {}

/// The items in a room, by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Furniture {
    items: BTreeMap<u64, Item>,
}

impl Furniture {
    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.get(&id)
    }

    /// All items in id order.
    pub fn iter(&self) -> impl Iterator<Item = (u64, &Item)> + '_ {
        self.items.iter().map(|(&id, item)| (id, item))
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The highest item standing on `tile`, leaving out `ignore`. Wall
    /// items do not stand on the floor and are left out.
    pub fn top_at(&self, tile: TilePos, ignore: Option<u64>) -> Option<(u64, &Item)> {
        self.iter()
            .filter(|&(id, item)| Some(id) != ignore && !item.shape.wall && item.covers(tile))
            .max_by_key(|(id, item)| (item.top(), *id))
    }

    /// A wall item hanging above `tile`, leaving out `ignore`.
    pub fn wall_at(&self, tile: TilePos, ignore: Option<u64>) -> Option<(u64, &Item)> {
        self.iter()
            .find(|&(id, item)| Some(id) != ignore && item.shape.wall && item.covers(tile))
    }

    /// Whether a wall item fits at `pos` with `rot`: every tile has the
    /// wall it hangs on, and no other wall item hangs on that wall there.
    fn can_hang(
        &self,
        layout: &RoomLayout,
        shape: &ItemShape,
        pos: TilePos,
        rot: u8,
        ignore: Option<u64>,
    ) -> Result<Height, PlaceError> {
        let hung = Item {
            shape: *shape,
            pos,
            rot,
            z: 0,
        };
        let mut z = None;
        for tile in footprint(shape, pos, rot) {
            let (x_wall_back, y_wall_back) = layout.walls(tile);
            // Rotation 0 runs along x and hangs on the wall towards y - 1.
            let has_wall = if hung.on_x_wall() {
                y_wall_back
            } else {
                x_wall_back
            };
            if !has_wall {
                return Err(PlaceError::NoWall);
            }
            if tile == layout.door() {
                return Err(PlaceError::Door);
            }
            let taken = self.iter().any(|(id, other)| {
                Some(id) != ignore
                    && other.shape.wall
                    && other.on_x_wall() == hung.on_x_wall()
                    && other.covers(tile)
            });
            if taken {
                return Err(PlaceError::WallTaken);
            }
            let here = layout.height(tile).ok_or(PlaceError::NotFloor)?;
            match z {
                None => z = Some(here),
                Some(z) if z != here => return Err(PlaceError::Uneven),
                Some(_) => {}
            }
        }
        z.ok_or(PlaceError::NotFloor)
    }

    /// Height where the next item on `tile` would stand.
    pub fn stack_height(
        &self,
        layout: &RoomLayout,
        tile: TilePos,
        ignore: Option<u64>,
    ) -> Option<Height> {
        let floor = layout.height(tile)?;
        Some(
            self.top_at(tile, ignore)
                .map_or(floor, |(_, item)| item.top().max(floor)),
        )
    }

    /// Whether an item of `shape` fits at `pos` with `rot`, and at what
    /// height. `ignore` is an item being moved; `avatars` are the tiles
    /// avatars stand on.
    pub fn can_place(
        &self,
        layout: &RoomLayout,
        shape: &ItemShape,
        pos: TilePos,
        rot: u8,
        ignore: Option<u64>,
        avatars: &[TilePos],
    ) -> Result<Height, PlaceError> {
        if !valid_rotation(rot) {
            return Err(PlaceError::Unknown);
        }
        if shape.wall {
            return self.can_hang(layout, shape, pos, rot, ignore);
        }
        let mut z = None;
        for tile in footprint(shape, pos, rot) {
            if !layout.is_tile(tile) {
                return Err(PlaceError::NotFloor);
            }
            if tile == layout.door() {
                return Err(PlaceError::Door);
            }
            if let Some((_, below)) = self.top_at(tile, ignore)
                && !below.shape.stackable
            {
                return Err(PlaceError::NotStackable);
            }
            let here = self
                .stack_height(layout, tile, ignore)
                .ok_or(PlaceError::NotFloor)?;
            match z {
                None => z = Some(here),
                Some(z) if z != here => return Err(PlaceError::Uneven),
                Some(_) => {}
            }
            let blocks = !shape.walkable && !shape.sittable;
            if blocks && avatars.contains(&tile) {
                return Err(PlaceError::Occupied);
            }
        }
        let z = z.ok_or(PlaceError::NotFloor)?;
        if z + shape.height > MAX_STACK_HEIGHT {
            return Err(PlaceError::TooHigh);
        }
        Ok(z)
    }

    /// Whether anything stands on top of item `id`.
    pub fn is_covered(&self, id: u64) -> bool {
        let Some(item) = self.items.get(&id) else {
            return false;
        };
        if item.shape.wall {
            return false;
        }
        self.iter().any(|(other_id, other)| {
            other_id != id
                && !other.shape.wall
                && other.z >= item.top()
                && other.tiles().iter().any(|&t| item.covers(t))
        })
    }

    /// Puts an item in; checks nothing. See [`Furniture::can_place`].
    pub fn insert(&mut self, id: u64, item: Item) {
        self.items.insert(id, item);
    }

    pub fn remove(&mut self, id: u64) -> Option<Item> {
        self.items.remove(&id)
    }
}

/// A layout with furniture on it: where avatars can stand.
pub struct Floor<'a> {
    pub layout: &'a RoomLayout,
    pub furniture: &'a Furniture,
}

impl Terrain for Floor<'_> {
    fn height(&self, pos: TilePos) -> Option<Height> {
        let floor = self.layout.height(pos)?;
        match self.furniture.top_at(pos, None) {
            None => Some(floor),
            Some((_, item)) if item.shape.walkable || item.shape.sittable => Some(item.top()),
            Some(_) => None,
        }
    }

    fn passes(&self, from: TilePos, to: TilePos) -> bool {
        self.through_gates(from, to)
    }
}

impl Floor<'_> {
    /// The one-way gate on top at `pos`, if any.
    fn gate(&self, pos: TilePos) -> Option<&Item> {
        self.furniture
            .top_at(pos, None)
            .map(|(_, item)| item)
            .filter(|item| item.shape.one_way)
    }

    /// Whether a step from `from` to `to` goes the way the gates on both
    /// tiles allow: into a gate only straight from behind, out of it only
    /// straight ahead or straight back (back is where you came from, so
    /// nobody gets through the wrong way).
    pub fn through_gates(&self, from: TilePos, to: TilePos) -> bool {
        let step = (to.x - from.x, to.y - from.y);
        if let Some(gate) = self.gate(to)
            && step != front(gate.rot)
        {
            return false;
        }
        if let Some(gate) = self.gate(from) {
            let (dx, dy) = front(gate.rot);
            return step == (dx, dy) || step == (-dx, -dy);
        }
        true
    }

    /// The sittable item on top at `pos`, if any.
    pub fn seat(&self, pos: TilePos) -> Option<&Item> {
        self.furniture
            .top_at(pos, None)
            .map(|(_, item)| item)
            .filter(|item| item.shape.sittable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(text: &str) -> RoomLayout {
        RoomLayout::parse(text).expect("valid layout")
    }

    const ROOM: &str = "\
00000
00000
d0000
00011
";

    fn shape(width: u8, length: u8, height: Height) -> ItemShape {
        ItemShape {
            width,
            length,
            height,
            sittable: false,
            walkable: false,
            stackable: false,
            wall: false,
            one_way: false,
        }
    }

    fn table() -> ItemShape {
        ItemShape {
            stackable: true,
            ..shape(2, 1, 3)
        }
    }

    fn chair() -> ItemShape {
        ItemShape {
            sittable: true,
            ..shape(1, 1, 1)
        }
    }

    fn rug() -> ItemShape {
        ItemShape {
            walkable: true,
            stackable: true,
            ..shape(2, 2, 0)
        }
    }

    fn put(
        f: &mut Furniture,
        l: &RoomLayout,
        id: u64,
        s: ItemShape,
        pos: TilePos,
        rot: u8,
    ) -> Height {
        let z = f.can_place(l, &s, pos, rot, None, &[]).expect("fits");
        f.insert(
            id,
            Item {
                shape: s,
                pos,
                rot,
                z,
            },
        );
        z
    }

    #[test]
    fn footprints_turn_with_rotation() {
        let bed = shape(1, 2, 2);
        assert_eq!(
            footprint(&bed, TilePos::new(1, 1), 0),
            vec![TilePos::new(1, 1), TilePos::new(1, 2)]
        );
        assert_eq!(
            footprint(&bed, TilePos::new(1, 1), 2),
            vec![TilePos::new(1, 1), TilePos::new(2, 1)]
        );
        assert_eq!(footprint(&bed, TilePos::new(1, 1), 4).len(), 2);
        assert!(!valid_rotation(1) && !valid_rotation(8) && valid_rotation(6));
    }

    #[test]
    fn placement_rules() {
        let l = layout(ROOM);
        let f = Furniture::default();
        let t = table();
        assert_eq!(f.can_place(&l, &t, TilePos::new(1, 0), 0, None, &[]), Ok(0));
        // Off the floor, over the door, over a step, odd rotations.
        assert_eq!(
            f.can_place(&l, &t, TilePos::new(4, 0), 0, None, &[]),
            Err(PlaceError::NotFloor)
        );
        assert_eq!(
            f.can_place(&l, &chair(), TilePos::new(0, 2), 0, None, &[]),
            Err(PlaceError::Door)
        );
        assert_eq!(
            f.can_place(&l, &t, TilePos::new(2, 3), 0, None, &[]),
            Err(PlaceError::Uneven)
        );
        assert_eq!(
            f.can_place(&l, &t, TilePos::new(1, 0), 3, None, &[]),
            Err(PlaceError::Unknown)
        );
        // A blocking item not on an avatar; a rug may go under one.
        let avatar = [TilePos::new(2, 0)];
        assert_eq!(
            f.can_place(&l, &t, TilePos::new(1, 0), 0, None, &avatar),
            Err(PlaceError::Occupied)
        );
        assert_eq!(
            f.can_place(&l, &rug(), TilePos::new(1, 0), 0, None, &avatar),
            Ok(0)
        );
    }

    #[test]
    fn stacking() {
        let l = layout(ROOM);
        let mut f = Furniture::default();
        put(&mut f, &l, 1, table(), TilePos::new(1, 0), 0);
        // A lamp on the table stands on top of it.
        let lamp = shape(1, 1, 4);
        assert_eq!(put(&mut f, &l, 2, lamp, TilePos::new(2, 0), 0), 3);
        // Nothing goes on the lamp, and a second table half on the first is uneven.
        assert_eq!(
            f.can_place(&l, &lamp, TilePos::new(2, 0), 0, None, &[]),
            Err(PlaceError::NotStackable)
        );
        assert_eq!(
            f.can_place(&l, &table(), TilePos::new(0, 0), 0, None, &[]),
            Err(PlaceError::Uneven)
        );
        assert!(f.is_covered(1));
        assert!(!f.is_covered(2));
        // Moving the table one tile on: it would stand on its own lamp.
        assert_eq!(
            f.can_place(&l, &table(), TilePos::new(2, 0), 0, Some(1), &[]),
            Err(PlaceError::NotStackable)
        );
        // Too high.
        let tower = ItemShape {
            stackable: true,
            ..shape(1, 1, 20)
        };
        put(&mut f, &l, 3, tower, TilePos::new(0, 3), 0);
        put(&mut f, &l, 4, tower, TilePos::new(0, 3), 0);
        assert_eq!(
            f.can_place(&l, &tower, TilePos::new(0, 3), 0, None, &[]),
            Err(PlaceError::TooHigh)
        );
    }

    #[test]
    fn walking_height_with_items() {
        let l = layout(ROOM);
        let mut f = Furniture::default();
        put(&mut f, &l, 1, table(), TilePos::new(1, 0), 0);
        put(&mut f, &l, 2, chair(), TilePos::new(1, 1), 0);
        put(&mut f, &l, 3, rug(), TilePos::new(3, 1), 0);
        let floor = Floor {
            layout: &l,
            furniture: &f,
        };
        assert_eq!(floor.height(TilePos::new(1, 0)), None, "a table blocks");
        assert_eq!(
            floor.height(TilePos::new(1, 1)),
            Some(1),
            "you sit on a chair"
        );
        assert!(floor.seat(TilePos::new(1, 1)).is_some());
        assert_eq!(floor.height(TilePos::new(3, 1)), Some(0), "a rug is flat");
        assert_eq!(floor.height(TilePos::new(0, 0)), Some(0));
    }

    #[test]
    fn wall_items_hang_on_the_back_walls_only() {
        let l = layout(ROOM);
        let painting = ItemShape {
            wall: true,
            ..shape(2, 1, 0)
        };
        let mut f = Furniture::default();
        // Along the wall towards y - 1, over the first row.
        assert_eq!(
            f.can_place(&l, &painting, TilePos::new(1, 0), 0, None, &[]),
            Ok(0)
        );
        // Not in the middle of the room, nor along the other wall turned
        // the wrong way.
        assert_eq!(
            f.can_place(&l, &painting, TilePos::new(1, 1), 0, None, &[]),
            Err(PlaceError::NoWall)
        );
        assert_eq!(
            f.can_place(&l, &painting, TilePos::new(0, 0), 2, None, &[]),
            Ok(0)
        );
        assert_eq!(
            f.can_place(&l, &painting, TilePos::new(0, 1), 2, None, &[]),
            Err(PlaceError::Door),
            "the door is on the wall towards x - 1 at (0, 2)"
        );
        // Floor spul does not mind wall items, and the other way round.
        put(&mut f, &l, 1, table(), TilePos::new(1, 0), 0);
        put(&mut f, &l, 2, painting, TilePos::new(1, 0), 0);
        assert_eq!(
            f.top_at(TilePos::new(1, 0), None).map(|(id, _)| id),
            Some(1)
        );
        assert_eq!(
            f.wall_at(TilePos::new(2, 0), None).map(|(id, _)| id),
            Some(2)
        );
        assert!(!f.is_covered(1));
        assert!(!f.is_covered(2));
        // But two wall items do not hang on top of each other.
        assert_eq!(
            f.can_place(&l, &painting, TilePos::new(2, 0), 0, None, &[]),
            Err(PlaceError::WallTaken)
        );
        // The corner tile has both walls: one on each is fine.
        let clock = ItemShape {
            wall: true,
            ..shape(1, 1, 0)
        };
        put(&mut f, &l, 3, clock, TilePos::new(0, 0), 2);
        assert_eq!(
            f.can_place(&l, &clock, TilePos::new(0, 0), 0, None, &[]),
            Ok(0)
        );
        // Avatars walk under them.
        let floor = Floor {
            layout: &l,
            furniture: &f,
        };
        assert_eq!(floor.height(TilePos::new(0, 0)), Some(0));
    }
}
