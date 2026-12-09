//! Rolpaden: tegels die wie erop stilstaat, en spul dat erop staat, elke
//! tick één tegel verder schuiven in de richting waarin ze wijzen. Een rij
//! rolpaden achter elkaar is zo een lopende band.
//!
//! De wereld weet niet welk spul een rolpad is; dat zegt de aanroeper met
//! een predicaat op het item-id.

use std::collections::BTreeSet;

use super::{Room, Step};
use crate::TilePos;
use crate::items::{Floor, Item};
use crate::path::{Terrain, can_step};

/// De tegel die een rolpad met draaiing `rot` op schuift: de kant waarop
/// hij wijst, net als waar een stoel met die draaiing heen kijkt. 0 wijst
/// naar `+y`, 2 naar `-x`, 4 naar `-y` en 6 naar `+x`.
pub fn roll_offset(rot: u8) -> (i16, i16) {
    match rot {
        2 => (-1, 0),
        4 => (0, -1),
        6 => (1, 0),
        _ => (0, 1),
    }
}

/// Wat de rolpaden in één tick verschoven.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rolled<K> {
    /// De avatars, elk één tegel.
    pub avatars: Vec<Step<K>>,
    /// Het spul, met zijn nieuwe plek al in de kamer.
    pub items: Vec<u64>,
}

impl<K> Default for Rolled<K> {
    fn default() -> Self {
        Self {
            avatars: Vec::new(),
            items: Vec::new(),
        }
    }
}

impl<K> Rolled<K> {
    pub fn is_empty(&self) -> bool {
        self.avatars.is_empty() && self.items.is_empty()
    }
}

/// Hoe het één rolpad in een ronde verging.
enum Outcome {
    /// Er staat niets op dat mee kan: klaar voor deze tick.
    Nothing,
    /// Iets schoof door.
    Moved,
    /// De volgende tegel is (nog) bezet; misschien later in de tick wel vrij.
    Blocked,
}

impl<K: Copy + Ord> Room<K> {
    /// Laat elk rolpad één tegel verder schuiven wat erop staat: avatars
    /// die stilstaan (lopers laat hij met rust, net als `resting`, wie deze
    /// tick al een stap zette) en een stuk spul van één tegel dat direct op
    /// het rolpad staat, met wie erop zit of staat. Een rolpad dat
    /// zelf op een rolpad ligt, gaat niet mee.
    ///
    /// Elke avatar en elk stuk spul schuift hoogstens één tegel per tick.
    /// Een rij schuift als één geheel: wie vooraan staat, gaat eerst, zodat
    /// de tegel erachter vrijkomt. Waar de volgende tegel bezet is, geen
    /// vloer, of te hoog om op te stappen, blijft alles staan.
    pub fn roll(&mut self, is_rolpad: impl Fn(u64) -> bool, resting: &BTreeSet<K>) -> Rolled<K> {
        let pads: Vec<(u64, Item)> = self
            .furniture
            .iter()
            .filter(|&(id, item)| !item.shape.wall && is_rolpad(id))
            .map(|(id, &item)| (id, item))
            .collect();
        let mut rolled = Rolled::default();
        if pads.is_empty() {
            return rolled;
        }
        let mut moved_avatars = resting.clone();
        let mut moved_items = BTreeSet::new();
        let mut done = BTreeSet::new();
        loop {
            let mut progress = false;
            for (id, pad) in &pads {
                if done.contains(id) {
                    continue;
                }
                let outcome = self.roll_pad(
                    *id,
                    pad,
                    &is_rolpad,
                    &mut moved_avatars,
                    &mut moved_items,
                    &mut rolled,
                );
                match outcome {
                    Outcome::Nothing => {
                        done.insert(*id);
                    }
                    Outcome::Moved => {
                        done.insert(*id);
                        progress = true;
                    }
                    Outcome::Blocked => {}
                }
            }
            if !progress {
                break;
            }
        }
        rolled
    }

