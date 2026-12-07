//! A room with avatars walking on it, advanced one step per [`Room::tick`].
//!
//! The server calls `tick()` every 500 ms. Each walking avatar moves at most
//! one tile per tick. Routes are planned without looking at other avatars;
//! an avatar only checks for others when it is about to enter a tile. If the
//! tile is taken, it plans around the avatars standing there, and if that
//! fails it waits a few ticks before giving up.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::path::find_path;
use crate::{Height, RoomLayout, TilePos};

/// Ticks an avatar waits for a blocked tile before it drops its route.
const MAX_WAIT_TICKS: u8 = 4;

/// An avatar in a room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Avatar {
    pos: TilePos,
    z: Height,
    goal: Option<TilePos>,
    route: VecDeque<TilePos>,
    waited: u8,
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

/// A room: a layout plus the avatars in it, keyed by an id type the caller
/// chooses (the protocol's avatar id).
#[derive(Clone, Debug)]
pub struct Room<K> {
    layout: RoomLayout,
    avatars: BTreeMap<K, Avatar>,
}

impl<K: Copy + Ord> Room<K> {
    pub fn new(layout: RoomLayout) -> Self {
        Self {
            layout,
            avatars: BTreeMap::new(),
        }
    }

    pub fn layout(&self) -> &RoomLayout {
        &self.layout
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
            waited: 0,
        };
        Ok(self.avatars.entry(id).or_insert(avatar))
    }

    pub fn remove_avatar(&mut self, id: K) -> Option<Avatar> {
        self.avatars.remove(&id)
    }

    /// Plans a route for `id` to `goal`, replacing any route it had. Other
    /// avatars are ignored here. Returns the number of steps; 0 means it is
    /// already there.
    pub fn walk_to(&mut self, id: K, goal: TilePos) -> Result<usize, RoomError> {
        let avatar = self.avatars.get_mut(&id).ok_or(RoomError::UnknownAvatar)?;
        let route =
            find_path(&self.layout, avatar.pos, goal, |_| false).ok_or(RoomError::NoRoute)?;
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

    /// Moves every walking avatar at most one tile, in id order, and returns
    /// the moves. A tile left earlier in the same tick is free for avatars
    /// later in the order, so a queue of avatars walks as one.
    pub fn tick(&mut self) -> Vec<Step<K>> {
        let mut occupied: BTreeMap<TilePos, usize> = BTreeMap::new();
        for a in self.avatars.values() {
            *occupied.entry(a.pos).or_default() += 1;
        }
        let mut steps = Vec::new();
        let walking: Vec<K> = self
            .avatars
            .iter()
            .filter(|(_, a)| a.is_walking())
            .map(|(&id, _)| id)
            .collect();

        for id in walking {
            let Some(avatar) = self.avatars.get_mut(&id) else {
                continue;
            };
            let Some(next) = avatar.route.front().copied() else {
                continue;
            };
            let free = |t: TilePos| occupied.get(&t).is_none_or(|&n| n == 0);

            let next = if free(next) {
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
                    find_path(&self.layout, avatar.pos, goal, |t| others.contains(&t))
                });
                match detour {
                    Some(route) if !route.is_empty() => {
                        avatar.route = route.into();
                        avatar.route.front().copied()
                    }
                    _ => {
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
            let z = self.layout.height(next).unwrap_or(avatar.z);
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
}
