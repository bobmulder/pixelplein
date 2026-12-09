//! A room with avatars walking on it, advanced one part of a tick per
//! [`Room::walk_part`].
//!
//! The server calls `walk_part()` [`WALK_PARTS`] times per tick of 500 ms.
//! A straight step takes [`STRAIGHT_PARTS`] parts (one tick), a diagonal
//! step [`DIAGONAL_PARTS`]: a diagonal step is about `√2` times as long
//! over the floor, so it takes that much longer too, and everyone walks
//! equally fast in every direction. Routes are planned without looking at other avatars;
//! an avatar only checks for others when it is about to enter a tile. If the
//! tile is taken, it plans around the avatars standing there, and if that
//! fails it waits a few ticks before giving up.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::items::{Floor, Furniture, Item, ItemShape, PlaceError};
use crate::path::{Terrain, find_path};
use crate::{Height, RoomLayout, TilePos};

mod bal;
mod ijs;
mod rolpad;
pub use bal::BalStap;
pub use ijs::{GLIJ_PARTS, Glij};
pub use rolpad::{Rolled, roll_offset};

/// Ticks an avatar waits for a blocked tile before it drops its route.
const MAX_WAIT_TICKS: u8 = 4;

/// Parts in one tick: [`Room::walk_part`] runs this often per tick.
pub const WALK_PARTS: u8 = 5;
/// Parts a straight step takes: one tick.
pub const STRAIGHT_PARTS: u8 = WALK_PARTS;
/// Parts a diagonal step takes: `5 × 1.4`, close to `5 × √2`.
pub const DIAGONAL_PARTS: u8 = 7;

/// Parts a step from `from` to the neighbouring tile `to` takes.
pub fn step_parts(from: TilePos, to: TilePos) -> u8 {
    if from.x != to.x && from.y != to.y {
        DIAGONAL_PARTS
    } else {
        STRAIGHT_PARTS
    }
}

/// An avatar in a room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Avatar {
    pos: TilePos,
    z: Height,
    goal: Option<TilePos>,
    route: VecDeque<TilePos>,
    /// Parts it is still busy waiting or with the step it took.
    rest: u8,
    waited: u8,
    /// May go into water.
    swims: bool,
}

impl Avatar {
    /// The tile the avatar stands on.
    pub fn pos(&self) -> TilePos {
        self.pos
    }

    /// The height it stands at, in half steps.
    pub fn z(&self) -> Height {
        self.z
    }

    /// Where it is walking to, if it is walking.
    pub fn goal(&self) -> Option<TilePos> {
        self.goal
    }

    /// The tiles still to walk, in order.
    pub fn route(&self) -> impl Iterator<Item = TilePos> + '_ {
        self.route.iter().copied()
    }

    /// Whether it has somewhere to go.
    pub fn is_walking(&self) -> bool {
        !self.route.is_empty()
    }

    /// Whether it may go into water.
    pub fn swims(&self) -> bool {
        self.swims
    }

    fn stop(&mut self) {
        self.route.clear();
        self.goal = None;
        self.waited = 0;
    }
}

/// One avatar moving one tile during a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step<K> {
    pub id: K,
    pub from: TilePos,
    pub to: TilePos,
    /// Height at `to`, in half steps.
    pub z: Height,
}

/// Why a room refused a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomError {
    /// No avatar with that id is in the room.
    UnknownAvatar,
    /// An avatar with that id is already in the room.
    AlreadyInRoom,
    /// The tile cannot be reached from where the avatar stands.
    NoRoute,
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownAvatar => "no such avatar in this room",
            Self::AlreadyInRoom => "avatar is already in this room",
            Self::NoRoute => "that tile cannot be reached",
        })
    }
}

impl std::error::Error for RoomError {}

/// What an avatar that may not swim keeps out of: the water.
fn dry_land(layout: &RoomLayout, swims: bool) -> impl Fn(TilePos) -> bool + '_ {
    move |t| !swims && layout.is_water(t)
}

/// A room: a layout plus the avatars in it, keyed by an id type the caller
/// chooses (the protocol's avatar id).
#[derive(Clone, Debug)]
pub struct Room<K> {
    layout: RoomLayout,
    avatars: BTreeMap<K, Avatar>,
    furniture: Furniture,
    /// Avatars walk through each other instead of around.
    walk_through: bool,
}

