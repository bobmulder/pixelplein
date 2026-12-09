//! Players' own Plekken (design M9): the floor plans to choose from, the
//! settings an owner can change, and what the Plattegrond lists.

use serde::{Deserialize, Serialize};

use crate::ids::RoomId;
use pixelplein_tekst::{Tekst, tekst};
use pixelplein_world::{LayoutError, RoomLayout};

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

/// The floor plans of Pixelplein's own design. The last one is a small
/// start to draw your own plan from.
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
    LayoutDef {
        key: "tekenvel",
        name: Tekst::ZelfTekenen,
        text: "\
xxxxxx
x0000x
d0000x
x0000x
xxxxxx
",
    },
];

/// The floor plan with this key.
pub fn layout(key: &str) -> Option<&'static LayoutDef> {
    LAYOUTS.iter().find(|l| l.key == key)
}

/// Largest width and depth of a floor plan an owner draws, in tiles.
pub const MAX_DRAWN_SIZE: usize = 24;

/// Fewest floor tiles (the door included) of a floor plan an owner draws.
pub const MIN_DRAWN_TILES: usize = 4;

/// Checks a floor plan an owner drew (the text format of
/// `pixelplein-world`): at most [`MAX_DRAWN_SIZE`] by [`MAX_DRAWN_SIZE`]
/// tiles, at least [`MIN_DRAWN_TILES`] of them and one door. Parts that
/// cannot be reached from the door are allowed: the owner connects them
/// with teleport plates. Gives the plan, or why not in words for the
/// player.
pub fn check_drawn_layout(text: &str) -> Result<RoomLayout, String> {
    // Longer than the largest plan with line ends of two bytes: refused
    // before it is read.
    if text.len() > (MAX_DRAWN_SIZE + 2) * MAX_DRAWN_SIZE {
        return Err(tekst!(PlattegrondHoogstens, max = MAX_DRAWN_SIZE));
    }
    let layout = RoomLayout::parse_with_islands(text).map_err(|err| match err {
        LayoutError::Empty | LayoutError::NoDoor => Tekst::PlattegrondZonderDeur.tekst().to_owned(),
        LayoutError::MultipleDoors { .. } => Tekst::PlattegrondEenDeur.tekst().to_owned(),
        LayoutError::TooLarge { .. } => tekst!(PlattegrondHoogstens, max = MAX_DRAWN_SIZE),
        LayoutError::Unreachable { .. } => Tekst::PlattegrondOnbereikbaar.tekst().to_owned(),
        LayoutError::InvalidChar { .. } => Tekst::PlattegrondKanNiet.tekst().to_owned(),
    })?;
    let too_large = |n: i16| usize::try_from(n).map_or(true, |n| n > MAX_DRAWN_SIZE);
    if too_large(layout.width()) || too_large(layout.depth()) {
        return Err(tekst!(PlattegrondHoogstens, max = MAX_DRAWN_SIZE));
    }
    if layout.tiles().count() < MIN_DRAWN_TILES {
        return Err(tekst!(PlattegrondMinstens, min = MIN_DRAWN_TILES));
    }
    Ok(layout)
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

/// Most favoriete plekken one account can have: they all fit in the tab
/// Favorieten.
pub const MAX_FAVORITES: usize = MAX_LISTED_ROOMS;

/// Plekken the server remembers per account for the tabs Net bezocht and
/// Vaak hier; the oldest visit goes first.
pub const MAX_REMEMBERED_VISITS: usize = 100;

/// Visits it takes before a Plek is in the tab Vaak hier.
pub const MIN_FREQUENT_VISITS: u32 = 2;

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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Behang, vloerpatroon en uitzicht, elk een nummer uit
    /// [`crate::patroon`]; 0 is gratis. Andere dan 0 moet de eigenaar
    /// gekocht hebben.
    #[serde(default)]
    pub wall_pattern: u8,
    #[serde(default)]
    pub floor_pattern: u8,
    #[serde(default)]
    pub view: u8,
    /// Sfeer en regels van de plek (zie [`RoomOptions`]).
    #[serde(default, skip_serializing_if = "RoomOptions::is_default")]
    pub options: RoomOptions,
}

/// Aantal sfeerlichten om uit te kiezen; 0 is gewoon licht.
pub const ROOM_LIGHTS: u8 = 5;

/// Meeste eigen filterwoorden van één plek.
pub const MAX_FILTER_WORDS: usize = 20;

/// Kortste en langste eigen filterwoord, in tekens (een `*` aan het eind
/// niet meegeteld).
pub const MIN_FILTER_WORD_CHARS: usize = 2;
pub const MAX_FILTER_WORD_CHARS: usize = 20;

