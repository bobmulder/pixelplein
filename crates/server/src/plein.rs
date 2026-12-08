//! What a Plek is before its actor starts: Pixelplein's own Plekken (the
//! Plein, and the Proefplek where everyone may try out spul), and players'
//! own Plekken from the database. Also who may enter and build.

use std::collections::{BTreeMap, BTreeSet};

use pixelplein_protocol::{DoorMode, RoomId, RoomInfo, TilePos, UserId};

use crate::store::LoadedRoom;

/// Id of the Plein, the big public Plek.
pub use pixelplein_protocol::{KLEURVLAK_ID, PLEIN_ID, PROEFPLEK_ID};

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

/// Most players in Kleurvlak at once.
pub const KLEURVLAK_MAX_USERS: u16 = 16;

/// Floor plan of Kleurvlak: one flat field of ten by eight tiles.
pub const KLEURVLAK_LAYOUT: &str = "\
xxxxxxxxxxxx
x0000000000x
x0000000000x
x0000000000x
d0000000000x
x0000000000x
x0000000000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
";

/// Spul the Proefplek starts with: catalogue key, tile and rotation.
pub const PROEFPLEK_SPUL: &[(&str, TilePos, u8)] = &[
    ("kleed", TilePos::new(3, 4), 0),
    ("tafel", TilePos::new(5, 5), 0),
    ("stoel", TilePos::new(4, 5), 2),
    ("stoel", TilePos::new(7, 6), 6),
    ("plant", TilePos::new(1, 1), 0),
    ("lamp", TilePos::new(9, 3), 0),
    ("dobbelsteen", TilePos::new(6, 6), 0),
];

/// Who may come in and who may build.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Access {
    pub owner: Option<UserId>,
    /// Players the owner lets build, with their names.
    pub rights: BTreeMap<UserId, String>,
    pub door: DoorMode,
    /// Argon2 hash of the door's password.
    pub password_hash: Option<String>,
    /// Everyone may build here (the Proefplek).
    pub everyone_builds: bool,
    /// Players the owner keeps out, with their names.
    pub banned: BTreeMap<UserId, String>,
    /// Players someone inside opened the door for, after they rang; they
    /// get in once.
    pub admitted: BTreeSet<UserId>,
}

/// What it takes for one player to get through the door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Free,
    Locked,
    /// The owner banned this player.
    Banned,
    /// The password must match this hash; `None` if no password was ever
    /// set, so nobody gets in by guessing.
    Password(Option<String>),
}

impl Access {
    pub fn is_owner(&self, user: UserId) -> bool {
        self.owner == Some(user)
    }

    pub fn may_build(&self, user: UserId) -> bool {
        self.everyone_builds || self.is_owner(user) || self.rights.contains_key(&user)
    }

    /// The owner and those with rights always get in.
    pub fn entry(&self, user: UserId) -> Entry {
        if self.banned.contains_key(&user) {
            return Entry::Banned;
        }
        if self.is_owner(user) || self.rights.contains_key(&user) || self.admitted.contains(&user) {
            return Entry::Free;
        }
        match self.door {
            DoorMode::Open => Entry::Free,
            DoorMode::Locked => Entry::Locked,
            DoorMode::Password => Entry::Password(self.password_hash.clone()),
        }
    }
}

/// Spul a Plek starts with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartItem {
    /// The id in the database for stored Plekken, or a fixed id for spul
    /// that other Plekken point to.
    pub id: Option<u64>,
    pub def: String,
    pub pos: TilePos,
    pub rot: u8,
    /// What it shows (design M13).
    pub state: u8,
    /// Where a deurmat sends you.
    pub target: Option<RoomId>,
    /// The fixed pair of a teleport plate in Pixelplein's own Plekken.
    /// Stored plates find their pair in the database.
    pub link: Option<(RoomId, u64)>,
}

/// Id of the teleport plate in the Plein and in the Proefplek: they are
/// each other's pair.
pub const BUILTIN_TELEPORT: u64 = 1;