impl<K: Copy + Ord> Room<K> {
    pub fn new(layout: RoomLayout) -> Self {
        Self {
            layout,
            avatars: BTreeMap::new(),
            furniture: Furniture::default(),
            walk_through: false,
        }
    }

    /// Lets avatars walk through each other (`true`) or around each other.
    pub fn set_walk_through(&mut self, on: bool) {
        self.walk_through = on;
    }

    pub fn walk_through(&self) -> bool {
        self.walk_through
    }

    pub fn layout(&self) -> &RoomLayout {
        &self.layout
    }

    pub fn furniture(&self) -> &Furniture {
        &self.furniture
    }

    /// Where avatars can stand, with the furniture.
    pub fn floor(&self) -> Floor<'_> {
        Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        }
    }

    /// Whether `id` stands on something to sit on.
    pub fn is_seated(&self, id: K) -> bool {
        self.avatars
            .get(&id)
            .is_some_and(|a| !a.is_walking() && self.floor().seat(a.pos).is_some())
    }

    fn avatar_tiles(&self) -> Vec<TilePos> {
        self.avatars.values().map(|a| a.pos).collect()
    }

    /// Places a new item `id`; returns the height it stands at.
    pub fn place_item(
        &mut self,
        id: u64,
        shape: ItemShape,
        pos: TilePos,
        rot: u8,
    ) -> Result<Height, PlaceError> {
        let z =
            self.furniture
                .can_place(&self.layout, &shape, pos, rot, None, &self.avatar_tiles())?;
        self.furniture.insert(id, Item { shape, pos, rot, z });
        self.refresh_heights();
        Ok(z)
    }

    /// Moves or turns item `id`; returns its new height.
    pub fn move_item(&mut self, id: u64, pos: TilePos, rot: u8) -> Result<Height, PlaceError> {
        let item = *self.furniture.get(id).ok_or(PlaceError::Unknown)?;
        if self.furniture.is_covered(id) {
            return Err(PlaceError::Covered);
        }
        // Avatars on the item itself do not stop it from turning in place.
        let avatars: Vec<TilePos> = self
            .avatar_tiles()
            .into_iter()
            .filter(|&t| !item.covers(t) || pos != item.pos)
            .collect();
        let z =
            self.furniture
                .can_place(&self.layout, &item.shape, pos, rot, Some(id), &avatars)?;
        self.furniture.insert(
            id,
            Item {
                pos,
                rot,
                z,
                ..item
            },
        );
        self.refresh_heights();
        Ok(z)
    }

    /// Gives item `from` the id `to`. Returns `false`, changing nothing, if
    /// `from` is unknown or `to` is taken.
    pub fn rename_item(&mut self, from: u64, to: u64) -> bool {
        if from == to {
            return self.furniture.get(from).is_some();
        }
        if self.furniture.get(to).is_some() {
            return false;
        }
        match self.furniture.remove(from) {
            Some(item) => {
                self.furniture.insert(to, item);
                true
            }
            None => false,
        }
    }

    /// Takes item `id` out of the room.
    pub fn remove_item(&mut self, id: u64) -> Result<Item, PlaceError> {
        if self.furniture.is_covered(id) {
            return Err(PlaceError::Covered);
        }
        let item = self.furniture.remove(id).ok_or(PlaceError::Unknown)?;
        self.refresh_heights();
        Ok(item)
    }

    /// Keeps standing avatars at the height of whatever they stand on.
    fn refresh_heights(&mut self) {
        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        for avatar in self.avatars.values_mut() {
            if let Some(z) = floor.height(avatar.pos) {
                avatar.z = z;
            }
        }
    }

    /// The same room on another floor plan. Spul goes back down lowest
    /// first, at the same place and turn; what no longer fits (its tiles
    /// are gone, it would cover the new door, or what it stood on is gone
    /// and the floor below is uneven) is left out, and its ids are
    /// returned. Avatars stay where they stood if they can still stand
    /// there, otherwise they go to the door; all of them stop walking.
    pub fn with_layout(&self, layout: RoomLayout) -> (Self, Vec<u64>) {
        let mut room = Self::new(layout);
        room.walk_through = self.walk_through;
        let mut items: Vec<(u64, Item)> = self.furniture.iter().map(|(id, &i)| (id, i)).collect();
        items.sort_by_key(|&(id, item)| (item.z, id));
        let mut removed = Vec::new();
        for (id, item) in items {
            match room.place_item(id, item.shape, item.pos, item.rot) {
                Ok(_) => {}
                Err(_) => removed.push(id),
            }
        }
        for (&id, avatar) in &self.avatars {
            if room.add_avatar(id).is_ok() {
                // Not floor any more, or something stands there: the door.
                let _ = room.place_avatar(id, avatar.pos);
            }
        }
        (room, removed)
    }

    pub fn avatar(&self, id: K) -> Option<&Avatar> {
        self.avatars.get(&id)
    }

    /// All avatars, in id order.
    pub fn avatars(&self) -> impl Iterator<Item = (K, &Avatar)> + '_ {
        self.avatars.iter().map(|(&id, a)| (id, a))
    }

    /// Places a new avatar on the door. Several avatars may share the door
    /// tile, so a busy door never keeps anyone out.
    pub fn add_avatar(&mut self, id: K) -> Result<&Avatar, RoomError> {
        if self.avatars.contains_key(&id) {
            return Err(RoomError::AlreadyInRoom);
        }
        let door = self.layout.door();
        let avatar = Avatar {
            pos: door,
            z: self.layout.height(door).unwrap_or(0),
            goal: None,
            route: VecDeque::new(),
            rest: 0,
            waited: 0,
            swims: false,
        };
        Ok(self.avatars.entry(id).or_insert(avatar))
    }

    /// Puts a standing avatar straight onto `pos`, as when it arrives
    /// through a teleport. The tile must be floor an avatar can stand on.
    pub fn place_avatar(&mut self, id: K, pos: TilePos) -> Result<(), RoomError> {
        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        let z = floor.height(pos).ok_or(RoomError::NoRoute)?;
        let avatar = self.avatars.get_mut(&id).ok_or(RoomError::UnknownAvatar)?;
        avatar.pos = pos;
        avatar.z = z;
        avatar.goal = None;
        avatar.route.clear();
        avatar.waited = 0;
        Ok(())
    }

    pub fn remove_avatar(&mut self, id: K) -> Option<Avatar> {
        self.avatars.remove(&id)
    }

    /// Lets `id` go into water, or keeps it out.
    pub fn set_swims(&mut self, id: K, swims: bool) -> Result<(), RoomError> {
        self.avatars
            .get_mut(&id)
            .ok_or(RoomError::UnknownAvatar)?
            .swims = swims;
        Ok(())
    }

    /// Plans a route for `id` to `goal`, replacing any route it had. Other
    /// avatars are ignored here; water only if it may swim. Returns the
    /// number of steps; 0 means it is already there.
    pub fn walk_to(&mut self, id: K, goal: TilePos) -> Result<usize, RoomError> {
        let avatar = self.avatars.get_mut(&id).ok_or(RoomError::UnknownAvatar)?;
        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        let dry = dry_land(&self.layout, avatar.swims);
        let route = find_path(&floor, avatar.pos, goal, dry).ok_or(RoomError::NoRoute)?;
        avatar.stop();
        if !route.is_empty() {
            avatar.goal = Some(goal);
            avatar.route = route.into();
        }
        Ok(avatar.route.len())
    }

    /// Stops `id` where it stands.
    pub fn stop(&mut self, id: K) -> Result<(), RoomError> {
        self.avatars
            .get_mut(&id)
            .ok_or(RoomError::UnknownAvatar)?
            .stop();
        Ok(())
    }

    /// One whole tick: [`WALK_PARTS`] times [`Room::walk_part`]. Every
    /// walking avatar moves at most one tile in it.
    pub fn tick(&mut self) -> Vec<Step<K>> {
        (0..WALK_PARTS).flat_map(|_| self.walk_part()).collect()
    }

    /// One part of a tick: moves every walking avatar whose last step is
    /// done one tile further, in id order, and returns the moves. A tile
    /// left earlier in the same part is free for avatars later in the
    /// order, so a queue of avatars walks as one.
    pub fn walk_part(&mut self) -> Vec<Step<K>> {
        for a in self.avatars.values_mut() {
            a.rest = a.rest.saturating_sub(1);
        }
        let mut occupied: BTreeMap<TilePos, usize> = BTreeMap::new();
        for a in self.avatars.values() {
            *occupied.entry(a.pos).or_default() += 1;
        }
        let mut steps = Vec::new();
        let walking: Vec<K> = self
            .avatars
            .iter()
            .filter(|(_, a)| a.is_walking() && a.rest == 0)
            .map(|(&id, _)| id)
            .collect();

        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        for id in walking {
            let Some(avatar) = self.avatars.get_mut(&id) else {
                continue;
            };
            let Some(next) = avatar.route.front().copied() else {
                continue;
            };
            let through = self.walk_through;
            let free = |t: TilePos| through || occupied.get(&t).is_none_or(|&n| n == 0);
            let dry = dry_land(&self.layout, avatar.swims);
            // Spul may have been put in the way since the route was planned.
            let open = crate::path::can_step(&floor, avatar.pos, next);

            let next = if free(next) && open {
                Some(next)
            } else if !open {
                let detour = avatar
                    .goal
                    .and_then(|goal| find_path(&floor, avatar.pos, goal, &dry));
                match detour {
                    Some(route) if !route.is_empty() => {
                        avatar.route = route.into();
                        avatar.route.front().copied().filter(|&t| free(t))
                    }
                    _ => {
                        avatar.stop();
                        None
                    }
                }
            } else if free(next) {
                Some(next)
            } else if Some(next) == avatar.goal {
                // Someone stands on the goal: stop right before it.
                avatar.stop();
                None
            } else {
                // Plan around whoever is in the way, keeping the goal.
                let others: BTreeSet<TilePos> = occupied
                    .iter()
                    .filter(|&(&t, &n)| n > 0 && t != avatar.pos)
                    .map(|(&t, _)| t)
                    .collect();
                let detour = avatar.goal.and_then(|goal| {
                    find_path(&floor, avatar.pos, goal, |t| others.contains(&t) || dry(t))
                });
                match detour {
                    Some(route) if !route.is_empty() => {
                        avatar.route = route.into();
                        avatar.route.front().copied()
                    }
                    _ => {
                        // Wait until the next tick and try again.
                        avatar.rest = WALK_PARTS;
                        avatar.waited += 1;
                        if avatar.waited >= MAX_WAIT_TICKS {
                            avatar.stop();
                        }
                        None
                    }
                }
            };

            let Some(next) = next else { continue };
            avatar.route.pop_front();
            avatar.waited = 0;
            let from = avatar.pos;
            avatar.rest = step_parts(from, next);
            let z = floor.height(next).unwrap_or(avatar.z);
            avatar.pos = next;
            avatar.z = z;
            if avatar.route.is_empty() {
                avatar.goal = None;
            }
            if let Some(n) = occupied.get_mut(&from) {
                *n = n.saturating_sub(1);
            }
            *occupied.entry(next).or_default() += 1;
            steps.push(Step {
                id,
                from,
                to: next,
                z,
            });
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::can_step;

    fn room(text: &str) -> Room<u32> {
        match RoomLayout::parse(text) {
            Ok(l) => Room::new(l),
            Err(e) => panic!("test layout is invalid: {e}"),
        }
    }

    fn p(x: i16, y: i16) -> TilePos {
        TilePos::new(x, y)
    }

    fn pos(r: &Room<u32>, id: u32) -> Option<TilePos> {
        r.avatar(id).map(Avatar::pos)
    }

    /// Hoeveel delen van een tick `id` erover doet om naar `goal` te lopen,
    /// tot en met de laatste stap.
    fn parts_to(r: &mut Room<u32>, id: u32, goal: TilePos) -> u32 {
        let mut parts = 0;
        let busy = |r: &Room<u32>| r.avatar(id).is_some_and(|a| a.is_walking() || a.rest > 0);
        r.walk_part();
        while busy(r) {
            r.walk_part();
            parts += 1;
            assert!(parts < 500, "komt niet aan");
        }
        assert_eq!(pos(r, id), Some(goal));
        parts
    }

    #[test]
    fn diagonal_and_straight_walk_equally_fast_over_the_floor() -> Result<(), RoomError> {
        // Vier tegels recht en vier tegels schuin: schuin is de weg
        // wortel 2 keer zo lang, dus moet het ook zoveel langer duren.
        let mut r = room("d000000000\n0000000000\n0000000000\n0000000000\n0000000000");
        r.add_avatar(1)?;
        r.place_avatar(1, p(0, 0))?;
        r.walk_to(1, p(4, 0))?;
        let straight = parts_to(&mut r, 1, p(4, 0));
        r.place_avatar(1, p(0, 0))?;
        r.walk_to(1, p(4, 4))?;
        let diagonal = parts_to(&mut r, 1, p(4, 4));
        let speed_straight = 4.0 / f64::from(straight);
        let speed_diagonal = 4.0 * std::f64::consts::SQRT_2 / f64::from(diagonal);
        let ratio = speed_diagonal / speed_straight;
        assert!(
            (0.95..=1.05).contains(&ratio),
            "schuin {speed_diagonal:.3} tegels per deel, recht {speed_straight:.3}: \
             schuin is {ratio:.2} keer zo snel"
        );
        Ok(())
    }

    #[test]
    fn only_swimmers_go_into_the_water() -> Result<(), RoomError> {
        // A pool in the middle: walking round it takes longer.
        let mut r = room("d0000\n0www0\n00000");
        r.add_avatar(1)?;
        r.place_avatar(1, p(0, 1))?;
        assert_eq!(
            r.walk_to(1, p(2, 1)),
            Err(RoomError::NoRoute),
            "into the water"
        );
        assert_eq!(r.walk_to(1, p(4, 1))?, 4, "round the water, not through it");
        while r.avatar(1).is_some_and(Avatar::is_walking) {
            r.tick();
            assert!(!r.layout().is_water(pos(&r, 1).unwrap_or(p(0, 0))));
        }
        r.set_swims(1, true)?;
        assert!(r.avatar(1).is_some_and(Avatar::swims));
        assert_eq!(r.walk_to(1, p(3, 1))?, 1, "straight in");
        r.set_swims(1, false)?;
        r.tick();
        assert_eq!(pos(&r, 1), Some(p(3, 1)), "already on its way");
        Ok(())
    }

    #[test]
    fn with_layout_keeps_what_fits() -> Result<(), RoomError> {
        let table = ItemShape {
            width: 1,
            length: 1,
            height: 2,
            sittable: false,
            walkable: false,
            stackable: true,
            wall: false,
            one_way: false,
        };
        let lamp = ItemShape {
            stackable: false,
            ..table
        };
        let mut r = room("d000\n0000");
        let placed = [
            r.place_item(1, table, p(1, 0), 0),
            r.place_item(2, lamp, p(1, 0), 0),
            r.place_item(3, table, p(3, 1), 0),
            r.place_item(4, table, p(2, 1), 0),
        ];
        assert!(placed.iter().all(Result::is_ok));
        r.add_avatar(7)?;
        r.add_avatar(8)?;
        r.place_avatar(7, p(3, 0))?;
        r.place_avatar(8, p(1, 1))?;
        r.walk_to(8, p(0, 1))?;

        // Column 3 is gone, the door moved onto (2, 1), and (1, 1) is
        // raised.
        let layout = RoomLayout::parse("000\n01d").map_err(|_| RoomError::NoRoute)?;
        let (new, removed) = r.with_layout(layout);
        assert_eq!(removed, vec![3, 4], "off the floor, and on the door");
        assert_eq!(
            new.furniture().get(2).map(|i| i.z),
            Some(2),
            "still on the table"
        );
        assert_eq!(pos(&new, 7), Some(p(2, 1)), "its tile is gone: the door");
        assert_eq!(pos(&new, 8), Some(p(1, 1)));
        assert_eq!(new.avatar(8).map(Avatar::z), Some(2));
        assert!(new.avatars().all(|(_, a)| !a.is_walking()));
        Ok(())
    }

    #[test]
    fn avatars_enter_at_the_door() -> Result<(), RoomError> {
        let mut r = room("000\nd00");
        r.add_avatar(1)?;
        r.add_avatar(2)?;
        assert_eq!(pos(&r, 1), Some(p(0, 1)));
        assert_eq!(pos(&r, 2), Some(p(0, 1)));
        assert_eq!(r.add_avatar(1).err(), Some(RoomError::AlreadyInRoom));
        assert!(r.remove_avatar(2).is_some());
        assert_eq!(r.avatars().count(), 1);
        Ok(())
    }

    #[test]
    fn walk_one_tile_per_tick() -> Result<(), RoomError> {
        let mut r = room("d0000");
        r.add_avatar(7)?;
        assert_eq!(r.walk_to(7, p(3, 0))?, 3);
        for x in 1..=3 {
            let steps = r.tick();
            assert_eq!(
                steps,
                vec![Step {
                    id: 7,
                    from: p(x - 1, 0),
                    to: p(x, 0),
                    z: 0
                }]
            );
        }
        assert!(r.tick().is_empty());
        assert_eq!(r.avatar(7).and_then(Avatar::goal), None);
        Ok(())
    }

    #[test]
    fn steps_carry_the_new_height() -> Result<(), RoomError> {
        let mut r = room("d12");
        r.add_avatar(1)?;
        r.walk_to(1, p(2, 0))?;
        assert_eq!(r.tick().first().map(|s| s.z), Some(2));
        assert_eq!(r.tick().first().map(|s| s.z), Some(4));
        assert_eq!(r.avatar(1).map(Avatar::z), Some(4));
        Ok(())
    }

    #[test]
    fn errors() -> Result<(), RoomError> {
        let mut r = room("d0x0\n0000");
        assert_eq!(r.walk_to(1, p(1, 0)), Err(RoomError::UnknownAvatar));
        r.add_avatar(1)?;
        assert_eq!(r.walk_to(1, p(2, 0)), Err(RoomError::NoRoute));
        assert_eq!(r.walk_to(1, p(0, 0)), Ok(0));
        assert_eq!(r.stop(9), Err(RoomError::UnknownAvatar));
        assert_eq!(
            RoomError::NoRoute.to_string(),
            "that tile cannot be reached"
        );
        Ok(())
    }

    #[test]
    fn walks_around_someone_standing_still() -> Result<(), RoomError> {
        let mut r = room("000\nd00\n000");
        r.add_avatar(1)?;
        r.add_avatar(2)?;
        // 1 stands in the middle.
        r.walk_to(1, p(1, 1))?;
        r.tick();
        assert_eq!(pos(&r, 1), Some(p(1, 1)));
        // 2 walks from the door straight through the middle, so it detours.
        r.walk_to(2, p(2, 1))?;
        assert_eq!(
            r.avatar(2).map(|a| a.route().collect::<Vec<_>>()),
            Some(vec![p(1, 1), p(2, 1)])
        );
        let mut visited = vec![];
        for _ in 0..4 {
            for s in r.tick() {
                assert!(can_step(r.layout(), s.from, s.to));
                visited.push(s.to);
            }
        }
        assert!(!visited.contains(&p(1, 1)));
        assert_eq!(pos(&r, 2), Some(p(2, 1)));
        assert_eq!(pos(&r, 1), Some(p(1, 1)));
        Ok(())
    }

    #[test]
    fn walks_through_someone_when_the_plek_allows_it() -> Result<(), RoomError> {
        let mut r = room("000\nd00\n000");
        r.set_walk_through(true);
        r.add_avatar(1)?;
        r.add_avatar(2)?;
        r.walk_to(1, p(1, 1))?;
        r.tick();
        // 2 walks straight through 1 and stops on the far side.
        r.walk_to(2, p(2, 1))?;
        let visited: Vec<TilePos> = (0..3).flat_map(|_| r.tick()).map(|s| s.to).collect();
        assert_eq!(visited, vec![p(1, 1), p(2, 1)]);
        // And may stand on the same tile as someone else.
        r.walk_to(2, p(1, 1))?;
        r.tick();
        assert_eq!(pos(&r, 2), Some(p(1, 1)));
        assert_eq!(pos(&r, 1), Some(p(1, 1)));
        Ok(())
    }

    #[test]
    fn stops_before_an_occupied_goal() -> Result<(), RoomError> {
        let mut r = room("d000");
        r.add_avatar(1)?;
        r.add_avatar(2)?;
        r.walk_to(1, p(3, 0))?;
        for _ in 0..3 {
            r.tick();
        }
        r.walk_to(2, p(3, 0))?;
        for _ in 0..5 {
            r.tick();
        }
        assert_eq!(pos(&r, 2), Some(p(2, 0)));
        assert!(!r.avatar(2).is_some_and(Avatar::is_walking));
        Ok(())
    }

    #[test]
    fn gives_up_when_the_way_stays_blocked() -> Result<(), RoomError> {
        // A one-tile-wide corridor with someone standing in it.
        let mut r = room("d000");
        r.add_avatar(1)?;
        r.add_avatar(2)?;
        r.walk_to(1, p(2, 0))?;
        r.tick();
        r.tick();
        r.walk_to(2, p(3, 0))?;
        r.tick(); // 2 -> (1,0)
        for _ in 0..MAX_WAIT_TICKS {
            assert!(r.tick().is_empty());
        }
        assert_eq!(pos(&r, 2), Some(p(1, 0)));
        assert!(!r.avatar(2).is_some_and(Avatar::is_walking));
        Ok(())
    }

    #[test]
    fn a_queue_walks_together() -> Result<(), RoomError> {
        let mut r = room("d0000");
        r.add_avatar(1)?;
        r.add_avatar(2)?;
        r.walk_to(1, p(1, 0))?;
        r.tick();
        // 1 in front at (1,0), 2 behind at the door; both walk right.
        r.walk_to(1, p(4, 0))?;
        r.walk_to(2, p(3, 0))?;
        let steps = r.tick();
        assert_eq!(steps.len(), 2, "{steps:?}");
        assert_eq!(pos(&r, 1), Some(p(2, 0)));
        assert_eq!(pos(&r, 2), Some(p(1, 0)));
        Ok(())
    }

    fn table() -> ItemShape {
        ItemShape {
            width: 1,
            length: 3,
            height: 3,
            sittable: false,
            walkable: false,
            stackable: true,
            wall: false,
            one_way: false,
        }
    }

    #[test]
    fn avatars_walk_around_spul_and_sit_on_chairs() -> Result<(), RoomError> {
        let mut r = room("00000\n00000\nd0000\n00000\n");
        r.add_avatar(1)?;
        // A wall of tables across the middle column, one gap at the bottom.
        r.place_item(10, table(), TilePos::new(2, 0), 0)
            .expect("table fits");
        let chair = ItemShape {
            width: 1,
            length: 1,
            height: 1,
            sittable: true,
            walkable: false,
            stackable: false,
            wall: false,
            one_way: false,
        };
        r.place_item(11, chair, TilePos::new(4, 0), 0)
            .expect("chair fits");
        r.walk_to(1, TilePos::new(4, 0))?;
        let mut path = Vec::new();
        for _ in 0..20 {
            path.extend(r.tick().into_iter().map(|s| s.to));
        }
        assert!(
            path.iter().all(|t| t.x != 2 || t.y == 3),
            "walked through a table: {path:?}"
        );
        assert_eq!(
            r.avatar(1).map(|a| (a.pos(), a.z())),
            Some((TilePos::new(4, 0), 1))
        );
        assert!(r.is_seated(1));
        // Nothing goes on a chair, and a table not on someone standing.
        assert_eq!(
            r.place_item(12, table(), TilePos::new(4, 0), 0),
            Err(PlaceError::NotStackable)
        );
        r.walk_to(1, TilePos::new(0, 1))?;
        for _ in 0..10 {
            r.tick();
        }
        assert_eq!(
            r.place_item(13, table(), TilePos::new(0, 0), 0),
            Err(PlaceError::Occupied)
        );
        Ok(())
    }

    #[test]
    fn spul_dropped_in_the_way_is_walked_around() -> Result<(), RoomError> {
        let mut r = room("00000\n00000\nd0000\n00000\n");
        r.add_avatar(1)?;
        r.walk_to(1, TilePos::new(4, 2))?;
        r.tick();
        r.place_item(10, table(), TilePos::new(2, 1), 0)
            .expect("table fits");
        for _ in 0..20 {
            for step in r.tick() {
                assert!(
                    !(step.to.x == 2 && (1..=3).contains(&step.to.y)),
                    "{step:?}"
                );
            }
        }
        assert_eq!(r.avatar(1).map(Avatar::pos), Some(TilePos::new(4, 2)));
        Ok(())
    }

    #[test]
    fn items_can_be_renamed() {
        let mut r = room("00000\n00000\nd0000\n00000\n");
        r.place_item(1, table(), TilePos::new(2, 0), 0)
            .expect("table fits");
        r.place_item(2, table(), TilePos::new(4, 0), 0)
            .expect("table fits");
        assert!(!r.rename_item(1, 2), "id taken");
        assert!(!r.rename_item(7, 8), "unknown item");
        assert!(r.rename_item(1, 100));
        assert!(r.furniture().get(1).is_none());
        assert_eq!(
            r.furniture().get(100).map(|i| i.pos),
            Some(TilePos::new(2, 0))
        );
    }

    #[test]
    fn avatars_can_be_put_on_walkable_tiles() -> Result<(), RoomError> {
        let mut r = room("00000\n00000\nd0000\n00000\n");
        r.add_avatar(1)?;
        r.walk_to(1, TilePos::new(4, 3))?;
        r.place_avatar(1, TilePos::new(3, 0))?;
        let avatar = r.avatar(1).expect("avatar");
        assert_eq!(
            (avatar.pos(), avatar.is_walking()),
            (TilePos::new(3, 0), false)
        );
        r.place_item(10, table(), TilePos::new(1, 0), 0)
            .expect("table fits");
        assert_eq!(
            r.place_avatar(1, TilePos::new(1, 1)),
            Err(RoomError::NoRoute)
        );
        assert_eq!(
            r.place_avatar(1, TilePos::new(9, 9)),
            Err(RoomError::NoRoute)
        );
        assert_eq!(
            r.place_avatar(2, TilePos::new(0, 0)),
            Err(RoomError::UnknownAvatar)
        );
        Ok(())
    }

    #[test]
    fn a_gate_lets_you_through_one_way_only() -> Result<(), RoomError> {
        // A wall of tables across the middle row with a gate in the gap,
        // facing +y: from the top half to the bottom half only.
        let mut r = room("d0000\n00000\n00000\n00000\n00000");
        let wall = ItemShape {
            width: 2,
            length: 1,
            ..table()
        };
        r.place_item(10, wall, p(0, 2), 0).expect("fits");
        r.place_item(11, wall, p(3, 2), 0).expect("fits");
        let gate = ItemShape {
            width: 1,
            length: 1,
            height: 0,
            sittable: false,
            walkable: true,
            stackable: false,
            wall: false,
            one_way: true,
        };
        r.place_item(12, gate, p(2, 2), 0).expect("fits");
        r.add_avatar(1)?;
        r.walk_to(1, p(2, 4))?;
        let mut path = Vec::new();
        for _ in 0..12 {
            path.extend(r.tick().into_iter().map(|s| (s.from, s.to)));
        }
        assert_eq!(pos(&r, 1), Some(p(2, 4)), "{path:?}");
        assert!(path.contains(&(p(2, 1), p(2, 2))), "straight in: {path:?}");
        assert!(path.contains(&(p(2, 2), p(2, 3))), "straight out: {path:?}");
        // And not back again.
        assert_eq!(r.walk_to(1, p(0, 0)), Err(RoomError::NoRoute));
        // Not in from the side or from the front either.
        let floor = r.floor();
        assert!(!can_step(&floor, p(2, 3), p(2, 2)));
        assert!(!can_step(&floor, p(1, 1), p(2, 2)));
        // Turned the other way round, the way back opens.
        r.move_item(12, p(2, 2), 4).expect("turns");
        r.walk_to(1, p(0, 0))?;
        for _ in 0..12 {
            r.tick();
        }
        assert_eq!(pos(&r, 1), Some(p(0, 0)));
        Ok(())
    }
}
