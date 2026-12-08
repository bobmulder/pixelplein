//! Players' own Plekken (design M9): the floor plans to choose from, the
//! settings an owner can change, and what the Plattegrond lists.

use serde::{Deserialize, Serialize};

use crate::ids::RoomId;
use pixelplein_tekst::Tekst;

/// A floor plan a new Plek can be made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutDef {
    /// Stored with the Plek and sent in [`crate::ClientMsg::CreateRoom`].
    pub key: &'static str,
    /// Shown to the player.
    pub name: Tekst,
    /// In the text format of `pixelplein-world`.
    pub text: &'static str,
}

/// The six floor plans of Pixelplein's own design.
pub const LAYOUTS: &[LayoutDef] = &[
    LayoutDef {
        key: "kamertje",
        name: Tekst::Kamertje,
        text: "\
xxxxxxxx
x000000x
x000000x
d000000x
x000000x
x000000x
x000000x
xxxxxxxx
",
    },
    LayoutDef {
        key: "woonkamer",
        name: Tekst::Woonkamer,
        text: "\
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
",
    },
    LayoutDef {
        key: "gang",
        name: Tekst::LangeGang,
        text: "\
xxxxxxxxxxxxxxxx
x00000000000000x
d00000000000000x
x00000000000000x
x00000000000000x
xxxxxxxxxxxxxxxx
",
    },
    LayoutDef {
        key: "hoekhuis",
        name: Tekst::Hoekhuis,
        text: "\
xxxxxxxxxxx
x000000000x
x000000000x
x000000000x
d000000000x
x0000xxxxxx
x0000xxxxxx
x0000xxxxxx
x0000xxxxxx
xxxxxxxxxxx
",
    },
    LayoutDef {
        key: "zolder",
        name: Tekst::Zolder,
        text: "\
xxxxxxxxxxxx
x2222000000x
x2222000000x
x1111000000x
d0000000000x
x0000000000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
",
    },
    LayoutDef {
        key: "binnenplaats",
        name: Tekst::Binnenplaats,
        text: "\
xxxxxxxxxxxx
x0000000000x
x0000000000x
x000xxxx000x
d000xxxx000x
x000xxxx000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
",
    },
];

/// The floor plan with this key.
pub fn layout(key: &str) -> Option<&'static LayoutDef> {
    LAYOUTS.iter().find(|l| l.key == key)
}

/// Shortest and longest name of a Plek, in characters.
pub const MIN_ROOM_NAME_CHARS: usize = 3;
pub const MAX_ROOM_NAME_CHARS: usize = 30;

/// Longest description of a Plek, in characters.
pub const MAX_DESCRIPTION_CHARS: usize = 120;

/// Shortest and longest password on a Plek's door, in characters.
pub const MIN_ROOM_PASSWORD_CHARS: usize = 3;
pub const MAX_ROOM_PASSWORD_CHARS: usize = 32;

/// Most visitors an owner can allow in their Plek.
pub const MAX_ROOM_USERS: u16 = 50;

/// Visitors a new Plek allows.
pub const DEFAULT_ROOM_USERS: u16 = 25;

/// Most guests one Plek can have: players who may always come in.
pub const MAX_ROOM_GUESTS: usize = 50;

/// Most Plekken one account can own.
pub const MAX_OWN_ROOMS: usize = 10;

/// Number of wall colours and of floor colours to choose from.
pub const ROOM_COLOURS: u8 = 6;

/// Longest search text on the Plattegrond, in characters.
pub const MAX_SEARCH_CHARS: usize = 30;

/// Most Plekken in one list of the Plattegrond.
pub const MAX_LISTED_ROOMS: usize = 30;

/// Whether `name` can be the name of a Plek: 3–30 characters, not only
/// spaces, no control characters.
pub fn valid_room_name(name: &str) -> bool {
    let chars = name.chars().count();
    (MIN_ROOM_NAME_CHARS..=MAX_ROOM_NAME_CHARS).contains(&chars)
        && !name.trim().is_empty()
        && name == name.trim()
        && !name.chars().any(char::is_control)
}

/// Whether `text` can be the description of a Plek.
pub fn valid_description(text: &str) -> bool {
    text.chars().count() <= MAX_DESCRIPTION_CHARS && !text.chars().any(char::is_control)
}

/// Whether `password` can lock a Plek's door.
pub fn valid_room_password(password: &str) -> bool {
    let chars = password.chars().count();
    (MIN_ROOM_PASSWORD_CHARS..=MAX_ROOM_PASSWORD_CHARS).contains(&chars)
        && !password.chars().any(char::is_control)
}

/// Who may come in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorMode {
    /// Everyone.
    #[default]
    Open,
    /// Only the owner and those with rights.
    Locked,
    /// Whoever knows the password, and the owner and those with rights.
    Password,
    /// Only the owner, those with rights and the guests. Nobody can ring,
    /// and the Plek is not in the lists of the Plattegrond.
    Private,
}