/// Where the Plein's teleport plate lies.
pub const PLEIN_TELEPORT_AT: TilePos = TilePos::new(2, 11);

/// Where the Proefplek's teleport plate lies.
pub const PROEFPLEK_TELEPORT_AT: TilePos = TilePos::new(1, 8);

fn builtin_teleport(pos: TilePos, to: RoomId) -> StartItem {
    StartItem {
        id: Some(BUILTIN_TELEPORT),
        def: "teleportplaat".to_owned(),
        pos,
        link: Some((to, BUILTIN_TELEPORT)),
        ..StartItem::default()
    }
}

/// What the server knows about a Plek before it starts its actor.
#[derive(Debug, Clone)]
pub struct RoomDef {
    /// As a visitor without rights sees it.
    pub info: RoomInfo,
    pub layout: String,
    pub access: Access,
    pub spul: Vec<StartItem>,
    /// Kept in the database: changes to the spul are saved.
    pub stored: bool,
    /// The plek of the minigame Kleurvlak.
    pub game: bool,
}

/// Looks up one of Pixelplein's own Plekken by id.
pub fn builtin_room(id: RoomId) -> Option<RoomDef> {
    match id {
        PLEIN_ID => Some(RoomDef {
            info: RoomInfo {
                id: PLEIN_ID,
                name: "Het Plein".to_owned(),
                description: "Het grote plein in het midden van de stad.".to_owned(),
                max_users: PLEIN_MAX_USERS,
                ..RoomInfo::default()
            },
            layout: PLEIN_LAYOUT.to_owned(),
            access: Access::default(),
            spul: vec![builtin_teleport(PLEIN_TELEPORT_AT, PROEFPLEK_ID)],
            stored: false,
            game: false,
        }),
        PROEFPLEK_ID => Some(RoomDef {
            info: RoomInfo {
                id: PROEFPLEK_ID,
                name: "De Proefplek".to_owned(),
                description: "Hier mag iedereen spul neerzetten.".to_owned(),
                max_users: PROEFPLEK_MAX_USERS,
                may_build: true,
                ..RoomInfo::default()
            },
            layout: PROEFPLEK_LAYOUT.to_owned(),
            access: Access {
                everyone_builds: true,
                ..Access::default()
            },
            spul: PROEFPLEK_SPUL
                .iter()
                .map(|&(def, pos, rot)| StartItem {
                    def: def.to_owned(),
                    pos,
                    rot,
                    ..StartItem::default()
                })
                .chain([builtin_teleport(PROEFPLEK_TELEPORT_AT, PLEIN_ID)])
                .collect(),
            stored: false,
            game: false,
        }),
        KLEURVLAK_ID => Some(RoomDef {
            info: RoomInfo {
                id: KLEURVLAK_ID,
                name: "Kleurvlak".to_owned(),
                description: "Kleur met je team zoveel mogelijk tegels in 90 seconden.".to_owned(),
                max_users: KLEURVLAK_MAX_USERS,
                ..RoomInfo::default()
            },
            layout: KLEURVLAK_LAYOUT.to_owned(),
            access: Access::default(),
            spul: Vec::new(),
            stored: false,
            game: true,
        }),
        _ => None,
    }
}

/// Pixelplein's own Plekken, for the Plattegrond.
pub const BUILTIN_ROOMS: [RoomId; 3] = [PLEIN_ID, PROEFPLEK_ID, KLEURVLAK_ID];