/// Hoe dik de rand onder de vloer is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloorEdge {
    #[default]
    Normal,
    /// Geen rand: de vloer zweeft als een plaatje.
    None,
    Thin,
    Thick,
}

impl FloorEdge {
    /// In de volgorde van het venster.
    pub const ALL: [FloorEdge; 4] = [Self::None, Self::Thin, Self::Normal, Self::Thick];
}

/// Sfeer en regels die een eigenaar voor de plek kiest. Alles staat
/// standaard zoals het altijd was.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomOptions {
    /// Bouwers mogen ook dempen, wegsturen en bannen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub builders_moderate: bool,
    /// Sfeerlicht, onder [`ROOM_LIGHTS`]; 0 is gewoon licht.
    #[serde(skip_serializing_if = "is_zero")]
    pub light: u8,
    /// Geen muren langs de achterkant.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_walls: bool,
    #[serde(skip_serializing_if = "is_normal")]
    pub edge: FloorEdge,
    /// Woorden die in deze plek sterretjes worden, bovenop het gewone
    /// woordfilter. Een `*` aan het eind vangt ook alles wat ermee begint.
    /// Alleen de eigenaar krijgt ze te zien.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filter_words: Vec<String>,
    /// Stilte: alleen de eigenaar en de bouwers praten.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    /// Ruilen kan hier niet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_trade: bool,
    /// Spelers lopen door elkaar heen in plaats van om elkaar heen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub walk_through: bool,
}

impl RoomOptions {
    /// Everything as it always was.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

fn is_normal(edge: &FloorEdge) -> bool {
    *edge == FloorEdge::Normal
}

/// Whether `word` can be an eigen filterwoord: 2–20 letters or cijfers,
/// optional with a `*` at the end.
pub fn valid_filter_word(word: &str) -> bool {
    let stem = word.strip_suffix('*').unwrap_or(word);
    let chars = stem.chars().count();
    (MIN_FILTER_WORD_CHARS..=MAX_FILTER_WORD_CHARS).contains(&chars)
        && stem.chars().all(char::is_alphanumeric)
}

/// The eigen filterwoorden in `text`, split at spaces and commas, in lower
/// case and each once.
pub fn filter_words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || c == ',') {
        let word = word.to_lowercase();
        if !word.is_empty() && !words.contains(&word) {
            words.push(word);
        }
    }
    words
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
    if settings.wall_pattern >= crate::patroon::BEHANGEN
        || settings.floor_pattern >= crate::patroon::VLOEREN
        || settings.view >= crate::patroon::UITZICHTEN
    {
        return Some(Tekst::PatroonBestaatNiet.tekst());
    }
    let options = &settings.options;
    if options.light >= ROOM_LIGHTS {
        return Some(Tekst::SfeerlichtBestaatNiet.tekst());
    }
    if options.filter_words.len() > MAX_FILTER_WORDS {
        return Some(Tekst::HoogstensFilterwoorden.tekst());
    }
    if !options.filter_words.iter().all(|w| valid_filter_word(w)) {
        return Some(Tekst::FilterwoordTotTekens.tekst());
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
    /// The player's favoriete plekken, last starred first.
    Favorites,
    /// The Plekken the player was in lately, last visited first.
    Recent,
    /// The Plekken the player comes to most often (at least
    /// [`MIN_FREQUENT_VISITS`] times), most often first.
    Frequent,
    /// The Plekken where Buren of the player are right now, the most Buren
    /// first.
    Buren,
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
    /// The player who asked has a star on this Plek.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    /// Buren of the player who asked who are here right now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buren: Vec<String>,
}