impl DoorMode {
    /// Every mode, in the order the settings show them.
    pub const ALL: [DoorMode; 4] = [Self::Open, Self::Locked, Self::Password, Self::Private];

    /// The name in the database.
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Locked => "locked",
            Self::Password => "password",
            Self::Private => "private",
        }
    }

    /// The mode with this database name.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "open" => Some(Self::Open),
            "locked" => Some(Self::Locked),
            "password" => Some(Self::Password),
            "private" => Some(Self::Private),
            _ => None,
        }
    }
}

/// Everything an owner can change about their Plek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSettings {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub door: DoorMode,
    /// A new password for the door. Left out, the old one stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    pub max_users: u16,
    /// Wall and floor colour, each below [`ROOM_COLOURS`].
    #[serde(default)]
    pub wall: u8,
    #[serde(default)]
    pub floor: u8,
}

/// Why settings cannot be saved, in words for the player.
pub fn settings_problem(settings: &RoomSettings) -> Option<&'static str> {
    if !valid_room_name(&settings.name) {
        return Some(Tekst::PlekHeetTotTekens.tekst());
    }
    if !valid_description(&settings.description) {
        return Some(Tekst::OmschrijvingHoogstensTekens.tekst());
    }
    if settings
        .password
        .as_deref()
        .is_some_and(|p| !valid_room_password(p))
    {
        return Some(Tekst::WachtwoordDeurTotTekens.tekst());
    }
    if !(1..=MAX_ROOM_USERS).contains(&settings.max_users) {
        return Some(Tekst::PlekHeeftPlaatsTot.tekst());
    }
    if settings.wall >= ROOM_COLOURS || settings.floor >= ROOM_COLOURS {
        return Some(Tekst::KleurBestaat.tekst());
    }
    None
}

/// Which list of the Plattegrond.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum RoomTab {
    /// The Plekken of Pixelplein itself.
    Plein,
    /// Players' Plekken with the most visitors right now.
    Popular,
    /// The player's own Plekken, then the Plekken where they are a guest
    /// or may build.
    Mine,
    /// Players' Plekken whose name contains `query`.
    Search { query: String },
}

/// One line on the Plattegrond.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummary {
    pub id: RoomId,
    pub name: String,
    /// The owner's name; none for Pixelplein's own Plekken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Visitors right now.
    pub users: u16,
    pub max_users: u16,
    #[serde(default, skip_serializing_if = "is_open")]
    pub door: DoorMode,
}

fn is_open(door: &DoorMode) -> bool {
    *door == DoorMode::Open
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_world::RoomLayout;

    #[test]
    fn every_layout_is_valid_and_has_a_unique_key() {
        assert_eq!(LAYOUTS.len(), 6);
        for (i, def) in LAYOUTS.iter().enumerate() {
            let parsed = RoomLayout::parse(def.text).unwrap_or_else(|e| panic!("{}: {e}", def.key));
            assert!(parsed.tiles().count() >= 30, "{} is too small", def.key);
            assert!(LAYOUTS[..i].iter().all(|o| o.key != def.key));
            assert_eq!(layout(def.key).map(|l| l.name), Some(def.name));
        }
        assert!(layout("kasteel").is_none());
    }

    #[test]
    fn room_names_follow_the_rules() {
        assert!(valid_room_name("Bob z'n hok"));
        assert!(valid_room_name("Café ☕ open"));
        assert!(!valid_room_name("ab"));
        assert!(!valid_room_name("   "));
        assert!(!valid_room_name(" voorspatie"));
        assert!(!valid_room_name("tab\there"));
        assert!(!valid_room_name(&"x".repeat(31)));
    }

    #[test]
    fn settings_are_checked() {
        let good = RoomSettings {
            name: "Mijn plek".into(),
            description: "Gezellig".into(),
            door: DoorMode::Password,
            password: Some("geheim".into()),
            max_users: 10,
            wall: 5,
            floor: 0,
        };
        assert_eq!(settings_problem(&good), None);
        let bad = |change: fn(&mut RoomSettings)| {
            let mut s = good.clone();
            change(&mut s);
            settings_problem(&s).is_some()
        };
        assert!(bad(|s| s.name = "x".into()));
        assert!(bad(|s| s.description = "y".repeat(121)));
        assert!(bad(|s| s.password = Some("ab".into())));
        assert!(bad(|s| s.max_users = 0));
        assert!(bad(|s| s.max_users = MAX_ROOM_USERS + 1));
        assert!(bad(|s| s.wall = ROOM_COLOURS));
        assert!(bad(|s| s.floor = ROOM_COLOURS));
    }

    #[test]
    fn door_modes_have_stable_keys() {
        for door in DoorMode::ALL {
            assert_eq!(DoorMode::from_key(door.key()), Some(door));
        }
        assert_eq!(DoorMode::from_key("dicht"), None);
    }
}