/// A player's Plek from the database: on the floor plan its owner drew,
/// or else the one it was made from. `None` if that plan is unknown.
pub fn stored_room(loaded: LoadedRoom) -> Option<RoomDef> {
    let LoadedRoom {
        room,
        rights,
        bans,
        items,
    } = loaded;
    let layout = match room.layout_text {
        Some(text) => text,
        None => pixelplein_protocol::rooms::layout(&room.layout)?
            .text
            .to_owned(),
    };
    Some(RoomDef {
        info: RoomInfo {
            id: room.id,
            name: room.name,
            description: room.description,
            max_users: room.max_users,
            owner: Some(room.owner_name),
            door: room.door,
            wall: room.wall,
            floor: room.floor,
            ..RoomInfo::default()
        },
        layout,
        access: Access {
            owner: Some(room.owner),
            rights,
            door: room.door,
            password_hash: room.password_hash,
            everyone_builds: false,
            banned: bans,
            admitted: BTreeSet::new(),
        },
        spul: items
            .into_iter()
            .map(|item| StartItem {
                id: Some(item.id),
                def: item.def,
                pos: item.pos,
                rot: item.rot,
                state: item.state,
                target: item.target,
                link: None,
            })
            .collect(),
        stored: true,
        game: false,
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
    fn kleurvlak_is_one_flat_field() {
        let layout = RoomLayout::parse(KLEURVLAK_LAYOUT).expect("valid layout");
        assert_eq!(layout.tiles().count(), 81, "80 field tiles and the door");
        assert!(layout.tiles().all(|(_, z)| z == 0));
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
    fn the_builtin_teleport_plates_fit_and_point_at_each_other() {
        let catalogue = pixelplein_protocol::Catalogue::builtin();
        for (id, other) in [(PLEIN_ID, PROEFPLEK_ID), (PROEFPLEK_ID, PLEIN_ID)] {
            let def = builtin_room(id).expect("room");
            let mut room =
                pixelplein_world::Room::<u32>::new(RoomLayout::parse(&def.layout).expect("layout"));
            for (i, item) in def.spul.iter().enumerate() {
                let shape = catalogue.get(&item.def).expect("known").shape();
                room.place_item(i as u64 + 100, shape, item.pos, item.rot)
                    .unwrap_or_else(|e| panic!("{} at {:?}: {e}", item.def, item.pos));
            }
            let plate = def
                .spul
                .iter()
                .find(|i| i.def == "teleportplaat")
                .expect("plate");
            assert_eq!(plate.link, Some((other, BUILTIN_TELEPORT)));
        }
    }

    #[test]
    fn only_known_plekken_exist() {
        assert!(builtin_room(PLEIN_ID).is_some_and(|d| !d.info.may_build));
        assert!(builtin_room(PROEFPLEK_ID).is_some_and(|d| d.info.may_build));
        assert!(builtin_room(KLEURVLAK_ID).is_some_and(|d| d.game && !d.info.may_build));
        assert!(builtin_room(RoomId(4)).is_none());
    }

    #[test]
    fn the_door_lets_owner_and_helpers_through() {
        let owner = UserId(1);
        let helper = UserId(2);
        let visitor = UserId(3);
        let mut access = Access {
            owner: Some(owner),
            rights: BTreeMap::from([(helper, "Helper".to_owned())]),
            door: DoorMode::Locked,
            password_hash: Some("hash".to_owned()),
            everyone_builds: false,
            banned: BTreeMap::new(),
            admitted: BTreeSet::new(),
        };
        assert_eq!(access.entry(owner), Entry::Free);
        assert_eq!(access.entry(helper), Entry::Free);
        assert_eq!(access.entry(visitor), Entry::Locked);
        access.admitted.insert(visitor);
        assert_eq!(
            access.entry(visitor),
            Entry::Free,
            "someone opened the door"
        );
        access.admitted.clear();
        access.door = DoorMode::Password;
        assert_eq!(
            access.entry(visitor),
            Entry::Password(Some("hash".to_owned()))
        );
        access.door = DoorMode::Open;
        assert_eq!(access.entry(visitor), Entry::Free);
        access.banned.insert(visitor, "Bezoeker".to_owned());
        assert_eq!(access.entry(visitor), Entry::Banned);
        access.banned.clear();
        assert!(access.may_build(owner) && access.may_build(helper));
        assert!(!access.may_build(visitor));
        assert!(access.is_owner(owner) && !access.is_owner(helper));
    }
}
