//! The catalogue of spul: every kind of item and its physical properties,
//! read from `assets/data/spul.ron` (built into the program, so server and
//! client always agree).

use pixelplein_tekst::Tekst;
use pixelplein_world::{Height, ItemShape, PlaceError};

use crate::types::Snack;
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
    /// Goes round `n` states, one further with every use: 0 is off, the
    /// others are on in another way, such as another song on a jukebox.
    Cycle(u8),
    /// Plays something once with every use: states 1 to `n` in turn, such
    /// as another tune on a piano. 0 means not played yet.
    Play(u8),
    /// A fridge: whoever uses it takes something out to hold, and the door
    /// is open (state 1) for a moment.
    Fridge,
    /// An ice cart: like a fridge, but always an ice cream.
    IceCart,
    /// Takes whoever stands on it to its paired plate, in another plek.
    Teleport,
    /// Whoever steps on it goes to the plek it points to.
    Doormat,
    /// Whoever steps in comes out in swimwear, or dressed again.
    Kleedhokje,
    /// Using it puts you in the queue to jump off it into the water.
    Springplank,
    /// Opens a drawing that everyone in the Plek can draw on, like a
    /// whiteboard (see [`crate::tekening`]).
    Draw,
    /// A basketball hoop: whoever uses it walks up and throws, and the ball
    /// flies up (state 1), through the ring (2), bounces away (3) and lies
    /// still again (0).
    Throw,
    /// Een paspop met kleding: wie hem kocht, trekt de kleding aan en de
    /// paspop is weg (zie [`crate::kleding`]).
    Aantrekken,
    /// A punching bag: whoever uses it walks up and punches, and the bag
    /// swings away (state 1), back (2), a little (1) and hangs still (0).
    Punch,
    /// A rolpad: whoever stands still on it, and spul standing on it,
    /// goes one tile further every tick, the way it points (see
    /// `pixelplein_world::roll_offset`). A row of them is a lopende band.
    Rolpad,
    /// De laadpaal van een bot: de bot staat erop en loopt eromheen.
    /// Dubbelklikken opent zijn instellingen, voor de eigenaar.
    Bot,
    /// Een bal: wie ertegenaan (erop) loopt, schopt hem een paar tegels
    /// verder in de richting waarin hij liep. Hij stuitert terug van wat
    /// in de weg staat; rolt hij tegen een doel (zie [`ItemDef::doel`]),
    /// dan is het een goal.
    Bal,
    /// Schaatsijs: wie erop stapt, glijdt door in de richting waarin hij
    /// liep, tot hij van het ijs af is of iets raakt.
    Ijs,
    /// Een beker: dubbelklik toont het opschrift; wie mag bouwen,
    /// graveert er één keer een tekst op (zie [`crate::beker`]).
    Beker,
}

impl Interaction {
    /// The state after a use, from `state`; dice and travel are decided
    /// elsewhere and keep their state here.
    pub fn next_state(self, state: u8) -> u8 {
        match self {
            Interaction::Toggle => u8::from(state == 0),
            Interaction::Cycle(n) => (state.saturating_add(1)) % n.max(1),
            Interaction::Play(n) => state % n.max(1) + 1,
            // Offline, without anyone walking up: one step of the flight.
            Interaction::Throw => (state + 1) % 4,
            Interaction::Punch => (state + 1) % 3,
            _ => state,
        }
    }

    /// What using it can put in your hand: anything from a fridge, only ice
    /// cream from an ice cart, nothing from the rest.
    pub fn treats(self) -> &'static [Snack] {
        match self {
            Interaction::Fridge => &Snack::ALL,
            Interaction::IceCart => &[Snack::Ijsje],
            _ => &[],
        }
    }

    /// Whether it switches on and off: on is every state but 0.
    pub fn switches(self) -> bool {
        matches!(self, Interaction::Toggle | Interaction::Cycle(_))
    }
}

/// The state of a dice while it rolls.
pub const DICE_ROLLING: u8 = 7;

