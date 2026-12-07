//! The fixed Pleinplek every player can enter in the MVP.

use pixelplein_protocol::{RoomId, RoomInfo};

/// Id of the Plein, the big public Plek.
pub const PLEIN_ID: RoomId = RoomId(1);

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

/// What the server knows about a Plek before it starts its actor.
#[derive(Debug, Clone)]
pub struct RoomDef {
    pub info: RoomInfo,
    pub layout: &'static str,
}

/// Looks up a Plek by id. In the MVP only the Plein exists.
pub fn room_def(id: RoomId) -> Option<RoomDef> {
    (id == PLEIN_ID).then(|| RoomDef {
        info: RoomInfo {
            id: PLEIN_ID,
            name: "Het Plein".to_owned(),
            description: "Het grote plein in het midden van de stad.".to_owned(),
            max_users: PLEIN_MAX_USERS,
        },
        layout: PLEIN_LAYOUT,
    })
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
    fn only_the_plein_exists() {
        assert!(room_def(PLEIN_ID).is_some());
        assert!(room_def(RoomId(2)).is_none());
    }
}
