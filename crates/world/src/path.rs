//! Route planning with A* over eight directions.
//!
//! Walking rules:
//! - a step goes to one of the eight neighbouring tiles;
//! - a diagonal step may not cut a corner: both tiles beside it must be
//!   floor tiles;
//! - a step climbs at most [`MAX_STEP_UP`] half steps; going down has no
//!   limit;
//! - other avatars are not obstacles while planning (the caller decides
//!   what `blocked` means), only when entering a tile (see [`crate::Room`]).
//!
//! Straight steps cost 10, diagonal steps 14, so routes look natural.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::{Height, MAX_STEP_UP, TilePos};

/// Anything with a walkable height per tile: a bare layout now, a layout
/// with items on it later.
pub trait Terrain {
    /// The height an avatar stands at on `pos`, or `None` if it cannot stand
    /// there.
    fn height(&self, pos: TilePos) -> Option<Height>;

    /// Whether anything on the tiles, such as a one-way gate, forbids
    /// stepping from `from` to `to`. Only asked about neighbours.
    fn passes(&self, _from: TilePos, _to: TilePos) -> bool {
        true
    }
}

const DIRECTIONS: [(i16, i16); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
];

const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;

/// Upper bound on expanded tiles, so a bad request cannot keep the server
/// busy. Far above the largest layout (128 x 128).
const MAX_EXPANDED: usize = 1 << 16;

/// Whether one step from `from` to `to` follows the walking rules.
pub fn can_step<T: Terrain + ?Sized>(terrain: &T, from: TilePos, to: TilePos) -> bool {
    if !from.is_adjacent(to) {
        return false;
    }
    let (Some(h_from), Some(h_to)) = (terrain.height(from), terrain.height(to)) else {
        return false;
    };
    if i32::from(h_to) - i32::from(h_from) > i32::from(MAX_STEP_UP) {
        return false;
    }
    if !terrain.passes(from, to) {
        return false;
    }
    if from.x != to.x && from.y != to.y {
        // Diagonal: no cutting corners past missing tiles.
        let side_a = TilePos::new(to.x, from.y);
        let side_b = TilePos::new(from.x, to.y);
        if terrain.height(side_a).is_none() || terrain.height(side_b).is_none() {
            return false;
        }
    }
    true
}

/// The tiles one step away from `pos` that the walking rules allow.
pub fn neighbours<T: Terrain + ?Sized>(
    terrain: &T,
    pos: TilePos,
) -> impl Iterator<Item = TilePos> + '_ {
    DIRECTIONS
        .iter()
        .filter_map(move |&(dx, dy)| pos.offset(dx, dy))
        .filter(move |&next| can_step(terrain, pos, next))
}

/// A shortest route from `from` to `to`: the tiles to walk, without `from`
/// and ending with `to`. An empty route means already there. `None` means
/// no route: `to` is not a tile, is blocked, or cannot be reached.
///
/// `blocked` marks extra obstacles (for example, avatars standing still);
/// it is not asked about `from`.
pub fn find_path<T: Terrain + ?Sized>(
    terrain: &T,
    from: TilePos,
    to: TilePos,
    blocked: impl Fn(TilePos) -> bool,
) -> Option<Vec<TilePos>> {
    if terrain.height(to).is_none() || terrain.height(from).is_none() {
        return None;
    }
    if from == to {
        return Some(Vec::new());
    }
    if blocked(to) {
        return None;
    }

    let mut best: HashMap<TilePos, u32> = HashMap::from([(from, 0)]);
    let mut came_from: HashMap<TilePos, TilePos> = HashMap::new();
    // Min-heap on (f, then larger g first, then position) for a
    // deterministic order.
    let mut open = BinaryHeap::from([Reverse((estimate(from, to), Reverse(0u32), from))]);
    let mut expanded = 0usize;

    while let Some(Reverse((_, Reverse(g), pos))) = open.pop() {
        if pos == to {
            return Some(reconstruct(&came_from, from, to));
        }
        if best.get(&pos).is_some_and(|&b| g > b) {
            continue; // stale entry
        }
        expanded += 1;
        if expanded > MAX_EXPANDED {
            return None;
        }
        for next in neighbours(terrain, pos) {
            if blocked(next) {
                continue;
            }
            let cost = if next.x != pos.x && next.y != pos.y {
                DIAGONAL
            } else {
                STRAIGHT
            };
            let g_next = g + cost;
            if best.get(&next).is_none_or(|&b| g_next < b) {
                best.insert(next, g_next);
                came_from.insert(next, pos);
                open.push(Reverse((
                    g_next + estimate(next, to),
                    Reverse(g_next),
                    next,
                )));
            }
        }
    }
    None
}