/// The catalogue key of the trampoline: wie erop stilstaat, springt
/// vanzelf, en de mat veert mee (alleen op het scherm, zie de client).
pub const TRAMPOLINE: &str = "trampoline";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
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
    /// A one-way gate: walkable, but only towards its front.
    #[serde(default)]
    pub one_way: bool,
    /// You step into it, like a kleedhokje or a teleport booth: flat and
    /// walkable for the room, but drawn standing up, not as a mat.
    #[serde(default)]
    pub cabin: bool,
    /// Sold as a set of two, paired from the start: a teleporter that
    /// takes you from the one to the other, in whatever plek they stand.
    #[serde(default)]
    pub pair: bool,
    /// Niet te koop: alleen te verdienen op een spaarpad (zie
    /// [`crate::spaarpad`]). Niet op de Markt en niet in de gratis rugzak
    /// van de Proefplek; wel te ruilen.
    #[serde(default)]
    pub pad_only: bool,
    /// Een doel: een bal die ertegen rolt, telt als goal.
    #[serde(default)]
    pub doel: bool,
}

impl ItemDef {
    /// Of je dit zomaar kunt krijgen: op de Markt, of uit de gratis
    /// rugzak van de Proefplek. Spul van het zwembad en van een spaarpad
    /// niet.
    pub fn for_everyone(&self) -> bool {
        !self.pool_only && !self.pad_only
    }
}

/// The most colours an item can come in, besides its own.
pub const MAX_COLOURS: u8 = 8;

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

    /// Of dit een paspop met kleding is.
    pub fn is_kleding(&self) -> bool {
        crate::kleding::is_kleding(&self.key)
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
            one_way: self.one_way,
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
            if let Interaction::Cycle(n) | Interaction::Play(n) = def.interaction
                && !(2..=8).contains(&n)
            {
                return Err(format!("item {} has odd states", def.key));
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
            if def.pair && def.interaction != Interaction::Teleport {
                return Err(format!("only teleporters come in pairs, not {}", def.key));
            }
            if def.cabin && !(def.walkable && def.height == 0) {
                return Err(format!("item {} must be flat and walkable", def.key));
            }
            if def.one_way && !(def.walkable && def.width == 1 && def.length == 1 && !def.stackable)
            {
                return Err(format!(
                    "gate {} must be one tile, walkable and take nothing on top",
                    def.key
                ));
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

    /// The built-in catalogue, met een paspop voor elk kledingstuk.
    pub fn builtin() -> Self {
        match Self::parse(SPUL_RON) {
            Ok(mut catalogue) => {
                catalogue.add(crate::kleding::kleding().spul());
                catalogue
            }
            // Checked by a test; never happens in a build that passed it.
            Err(err) => panic!("assets/data/spul.ron is invalid: {err}"),
        }
    }

    /// Voegt soorten toe die niet uit `spul.ron` komen (de kleding).
    fn add(&mut self, defs: Vec<ItemDef>) {
        for def in defs {
            self.colours.extend((1..=def.colours).map(|n| ItemDef {
                key: colour_key(&def.key, n),
                ..def.clone()
            }));
            self.defs.push(def);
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
        let pair = r#"[(key: "a", name: "A", width: 1, length: 1, height: 1, pair: true)]"#;
        assert!(
            Catalogue::parse(pair).is_err(),
            "only teleporters come in pairs"
        );
        let gate = r#"[(key: "a", name: "A", width: 1, length: 1, height: 0, one_way: true)]"#;
        assert!(Catalogue::parse(gate).is_err(), "a gate is walkable");
        let many = r#"[(key: "a", name: "A", width: 1, length: 1, height: 1, colours: 9)]"#;
        assert!(Catalogue::parse(many).is_err());
    }

    #[test]
    fn using_goes_round_the_states() {
        let cycle = Interaction::Cycle(3);
        let mut state = 0;
        let seen: Vec<u8> = (0..4)
            .map(|_| {
                state = cycle.next_state(state);
                state
            })
            .collect();
        assert_eq!(seen, [1, 2, 0, 1]);
        let play = Interaction::Play(3);
        assert_eq!(
            [0, 1, 2, 3].map(|s| play.next_state(s)),
            [1, 2, 3, 1],
            "a piano never stops at 0"
        );
        assert_eq!(Interaction::Toggle.next_state(1), 0);
        assert!(Interaction::Cycle(5).switches() && !Interaction::Play(4).switches());
        assert_eq!(Interaction::IceCart.treats(), [Snack::Ijsje]);
        assert_eq!(Interaction::Fridge.treats().len(), Snack::ALL.len());
        assert!(Interaction::Toggle.treats().is_empty());
        let odd =
            r#"[(key: "a", name: "A", width: 1, length: 1, height: 1, interaction: Cycle(1))]"#;
        assert!(Catalogue::parse(odd).is_err());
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