    fn roll_pad(
        &mut self,
        pad_id: u64,
        pad: &Item,
        is_rolpad: &impl Fn(u64) -> bool,
        moved_avatars: &mut BTreeSet<K>,
        moved_items: &mut BTreeSet<u64>,
        rolled: &mut Rolled<K>,
    ) -> Outcome {
        let from = pad.pos;
        let (dx, dy) = roll_offset(pad.rot);
        let Some(to) = from.offset(dx, dy) else {
            return Outcome::Nothing;
        };
        // Wat er direct op het rolpad staat.
        let rider = self
            .furniture
            .iter()
            .find(|&(id, item)| {
                // Boven het rolpad, in de volgorde van `top_at`: een kleed
                // eronder telt niet.
                id != pad_id
                    && !item.shape.wall
                    && item.z == pad.top()
                    && (item.top(), id) > (pad.top(), pad_id)
                    && item.covers(from)
            })
            .map(|(id, &item)| (id, item));
        let standing: Vec<K> = self
            .avatars
            .iter()
            // Wie nog midden in een stap zit, laat hij ook met rust.
            .filter(|(id, a)| {
                a.pos == from && !a.is_walking() && a.rest == 0 && !moved_avatars.contains(id)
            })
            .map(|(&id, _)| id)
            .collect();
        let someone_at = |room: &Self, tile: TilePos| room.avatars.values().any(|a| a.pos == tile);

        match rider {
            Some((id, item)) => {
                let carries = item.shape.size(item.rot) == (1, 1)
                    && !is_rolpad(id)
                    && !moved_items.contains(&id);
                if !carries {
                    return Outcome::Nothing;
                }
                if someone_at(self, to) {
                    return Outcome::Blocked;
                }
                if self.move_item(id, to, item.rot).is_err() {
                    return Outcome::Blocked;
                }
                moved_items.insert(id);
                rolled.items.push(id);
                // Wie erop zit of staat, gaat mee.
                self.slide(&standing, from, to, moved_avatars, rolled);
                Outcome::Moved
            }
            None => {
                if standing.is_empty() {
                    return Outcome::Nothing;
                }
                if someone_at(self, to) {
                    return Outcome::Blocked;
                }
                let floor = Floor {
                    layout: &self.layout,
                    furniture: &self.furniture,
                };
                let dry = self.layout.is_water(to)
                    && standing
                        .iter()
                        .any(|id| self.avatars.get(id).is_some_and(|a| !a.swims));
                if !can_step(&floor, from, to) || dry {
                    return Outcome::Blocked;
                }
                self.slide(&standing, from, to, moved_avatars, rolled);
                Outcome::Moved
            }
        }
    }

