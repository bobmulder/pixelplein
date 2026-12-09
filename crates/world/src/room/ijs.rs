//! Schaatsijs: wie erop stapt, glijdt door in de richting waarin hij liep,
//! tot hij van het ijs af is of iets raakt. Welke tegels ijs zijn, en wie
//! glijdt, houdt de aanroeper bij; de wereld zet de stappen.

use super::{Room, Step};
use crate::items::Floor;
use crate::path::{Terrain, can_step};

/// Stukjes van een tick die één tegel glijden duurt: sneller dan lopen.
pub const GLIJ_PARTS: u8 = 3;

/// Hoe een poging om te glijden afliep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glij<K> {
    /// Een tegel verder.
    Stap(Step<K>),
    /// Nog midden in de vorige stap: later nog eens.
    Wacht,
    /// Iets in de weg, of de avatar is er niet meer: het glijden is voorbij.
    Klaar,
}

impl<K: Copy + Ord> Room<K> {
    /// Laat avatar `id` één tegel glijden in de richting `(dx, dy)`. Hij
    /// laat zijn route los: op ijs stuur je niet. Hij glijdt niet tegen
    /// een andere avatar aan (behalve waar door elkaar lopen mag), niet
    /// hoger dan een stap en, als hij niet mag zwemmen, niet het water in.
    pub fn glij(&mut self, id: K, (dx, dy): (i16, i16)) -> Glij<K> {
        let through = self.walk_through;
        let Some(avatar) = self.avatars.get(&id) else {
            return Glij::Klaar;
        };
        if avatar.rest > 0 {
            return Glij::Wacht;
        }
        let from = avatar.pos;
        let Some(to) = from.offset(dx, dy) else {
            return Glij::Klaar;
        };
        let bezet = !through
            && self
                .avatars
                .iter()
                .any(|(&other, a)| other != id && a.pos == to);
        let nat = !avatar.swims && self.layout.is_water(to);
        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        let z = floor.height(to);
        if bezet || nat || !can_step(&floor, from, to) {
            return Glij::Klaar;
        }
        let Some(avatar) = self.avatars.get_mut(&id) else {
            return Glij::Klaar;
        };
        avatar.stop();
        let z = z.unwrap_or(avatar.z);
        avatar.pos = to;
        avatar.z = z;
        avatar.rest = GLIJ_PARTS;
        Glij::Stap(Step { id, from, to, z })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Avatar, ItemShape, RoomLayout, TilePos};

    const ROOM: &str = "\
00000
00000
00000
d0000
";

    fn room() -> Room<u32> {
        Room::new(RoomLayout::parse(ROOM).expect("geldige plattegrond"))
    }

    fn kist() -> ItemShape {
        ItemShape {
            width: 1,
            length: 1,
            height: 1,
            sittable: false,
            walkable: false,
            stackable: false,
            wall: false,
            one_way: false,
        }
    }

    fn put_avatar(room: &mut Room<u32>, id: u32, pos: TilePos) {
        room.add_avatar(id).expect("nieuw");
        room.place_avatar(id, pos).expect("past");
    }

    fn uitlopen(room: &mut Room<u32>) {
        for _ in 0..GLIJ_PARTS {
            room.walk_part();
        }
    }

    #[test]
    fn glijden_gaat_tegel_voor_tegel_tot_er_iets_in_de_weg_staat() {
        let mut room = room();
        room.place_item(1, kist(), TilePos::new(4, 1), 0)
            .expect("past");
        put_avatar(&mut room, 7, TilePos::new(1, 1));
        assert!(matches!(room.glij(7, (1, 0)), Glij::Stap(_)));
        assert_eq!(room.glij(7, (1, 0)), Glij::Wacht, "eerst uitglijden");
        uitlopen(&mut room);
        assert!(matches!(room.glij(7, (1, 0)), Glij::Stap(_)));
        uitlopen(&mut room);
        assert_eq!(room.glij(7, (1, 0)), Glij::Klaar, "de kist");
        assert_eq!(room.avatar(7).map(Avatar::pos), Some(TilePos::new(3, 1)));
    }

    #[test]
    fn glijden_stopt_bij_een_ander_en_aan_de_rand() {
        let mut room = room();
        put_avatar(&mut room, 7, TilePos::new(1, 0));
        put_avatar(&mut room, 8, TilePos::new(1, 1));
        assert_eq!(room.glij(7, (0, 1)), Glij::Klaar);
        assert_eq!(room.glij(7, (0, -1)), Glij::Klaar, "rand van de vloer");
        assert_eq!(room.glij(9, (0, 1)), Glij::Klaar, "wie er niet is");
    }

    #[test]
    fn glijden_laat_de_route_los() {
        let mut room = room();
        put_avatar(&mut room, 7, TilePos::new(0, 0));
        room.walk_to(7, TilePos::new(0, 2)).expect("route");
        assert!(matches!(room.glij(7, (1, 0)), Glij::Stap(_)));
        let avatar = room.avatar(7).expect("avatar");
        assert!(!avatar.is_walking());
        assert_eq!(avatar.pos(), TilePos::new(1, 0));
    }
}