/// Octile distance: exact on an empty floor, so A* stays optimal.
fn estimate(a: TilePos, b: TilePos) -> u32 {
    let dx = (i32::from(a.x) - i32::from(b.x)).unsigned_abs();
    let dy = (i32::from(a.y) - i32::from(b.y)).unsigned_abs();
    let (lo, hi) = (dx.min(dy), dx.max(dy));
    DIAGONAL * lo + STRAIGHT * (hi - lo)
}

fn reconstruct(came_from: &HashMap<TilePos, TilePos>, from: TilePos, to: TilePos) -> Vec<TilePos> {
    let mut route = vec![to];
    let mut pos = to;
    while let Some(&prev) = came_from.get(&pos) {
        if prev == from {
            break;
        }
        route.push(prev);
        pos = prev;
    }
    route.reverse();
    route
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RoomLayout;
    use proptest::prelude::*;

    fn layout(text: &str) -> RoomLayout {
        match RoomLayout::parse(text) {
            Ok(l) => l,
            Err(e) => panic!("test layout is invalid: {e}"),
        }
    }

    fn p(x: i16, y: i16) -> TilePos {
        TilePos::new(x, y)
    }

    fn route(l: &RoomLayout, from: TilePos, to: TilePos) -> Option<Vec<TilePos>> {
        find_path(l, from, to, |_| false)
    }

    #[test]
    fn straight_and_diagonal_on_open_floor() {
        let l = layout("d0000\n00000\n00000\n00000");
        assert_eq!(
            route(&l, p(0, 0), p(4, 0)),
            Some(vec![p(1, 0), p(2, 0), p(3, 0), p(4, 0)])
        );
        assert_eq!(
            route(&l, p(0, 0), p(3, 3)),
            Some(vec![p(1, 1), p(2, 2), p(3, 3)])
        );
        assert_eq!(route(&l, p(2, 2), p(2, 2)), Some(vec![]));
    }

    #[test]
    fn walks_around_an_obstacle() {
        let l = layout(
            "\
d0000
00x00
00x00
00x00
00000",
        );
        let r = route(&l, p(1, 2), p(3, 2)).unwrap_or_default();
        assert_eq!(r.last(), Some(&p(3, 2)));
        assert!(!r.contains(&p(2, 1)) && !r.contains(&p(2, 2)) && !r.contains(&p(2, 3)));
        // Around the end of the wall without cutting its corners:
        // (1,2) (1,1) (1,0) (2,0) (3,0) (3,1) (3,2), or the same via row 4.
        assert_eq!(r.len(), 6, "{r:?}");
        assert!(r.contains(&p(2, 0)) || r.contains(&p(2, 4)));
    }

    #[test]
    fn does_not_cut_corners() {
        // The direct diagonal (0,1)->(1,0) passes the hole at (0,0)... and
        // (1,1) is solid, so only the hole matters.
        let l = layout("x0\nd0");
        assert!(!can_step(&l, p(0, 1), p(1, 0)));
        assert_eq!(route(&l, p(0, 1), p(1, 0)), Some(vec![p(1, 1), p(1, 0)]));
    }

    #[test]
    fn climbs_one_level_per_step_and_drops_any() {
        let l = layout("d012\n0x02\n0002");
        assert!(can_step(&l, p(0, 0), p(1, 0)));
        assert!(can_step(&l, p(1, 0), p(2, 0)));
        assert!(!can_step(&l, p(2, 2), p(3, 2)), "0 -> 2 is too high");
        assert!(can_step(&l, p(3, 2), p(2, 2)), "2 -> 0 is a drop");
        // Up the stairs then over the high ledge.
        let r = route(&l, p(0, 2), p(3, 2)).unwrap_or_default();
        assert_eq!(r.last(), Some(&p(3, 2)));
        assert!(r.contains(&p(2, 0)), "the only way up is the stairs: {r:?}");
        // Down: straight off the ledge.
        assert_eq!(route(&l, p(3, 2), p(2, 2)), Some(vec![p(2, 2)]));
    }

    #[test]
    fn no_route_to_holes_or_blocked_goals() {
        let l = layout("d0\n0x");
        assert_eq!(route(&l, p(0, 0), p(1, 1)), None);
        assert_eq!(route(&l, p(0, 0), p(9, 9)), None);
        assert_eq!(find_path(&l, p(0, 0), p(1, 0), |q| q == p(1, 0)), None);
    }

    #[test]
    fn blocked_tiles_are_walked_around() {
        let l = layout("d00\n000\n000");
        let r = find_path(&l, p(0, 1), p(2, 1), |q| q == p(1, 1)).unwrap_or_default();
        assert_eq!(r.len(), 2);
        assert!(!r.contains(&p(1, 1)));
    }

    /// Random layouts: a rectangle of heights 0..=3 with some holes; the
    /// door is forced to (0, 0). Unreachable tiles are fine here, the layout
    /// validation is not under test.
    #[derive(Debug)]
    struct Grid {
        w: i16,
        h: i16,
        cells: Vec<Option<Height>>,
    }

    impl Terrain for Grid {
        fn height(&self, pos: TilePos) -> Option<Height> {
            if (0..self.w).contains(&pos.x) && (0..self.h).contains(&pos.y) {
                self.cells[(pos.y * self.w + pos.x) as usize]
            } else {
                None
            }
        }
    }

    fn grid() -> impl Strategy<Value = Grid> {
        (2i16..12, 2i16..12).prop_flat_map(|(w, h)| {
            let cell = prop_oneof![1 => Just(None), 5 => (0i16..4).prop_map(|z| Some(z * 2))];
            proptest::collection::vec(cell, (w * h) as usize).prop_map(move |mut cells| {
                cells[0] = Some(0);
                Grid { w, h, cells }
            })
        })
    }

    proptest! {
        /// Every route found is connected, follows the walking rules, ends
        /// at the goal and never visits a tile twice.
        #[test]
        fn routes_are_valid(g in grid(), tx in 0i16..12, ty in 0i16..12) {
            let start = p(0, 0);
            let goal = p(tx, ty);
            if let Some(r) = find_path(&g, start, goal, |_| false) {
                let mut prev = start;
                let mut seen = std::collections::HashSet::from([start]);
                for &step in &r {
                    prop_assert!(can_step(&g, prev, step), "{prev} -> {step}");
                    prop_assert!(seen.insert(step), "visited {step} twice");
                    prev = step;
                }
                prop_assert_eq!(prev, goal);
            } else {
                // No route: the goal is not a tile, or it is not in the set
                // of tiles reachable by flood fill.
                let mut seen = std::collections::HashSet::from([start]);
                let mut stack = vec![start];
                while let Some(q) = stack.pop() {
                    for n in neighbours(&g, q) {
                        if seen.insert(n) {
                            stack.push(n);
                        }
                    }
                }
                prop_assert!(!seen.contains(&goal), "missed a route to {goal}");
            }
        }

        /// On an open floor, the route is as short as possible.
        #[test]
        fn shortest_on_open_floor(w in 1i16..20, h in 1i16..20, tx in 0i16..20, ty in 0i16..20) {
            let g = Grid { w, h, cells: vec![Some(0); (w * h) as usize] };
            let goal = p(tx.min(w - 1), ty.min(h - 1));
            let r = find_path(&g, p(0, 0), goal, |_| false);
            prop_assert_eq!(r.map(|r| r.len()), Some(goal.x.max(goal.y) as usize));
        }
    }
}
