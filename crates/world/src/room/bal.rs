//! Een bal die rolt: elke stap gaat hij één tegel verder, als dat mag.
//! Hoe hard hij gaat en wanneer hij stilvalt, houdt de aanroeper bij; de
//! wereld zegt alleen of de volgende tegel vrij is.

use super::Room;
use crate::items::Floor;
use crate::path::can_step;

/// Hoe één stap van een bal afliep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalStap {
    /// Hij rolde een tegel verder; zijn plek in de kamer is al bijgewerkt.
    Gerold,
    /// Er stond iets in de weg. Met het id van het spul dat bovenop de
    /// volgende tegel staat, als dat spul de weg verspert (zoals een doel).
    Botst(Option<u64>),
}

impl<K: Copy + Ord> Room<K> {
    /// Laat bal `id` één tegel rollen in de richting `(dx, dy)` (elk -1, 0
    /// of 1). Hij rolt niet tegen een avatar aan, niet van de vloer af,
    /// niet hoger dan een avatar kan stappen, en niet op spul waar niets op
    /// mag. Een bal onder ander spul blijft liggen.
    pub fn rol_bal(&mut self, id: u64, (dx, dy): (i16, i16)) -> BalStap {
        let Some(bal) = self.furniture.get(id).copied() else {
            return BalStap::Botst(None);
        };
        let from = bal.pos;
        let Some(to) = from.offset(dx, dy) else {
            return BalStap::Botst(None);
        };
        // Wat bovenop de volgende tegel staat en de weg verspert.
        let muur = self
            .furniture
            .top_at(to, None)
            .filter(|(_, item)| !item.shape.walkable && !item.shape.sittable)
            .map(|(id, _)| id);
        if self.avatars.values().any(|a| a.pos == to) {
            return BalStap::Botst(None);
        }
        let floor = Floor {
            layout: &self.layout,
            furniture: &self.furniture,
        };
        if !can_step(&floor, from, to) {
            return BalStap::Botst(muur);
        }
        match self.move_item(id, to, bal.rot) {
            Ok(_) => BalStap::Gerold,
            Err(_) => BalStap::Botst(muur),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemShape, RoomLayout, TilePos};

    const ROOM: &str = "\
00000
00000
00000
d0000
";

    fn room() -> Room<u32> {
        Room::new(RoomLayout::parse(ROOM).expect("geldige plattegrond"))
    }

    fn bal() -> ItemShape {
        ItemShape {
            width: 1,
            length: 1,
            height: 0,
            sittable: false,
            walkable: true,
            stackable: false,
            wall: false,
            one_way: false,
        }
    }

    fn doel() -> ItemShape {
        ItemShape {
            width: 2,
            length: 1,
            height: 4,
            walkable: false,
            ..bal()
        }
    }

    fn pos(room: &Room<u32>, id: u64) -> Option<TilePos> {
        room.furniture().get(id).map(|i| i.pos)
    }

    #[test]
    fn een_bal_rolt_tot_de_rand_van_de_vloer() {
        let mut room = room();
        room.place_item(1, bal(), TilePos::new(2, 1), 0)
            .expect("past");
        assert_eq!(room.rol_bal(1, (1, 0)), BalStap::Gerold);
        assert_eq!(room.rol_bal(1, (1, 0)), BalStap::Gerold);
        assert_eq!(pos(&room, 1), Some(TilePos::new(4, 1)));
        assert_eq!(room.rol_bal(1, (1, 0)), BalStap::Botst(None), "rand");
        assert_eq!(pos(&room, 1), Some(TilePos::new(4, 1)));
    }

    #[test]
    fn een_doel_houdt_hem_tegen_en_zegt_wie_het_is() {
        let mut room = room();
        room.place_item(1, bal(), TilePos::new(1, 1), 0)
            .expect("past");
        room.place_item(2, doel(), TilePos::new(3, 1), 0)
            .expect("past");
        assert_eq!(room.rol_bal(1, (1, 0)), BalStap::Gerold);
        assert_eq!(room.rol_bal(1, (1, 0)), BalStap::Botst(Some(2)));
        assert_eq!(pos(&room, 1), Some(TilePos::new(2, 1)));
    }

    #[test]
    fn een_bal_rolt_niet_door_een_avatar() {
        let mut room = room();
        room.place_item(1, bal(), TilePos::new(1, 2), 0)
            .expect("past");
        room.add_avatar(7).expect("nieuw");
        room.place_avatar(7, TilePos::new(1, 1)).expect("past");
        assert_eq!(room.rol_bal(1, (0, -1)), BalStap::Botst(None));
        assert_eq!(room.rol_bal(1, (0, 1)), BalStap::Gerold);
    }

    #[test]
    fn een_bal_die_er_niet_meer_is_botst() {
        let mut room = room();
        assert_eq!(room.rol_bal(9, (1, 0)), BalStap::Botst(None));
    }
}
