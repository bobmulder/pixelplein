//! The catalogue of spul: every kind of item and its physical properties,
//! read from `assets/data/spul.ron` (built into the program, so server and
//! client always agree).

use pixelplein_tekst::Tekst;
use pixelplein_world::{Height, ItemShape, PlaceError};
use serde::Deserialize;

/// The catalogue file, as built in.
pub const SPUL_RON: &str = include_str!("../../../assets/data/spul.ron");

/// Tells a player, in Dutch, why spul cannot go somewhere.
pub fn place_error_text(err: PlaceError) -> &'static str {
    match err {
        PlaceError::NotFloor => Tekst::PastDaarVloer.tekst(),
        PlaceError::Door => Tekst::DeurMoetVrijBlijven.tekst(),
        PlaceError::NotStackable => Tekst::DaarNietsBovenop.tekst(),
        PlaceError::Uneven => Tekst::VloerDaarOveralEven.tekst(),
        PlaceError::Occupied => Tekst::DaarStaatIemand.tekst(),
        PlaceError::TooHigh => Tekst::ZoHoogStapelen.tekst(),
        PlaceError::Covered => Tekst::StaatIetsBovenop.tekst(),
        PlaceError::Unknown => Tekst::SpulBestaat.tekst(),
        PlaceError::NoWall => Tekst::AlleenAanMuur.tekst(),
        PlaceError::WallTaken => Tekst::DaarHangtAl.tekst(),
    }
}

/// One kind of item.
/// What using an item (a double click) does (design M13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
pub enum Interaction {
    /// Nothing.
    #[default]
    None,
    /// Switches between off (state 0) and on (state 1), like a lamp.
    Toggle,
    /// Rolls: state [`DICE_ROLLING`] for a moment, then 1 to 6.
    Dice,
    /// Takes whoever stands on it to its paired plate, in another plek.
    Teleport,
    /// Whoever steps on it goes to the plek it points to.
    Doormat,
    /// Whoever steps in comes out in swimwear, or dressed again.
    Kleedhokje,
    /// Using it puts you in the queue to jump off it into the water.
    Springplank,
}

/// The state of a dice while it rolls.
pub const DICE_ROLLING: u8 = 7;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemDef {
    /// Stable name in messages and the database, such as `stoel`.
    pub key: String,
    /// Name shown to players.
    pub name: String,
    pub width: u8,
    pub length: u8,
    pub height: Height,
    #[serde(default)]
    pub sittable: bool,
    #[serde(default)]
    pub walkable: bool,
    #[serde(default)]
    pub stackable: bool,
    #[serde(default)]
    pub interaction: Interaction,
    /// Hangs on a wall (a painting, a clock) instead of standing.
    #[serde(default)]
    pub wall: bool,
    /// How many other colours it can be bought in, up to [`MAX_COLOURS`].
    /// Colour `n` is the item with key `key#n` (see [`split_colour`]).
    #[serde(default)]
    pub colours: u8,
    /// Only for the zwembad: not sold in the Markt, not in the free
    /// rugzak of the Proefplek.
    #[serde(default)]
    pub pool_only: bool,
}

/// The most colours an item can come in, besides its own.
pub const MAX_COLOURS: u8 = 4;

/// Splits a key such as `stoel#2` into the kind (`stoel`) and its colour
/// (2); a key without colour has colour 0.
pub fn split_colour(def: &str) -> (&str, u8) {
    match def.split_once('#') {
        Some((base, n)) => (base, n.parse().unwrap_or(0)),
        None => (def, 0),
    }
}

/// The key of kind `base` in colour `colour`; colour 0 is the kind itself.
pub fn colour_key(base: &str, colour: u8) -> String {
    if colour == 0 {
        base.to_owned()
    } else {
        format!("{base}#{colour}")
    }
}

impl ItemDef {
    /// The kind without its colour: `stoel` for `stoel#2`.
    pub fn base(&self) -> &str {
        split_colour(&self.key).0
    }

    /// Which colour this is; 0 for the item's own colours.
    pub fn colour(&self) -> u8 {
        split_colour(&self.key).1
    }

    /// The properties that matter for placing and walking.
    pub fn shape(&self) -> ItemShape {
        ItemShape {
            width: self.width,
            length: self.length,
            height: self.height,
            sittable: self.sittable,
            walkable: self.walkable,
            stackable: self.stackable,
            wall: self.wall,
        }
    }
}

/// All kinds of item, in catalogue order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalogue {
    defs: Vec<ItemDef>,
    /// The other colours of the items that have them.
    colours: Vec<ItemDef>,
}

