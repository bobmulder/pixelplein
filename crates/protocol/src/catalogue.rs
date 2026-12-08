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
    /// Opens a drawing that everyone in the Plek can draw on, like a
    /// whiteboard (see [`crate::tekening`]).
    Draw,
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
}

impl ItemDef {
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
        Ok(Self { defs })
    }

    /// The built-in catalogue.
    pub fn builtin() -> Self {
        match Self::parse(SPUL_RON) {
            Ok(catalogue) => catalogue,
            // Checked by a test; never happens in a build that passed it.
            Err(err) => panic!("assets/data/spul.ron is invalid: {err}"),
        }
    }

    pub fn get(&self, key: &str) -> Option<&ItemDef> {
        self.defs.iter().find(|d| d.key == key)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ItemDef> + '_ {
        self.defs.iter()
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
    }
}