fn is_open(door: &DoorMode) -> bool {
    *door == DoorMode::Open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_is_valid_and_has_a_unique_key() {
        assert_eq!(LAYOUTS.len(), 7);
        for (i, def) in LAYOUTS.iter().enumerate() {
            let parsed =
                check_drawn_layout(def.text).unwrap_or_else(|e| panic!("{}: {e}", def.key));
            let small = def.key == "tekenvel";
            assert!(
                small || parsed.tiles().count() >= 30,
                "{} is too small",
                def.key
            );
            assert!(LAYOUTS[..i].iter().all(|o| o.key != def.key));
            assert_eq!(layout(def.key).map(|l| l.name), Some(def.name));
        }
        assert!(layout("kasteel").is_none());
    }

    #[test]
    fn drawn_layouts_are_checked() {
        assert!(check_drawn_layout("d000\n0000").is_ok());
        let refused = |text: &str| check_drawn_layout(text).err();
        assert_eq!(
            refused("0000\n0000").as_deref(),
            Some(Tekst::PlattegrondZonderDeur.tekst())
        );
        assert_eq!(
            refused("").as_deref(),
            Some(Tekst::PlattegrondZonderDeur.tekst())
        );
        assert_eq!(
            refused("d00d").as_deref(),
            Some(Tekst::PlattegrondEenDeur.tekst())
        );
        // Loose parts, behind a hole or a cliff, are fine: teleport plates
        // connect them.
        assert!(check_drawn_layout("d0x0\n00x0").is_ok());
        assert!(check_drawn_layout("d022").is_ok());
        assert_eq!(
            refused("d0?0").as_deref(),
            Some(Tekst::PlattegrondKanNiet.tekst())
        );
        assert_eq!(
            refused("d00").as_deref(),
            Some(tekst!(PlattegrondMinstens, min = MIN_DRAWN_TILES).as_str())
        );
        let wide = format!("d{}", "0".repeat(MAX_DRAWN_SIZE));
        let deep = format!("d\n{}", "0\n".repeat(MAX_DRAWN_SIZE));
        let huge = "d".to_owned() + &"0".repeat(100_000);
        let too_large = tekst!(PlattegrondHoogstens, max = MAX_DRAWN_SIZE);
        for text in [wide, deep, huge] {
            assert_eq!(refused(&text).as_deref(), Some(too_large.as_str()));
        }
        let full = format!("d{}\n", "0".repeat(MAX_DRAWN_SIZE - 1))
            + &format!("{}\r\n", "0".repeat(MAX_DRAWN_SIZE)).repeat(MAX_DRAWN_SIZE - 1);
        assert!(check_drawn_layout(&full).is_ok(), "the largest plan fits");
    }

    #[test]
    fn filter_words_are_split_and_checked() {
        assert_eq!(
            filter_words("  Taart, koek*  taart,,ijs "),
            vec!["taart", "koek*", "ijs"]
        );
        assert!(filter_words(" , ").is_empty());
        assert!(valid_filter_word("ijs"));
        assert!(valid_filter_word("koek*"));
        assert!(valid_filter_word("ab"));
        assert!(!valid_filter_word("a"));
        assert!(!valid_filter_word("a*"));
        assert!(!valid_filter_word("*"));
        assert!(!valid_filter_word("ko*ek"));
        assert!(!valid_filter_word("rot-op"));
        assert!(!valid_filter_word(&"x".repeat(MAX_FILTER_WORD_CHARS + 1)));
    }

    #[test]
    fn options_are_checked_with_the_settings() {
        let mut settings = RoomSettings {
            name: "Bob z'n hok".to_owned(),
            description: String::new(),
            door: DoorMode::Open,
            password: None,
            max_users: 10,
            wall: 0,
            floor: 0,
            options: RoomOptions::default(),
            ..RoomSettings::default()
        };
        assert_eq!(settings_problem(&settings), None);
        settings.options.light = ROOM_LIGHTS - 1;
        settings.options.filter_words = vec!["taart".to_owned(); MAX_FILTER_WORDS];
        assert_eq!(settings_problem(&settings), None);
        settings.options.light = ROOM_LIGHTS;
        assert_eq!(
            settings_problem(&settings),
            Some(Tekst::SfeerlichtBestaatNiet.tekst())
        );
        settings.options.light = 0;
        settings.options.filter_words.push("koek".to_owned());
        assert_eq!(
            settings_problem(&settings),
            Some(Tekst::HoogstensFilterwoorden.tekst())
        );
        settings.options.filter_words = vec!["k".to_owned()];
        assert_eq!(
            settings_problem(&settings),
            Some(Tekst::FilterwoordTotTekens.tekst())
        );
    }

    #[test]
    fn default_options_are_left_out_of_the_message() {
        let json = serde_json::to_string(&RoomOptions::default()).expect("json");
        assert_eq!(json, "{}");
        let back: RoomOptions = serde_json::from_str("{\"quiet\":true}").expect("lezen");
        assert!(back.quiet);
        assert_eq!(back.edge, FloorEdge::Normal);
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
            wall_pattern: 7,
            floor_pattern: 6,
            view: 6,
            options: RoomOptions::default(),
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
        assert!(bad(|s| s.wall_pattern = crate::patroon::BEHANGEN));
        assert!(bad(|s| s.floor_pattern = crate::patroon::VLOEREN));
        assert!(bad(|s| s.view = crate::patroon::UITZICHTEN));
    }

    #[test]
    fn door_modes_have_stable_keys() {
        for door in DoorMode::ALL {
            assert_eq!(DoorMode::from_key(door.key()), Some(door));
        }
        assert_eq!(DoorMode::from_key("dicht"), None);
    }
}