impl Catalogue {
    /// Reads a catalogue in the format of `spul.ron`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let defs: Vec<ItemDef> = ron::from_str(text).map_err(|e| e.to_string())?;
        for (i, def) in defs.iter().enumerate() {
            if defs[..i].iter().any(|d| d.key == def.key) {
                return Err(format!("item {} appears twice", def.key));
            }
            if def.width == 0 || def.length == 0 || def.width > 4 || def.length > 4 {
                return Err(format!("item {} has an odd size", def.key));
            }
            if def.key.contains('#') || def.colours > MAX_COLOURS {
                return Err(format!("item {} has odd colours", def.key));
            }
            if !(0..=12).contains(&def.height) {
                return Err(format!("item {} has an odd height", def.key));
            }
            let stand_on = matches!(
                def.interaction,
                Interaction::Teleport | Interaction::Doormat
            );
            if stand_on && !(def.walkable && def.height == 0) {
                return Err(format!("item {} must be flat and walkable", def.key));
            }
            let floor_only = def.sittable || def.walkable || def.stackable || stand_on;
            if def.wall && (def.length != 1 || def.height != 0 || floor_only) {
                return Err(format!(
                    "wall item {} must be one long, height 0 and only hang",
                    def.key
                ));
            }
        }
        let colours = defs
            .iter()
            .flat_map(|def| {
                (1..=def.colours).map(|n| ItemDef {
                    key: colour_key(&def.key, n),
                    ..def.clone()
                })
            })
            .collect();
        Ok(Self { defs, colours })
    }

    /// The built-in catalogue.
    pub fn builtin() -> Self {
        match Self::parse(SPUL_RON) {
            Ok(catalogue) => catalogue,
            // Checked by a test; never happens in a build that passed it.
            Err(err) => panic!("assets/data/spul.ron is invalid: {err}"),
        }
    }

    /// The kind `key`, in any of its colours (`stoel`, `stoel#2`).
    pub fn get(&self, key: &str) -> Option<&ItemDef> {
        if key.contains('#') {
            self.colours.iter().find(|d| d.key == key)
        } else {
            self.defs.iter().find(|d| d.key == key)
        }
    }

    /// Every kind, in its own colours.
    pub fn iter(&self) -> impl Iterator<Item = &ItemDef> + '_ {
        self.defs.iter()
    }

    /// Every kind in every colour: each kind followed by its colours.
    pub fn iter_all(&self) -> impl Iterator<Item = &ItemDef> + '_ {
        self.defs.iter().flat_map(|def| {
            std::iter::once(def).chain(self.colours.iter().filter(|c| c.base() == def.key))
        })
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalogue_is_valid() {
        let catalogue = Catalogue::parse(SPUL_RON).expect("spul.ron parses");
        assert!(catalogue.len() >= 12, "{} items", catalogue.len());
        let chair = catalogue.get("stoel").expect("there is a chair");
        assert!(chair.sittable && !chair.stackable);
        assert!(catalogue.get("kleed").is_some_and(|r| r.walkable));
        assert!(
            catalogue.iter().all(|d| d.name.is_ascii()),
            "the font lacks accents"
        );
    }

    #[test]
    fn bad_catalogues_are_refused() {
        let twice = r#"[(key: "a", name: "A", width: 1, length: 1, height: 1),
                        (key: "a", name: "B", width: 1, length: 1, height: 1)]"#;
        assert!(Catalogue::parse(twice).is_err());
        let wide = r#"[(key: "a", name: "A", width: 9, length: 1, height: 1)]"#;
        assert!(Catalogue::parse(wide).is_err());
        assert!(Catalogue::parse("niet ron").is_err());
        let deep = r#"[(key: "a", name: "A", width: 2, length: 2, height: 0, wall: true)]"#;
        assert!(Catalogue::parse(deep).is_err());
        let seat = r#"[(key: "a", name: "A", width: 1, length: 1, height: 0, wall: true, sittable: true)]"#;
        assert!(Catalogue::parse(seat).is_err());
        let hash = r#"[(key: "a#1", name: "A", width: 1, length: 1, height: 1)]"#;
        assert!(Catalogue::parse(hash).is_err());
        let many = r#"[(key: "a", name: "A", width: 1, length: 1, height: 1, colours: 9)]"#;
        assert!(Catalogue::parse(many).is_err());
    }

    #[test]
    fn items_come_in_other_colours() {
        let text = r#"[(key: "a", name: "A", width: 1, length: 1, height: 1, colours: 2),
                       (key: "b", name: "B", width: 1, length: 1, height: 1)]"#;
        let catalogue = Catalogue::parse(text).expect("parses");
        assert_eq!(catalogue.len(), 2, "colours are not kinds of their own");
        let pink = catalogue.get("a#2").expect("colour 2");
        assert_eq!(
            (pink.base(), pink.colour(), pink.name.as_str()),
            ("a", 2, "A")
        );
        assert!(catalogue.get("a#3").is_none(), "only two colours");
        assert!(catalogue.get("b#1").is_none(), "b has none");
        assert!(catalogue.get("a#x").is_none());
        let all: Vec<&str> = catalogue.iter_all().map(|d| d.key.as_str()).collect();
        assert_eq!(all, ["a", "a#1", "a#2", "b"]);
        assert_eq!(split_colour("stoel"), ("stoel", 0));
        assert_eq!(colour_key("stoel", 3), "stoel#3");
        assert!(
            Catalogue::builtin()
                .iter()
                .filter(|d| d.colours > 0)
                .count()
                >= 8,
            "the Markt has spul in colours"
        );
    }
}