    /// Zet de avatars `ids` van `from` op `to`.
    fn slide(
        &mut self,
        ids: &[K],
        from: TilePos,
        to: TilePos,
        moved_avatars: &mut BTreeSet<K>,
        rolled: &mut Rolled<K>,
    ) {
        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        let z = floor.height(to);
        for &id in ids {
            let Some(avatar) = self.avatars.get_mut(&id) else {
                continue;
            };
            let z = z.unwrap_or(avatar.z);
            avatar.pos = to;
            avatar.z = z;
            moved_avatars.insert(id);
            rolled.avatars.push(Step { id, from, to, z });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Avatar, ItemShape, RoomLayout};

    const ROOM: &str = "\
000000
000000
000000
d00000
";

    fn room() -> Room<u32> {
        Room::new(RoomLayout::parse(ROOM).expect("geldige plattegrond"))
    }

    fn pad() -> ItemShape {
        ItemShape {
            width: 1,
            length: 1,
            height: 0,
            sittable: false,
            walkable: true,
            stackable: true,
            wall: false,
            one_way: false,
        }
    }

    fn chair() -> ItemShape {
        ItemShape {
            width: 1,
            length: 1,
            height: 1,
            sittable: true,
            walkable: false,
            stackable: false,
            wall: false,
            one_way: false,
        }
    }

    fn crate_box() -> ItemShape {
        ItemShape {
            sittable: false,
            ..chair()
        }
    }

    /// Rolpaden hebben ids onder de 100.
    fn is_pad(id: u64) -> bool {
        id < 100
    }

    fn put_avatar(room: &mut Room<u32>, id: u32, pos: TilePos) {
        room.add_avatar(id).expect("nieuw");
        room.place_avatar(id, pos).expect("past");
    }

    #[test]
    fn rolpaden_wijzen_waar_stoelen_heen_kijken() {
        assert_eq!(roll_offset(0), (0, 1));
        assert_eq!(roll_offset(2), (-1, 0));
        assert_eq!(roll_offset(4), (0, -1));
        assert_eq!(roll_offset(6), (1, 0));
    }

    #[test]
    fn wie_stilstaat_schuift_een_tegel_door() {
        let mut room = room();
        room.place_item(1, pad(), TilePos::new(2, 1), 6)
            .expect("past");
        put_avatar(&mut room, 7, TilePos::new(2, 1));
        let rolled = room.roll(is_pad, &BTreeSet::new());
        assert_eq!(rolled.avatars.len(), 1);
        assert_eq!(room.avatar(7).map(Avatar::pos), Some(TilePos::new(3, 1)));
        // Van het rolpad af: daar blijft het.
        let rolled = room.roll(is_pad, &BTreeSet::new());
        assert!(rolled.is_empty());
    }

    #[test]
    fn een_rij_rolpaden_is_een_band_die_als_geheel_schuift() {
        let mut room = room();
        for (id, x) in [(1, 1), (2, 2), (3, 3)] {
            room.place_item(id, pad(), TilePos::new(x, 2), 6)
                .expect("past");
        }
        put_avatar(&mut room, 7, TilePos::new(1, 2));
        put_avatar(&mut room, 8, TilePos::new(2, 2));
        put_avatar(&mut room, 9, TilePos::new(3, 2));
        let rolled = room.roll(is_pad, &BTreeSet::new());
        assert_eq!(rolled.avatars.len(), 3, "de voorste maakt plaats");
        assert_eq!(room.avatar(7).map(Avatar::pos), Some(TilePos::new(2, 2)));
        assert_eq!(room.avatar(9).map(Avatar::pos), Some(TilePos::new(4, 2)));
    }

    #[test]
    fn lopers_en_wie_net_stapte_blijven_staan() {
        let mut room = room();
        room.place_item(1, pad(), TilePos::new(2, 1), 0)
            .expect("past");
        put_avatar(&mut room, 7, TilePos::new(2, 1));
        let rolled = room.roll(is_pad, &BTreeSet::from([7]));
        assert!(rolled.is_empty());
        room.walk_to(7, TilePos::new(5, 1)).expect("route");
        assert!(room.roll(is_pad, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn een_bezette_of_hoge_tegel_houdt_het_rolpad_tegen() {
        let mut room = room();
        room.place_item(1, pad(), TilePos::new(2, 1), 6)
            .expect("past");
        room.place_item(200, crate_box(), TilePos::new(3, 1), 0)
            .expect("past");
        put_avatar(&mut room, 7, TilePos::new(2, 1));
        assert!(room.roll(is_pad, &BTreeSet::new()).is_empty());
        // Een avatar die er stilstaat, houdt het ook tegen.
        room.place_item(2, pad(), TilePos::new(2, 3), 6)
            .expect("past");
        put_avatar(&mut room, 8, TilePos::new(2, 3));
        put_avatar(&mut room, 9, TilePos::new(3, 3));
        assert!(room.roll(is_pad, &BTreeSet::new()).is_empty());
        // Aan de rand van de vloer gaat het niet verder.
        room.place_item(3, pad(), TilePos::new(5, 0), 4)
            .expect("past");
        put_avatar(&mut room, 10, TilePos::new(5, 0));
        assert!(room.roll(is_pad, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn spul_op_het_rolpad_gaat_mee_met_wie_erop_zit() {
        let mut room = room();
        room.place_item(1, pad(), TilePos::new(2, 1), 0)
            .expect("past");
        room.place_item(200, chair(), TilePos::new(2, 1), 2)
            .expect("past op het rolpad");
        put_avatar(&mut room, 7, TilePos::new(2, 1));
        let rolled = room.roll(is_pad, &BTreeSet::new());
        assert_eq!(rolled.items, vec![200]);
        let chair = room.furniture().get(200).copied().expect("stoel");
        assert_eq!((chair.pos, chair.rot, chair.z), (TilePos::new(2, 2), 2, 0));
        assert_eq!(room.avatar(7).map(Avatar::pos), Some(TilePos::new(2, 2)));
        assert_eq!(room.avatar(7).map(Avatar::z), Some(1), "op de stoel");
    }

    #[test]
    fn een_kleed_onder_het_rolpad_houdt_niets_tegen() {
        let mut room = room();
        let rug = ItemShape {
            width: 2,
            length: 2,
            ..pad()
        };
        room.place_item(1, rug, TilePos::new(1, 1), 0)
            .expect("past");
        room.place_item(2, pad(), TilePos::new(2, 1), 6)
            .expect("past op het kleed");
        put_avatar(&mut room, 7, TilePos::new(2, 1));
        assert_eq!(room.roll(|id| id == 2, &BTreeSet::new()).avatars.len(), 1);
    }

    #[test]
    fn een_rolpad_op_een_rolpad_gaat_niet_mee() {
        let mut room = room();
        room.place_item(1, pad(), TilePos::new(2, 1), 0)
            .expect("past");
        room.place_item(2, pad(), TilePos::new(2, 1), 0)
            .expect("past erop");
        assert!(room.roll(is_pad, &BTreeSet::new()).items.is_empty());
    }
}
