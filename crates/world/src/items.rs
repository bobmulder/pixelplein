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

    /// The highest item on `tile`, leaving out `ignore`.
    pub fn top_at(&self, tile: TilePos, ignore: Option<u64>) -> Option<(u64, &Item)> {
        self.iter()
            .filter(|&(id, item)| Some(id) != ignore && item.covers(tile))
            .max_by_key(|(id, item)| (item.top(), *id))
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
        self.iter().any(|(other_id, other)| {
            other_id != id && other.z >= item.top() && other.tiles().iter().any(|&t| item.covers(t))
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
}

impl Floor<'_> {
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
}
