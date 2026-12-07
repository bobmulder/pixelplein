//! The fixed Plekken every player can enter: the Plein, and the Proefplek
//! where everyone may try out spul until players have pleks of their own.

use pixelplein_protocol::{RoomId, RoomInfo, TilePos};

/// Id of the Plein, the big public Plek.
pub use pixelplein_protocol::{PLEIN_ID, PROEFPLEK_ID};

/// Most players in the Plein at once.
pub const PLEIN_MAX_USERS: u16 = 100;

/// Floor plan of the Plein: a square with a fountain (the hole in the
/// middle), a raised terrace at the back and steps up to it.
pub const PLEIN_LAYOUT: &str = "\
xxxxxxxxxxxxxxxx
x22222222222222x
x22222222222222x
x11111111111111x
x00000000000000x
x00000000000000x
x00000xxxx00000x
x00000xxxx00000x
x00000xxxx00000x
x00000xxxx00000x
x00000000000000x
x00000000000000x
x00000000000000x
d00000000000000x
x00000000000000x
xxxxxxxxxxxxxxxx
";

/// Most players in the Proefplek at once.
pub const PROEFPLEK_MAX_USERS: u16 = 25;

/// Floor plan of the Proefplek: a room with a raised corner.
pub const PROEFPLEK_LAYOUT: &str = "\
xxxxxxxxxxx
x000000011x
x000000011x
x000000000x
x000000000x
d000000000x
x000000000x
x000000000x
x000000000x
xxxxxxxxxxx
";

/// Spul the Proefplek starts with: catalogue key, tile and rotation.
pub const PROEFPLEK_SPUL: &[(&str, TilePos, u8)] = &[
    ("kleed", TilePos::new(3, 4), 0),
    ("tafel", TilePos::new(5, 5), 0),
    ("stoel", TilePos::new(4, 5), 2),
    ("stoel", TilePos::new(7, 6), 6),
    ("plant", TilePos::new(1, 1), 0),
    ("lamp", TilePos::new(9, 3), 0),
];

/// What the server knows about a Plek before it starts its actor.
#[derive(Debug, Clone)]
pub struct RoomDef {
    pub info: RoomInfo,
    pub layout: &'static str,
    /// Spul placed when the actor starts.
    pub spul: &'static [(&'static str, TilePos, u8)],
}

/// Looks up a Plek by id.
pub fn room_def(id: RoomId) -> Option<RoomDef> {
    match id {
        PLEIN_ID => Some(RoomDef {
            info: RoomInfo {
                id: PLEIN_ID,
                name: "Het Plein".to_owned(),
                description: "Het grote plein in het midden van de stad.".to_owned(),
                max_users: PLEIN_MAX_USERS,
                may_build: false,
            },
            layout: PLEIN_LAYOUT,
            spul: &[],
        }),
        PROEFPLEK_ID => Some(RoomDef {
            info: RoomInfo {
                id: PROEFPLEK_ID,
                name: "De Proefplek".to_owned(),
                description: "Hier mag iedereen spul neerzetten.".to_owned(),
                max_users: PROEFPLEK_MAX_USERS,
                may_build: true,
            },
            layout: PROEFPLEK_LAYOUT,
            spul: PROEFPLEK_SPUL,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_world::RoomLayout;

    #[test]
    fn plein_layout_is_valid() {
        let layout = RoomLayout::parse(PLEIN_LAYOUT).expect("valid layout");
        assert!(layout.tiles().count() > 150);
    }

    #[test]
    fn proefplek_layout_and_spul_are_valid() {
        let layout = RoomLayout::parse(PROEFPLEK_LAYOUT).expect("valid layout");
        let catalogue = pixelplein_protocol::Catalogue::builtin();
        let mut room = pixelplein_world::Room::<u32>::new(layout);
        for (i, (key, pos, rot)) in PROEFPLEK_SPUL.iter().enumerate() {
            let def = catalogue.get(key).expect("known item");
            room.place_item(i as u64 + 1, def.shape(), *pos, *rot)
                .unwrap_or_else(|e| panic!("{key} at {pos:?}: {e}"));
        }
    }

    #[test]
    fn only_known_plekken_exist() {
        assert!(room_def(PLEIN_ID).is_some_and(|d| !d.info.may_build));
        assert!(room_def(PROEFPLEK_ID).is_some_and(|d| d.info.may_build));
        assert!(room_def(RoomId(3)).is_none());
    }
}
