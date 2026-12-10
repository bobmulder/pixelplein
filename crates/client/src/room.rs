//! What the client knows about the plek it is in, whoever runs it: the
//! offline room ([`crate::offline`]) or the server ([`crate::net`]).
//!
//! Both sources describe the plek with the same resource and messages, so
//! drawing, input and the avatars do not care where the plek comes from.

use bevy::prelude::*;
use std::collections::BTreeMap;

use pixelplein_protocol::{
    Appearance, Direction, GestureKind, Interaction, ItemDef, ItemState, RoomInfo, RugzakItem,
    Snack,
};
use pixelplein_world::{Furniture, Height, Item, RoomLayout, TilePos};

/// Seconds between two room ticks, the same in the offline room and on the
/// server. An avatar takes this long to glide from one tile to the next.
pub const TICK_SECONDS: f32 = 0.5;

/// The plek on screen. `layout` is `None` until the first plek arrives.
/// Replacing it redraws the floor and removes every avatar.
#[derive(Resource, Default, Debug)]
pub struct CurrentRoom {
    /// The plek's id on the server; 0 offline.
    pub id: u64,
    pub name: String,
    pub layout: Option<RoomLayout>,
    /// The avatar the player controls, once known.
    pub own: Option<u32>,
    /// Whether the player may place spul here.
    pub may_build: bool,
}

impl CurrentRoom {
    /// The plek `name` with floor plan `layout`.
    pub fn new(name: impl Into<String>, layout: RoomLayout) -> Self {
        Self {
            id: 0,
            name: name.into(),
            layout: Some(layout),
            own: None,
            may_build: false,
        }
    }
}

/// Everything else the server says about the current plek: its settings
/// and, for its owner, who may build. Kept apart from [`CurrentRoom`], so a
/// change of settings does not clear the plek.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct PlekDetails {
    pub info: RoomInfo,
    /// Players with building rights; only sent to the owner.
    pub rights: Vec<String>,
    /// Players who may always come in; only sent to the owner.
    pub guests: Vec<String>,
}

impl PlekDetails {
    /// Builders and guests, in the order the settings list them.
    pub fn people(&self) -> Vec<Person> {
        let builders = self.rights.iter().map(|n| Person::Builder(n.clone()));
        let guests = self.guests.iter().map(|n| Person::Guest(n.clone()));
        builders.chain(guests).collect()
    }
}

/// Someone the owner of a plek named: a builder or a guest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Person {
    Builder(String),
    Guest(String),
}

/// The spul in the current plek. Kept apart from [`CurrentRoom`], so a
/// change to the spul does not redraw the floor.
#[derive(Resource, Default, Debug, Clone)]
pub struct RoomSpul {
    /// Where every item stands, for drawing and for the placement rules.
    pub furniture: Furniture,
    /// Catalogue key of every item, by id.
    pub defs: BTreeMap<u64, String>,
    /// What items show, such as a lamp that is on (design M13); 0 if
    /// missing.
    pub states: BTreeMap<u64, u8>,
    /// Where deurmatten send you, by item id.
    pub targets: BTreeMap<u64, u64>,
}

impl RoomSpul {
    /// Puts an item in, or moves it if it is there already. Items with an
    /// unknown key are left out.
    pub fn set(&mut self, item: &ItemState) {
        let Some(def) = crate::spul::catalogue().get(&item.def) else {
            warn!("onbekend spul {}", item.def);
            return;
        };
        self.furniture.insert(
            item.id.0,
            Item {
                shape: def.shape(),
                pos: item.pos,
                rot: item.rot,
                z: item.z,
            },
        );
        self.defs.insert(item.id.0, item.def.clone());
        self.set_state(item.id.0, item.state);
        match item.target {
            Some(room) => self.targets.insert(item.id.0, room.0),
            None => self.targets.remove(&item.id.0),
        };
    }

    pub fn remove(&mut self, id: u64) {
        self.furniture.remove(id);
        self.defs.remove(&id);
        self.states.remove(&id);
        self.targets.remove(&id);
    }

    /// What item `id` shows.
    pub fn state(&self, id: u64) -> u8 {
        self.states.get(&id).copied().unwrap_or(0)
    }

    pub fn set_state(&mut self, id: u64, state: u8) {
        if state == 0 {
            self.states.remove(&id);
        } else {
            self.states.insert(id, state);
        }
    }

    /// The item on top at `tile` and what using it does, if anything.
    /// A wall item above the tile counts when what stands there does
    /// nothing.
    pub fn usable_at(&self, tile: TilePos) -> Option<(u64, &'static ItemDef)> {
        let usable = |id: u64| {
            let def = crate::spul::catalogue().get(self.defs.get(&id)?)?;
            (def.interaction != Interaction::None).then_some((id, def))
        };
        let standing = self.furniture.top_at(tile, None).map(|(id, _)| id);
        let hanging = self.furniture.wall_at(tile, None).map(|(id, _)| id);
        standing
            .and_then(usable)
            .or_else(|| hanging.and_then(usable))
    }

    /// The spul of a snapshot.
    pub fn from_items(items: &[ItemState]) -> Self {
        let mut spul = Self::default();
        for item in items {
            spul.set(item);
        }
        spul
    }
}

/// What the player wants to do with the spul in a plek.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum BuildRequest {
    Place {
        def: String,
        pos: TilePos,
        rot: u8,
    },
    Move {
        id: u64,
        pos: TilePos,
        rot: u8,
    },
    Rotate {
        id: u64,
    },
    Pickup {
        id: u64,
    },
    /// Pick up all spul in the plek (the owner, or where everyone builds).
    PickupAll,
    /// Put item `id` from the rugzak down (in a player's plek, design M10).
    PlaceOwned {
        id: u64,
        pos: TilePos,
        rot: u8,
    },
    /// Switch, roll or go through an item (design M13).
    Use {
        id: u64,
    },
    /// Point a deurmat at the plek `room`.
    Target {
        id: u64,
        room: u64,
    },
}

/// How many Knopen the player has; `None` for guests and offline.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MyKnopen(pub Option<u32>);

/// De patronen die de speler kocht (sleutels uit
/// `pixelplein_protocol::patroon`), zoals de server ze stuurde.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MijnPatronen(pub Vec<String>);

impl MijnPatronen {
    pub fn heeft(&self, patroon: &pixelplein_protocol::patroon::Patroon) -> bool {
        patroon.gratis() || self.0.contains(&patroon.key())
    }
}

/// What is in the player's rugzak (design M10), oldest first.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MyRugzak(pub Vec<RugzakItem>);

impl MyRugzak {
    /// Adds an item unless it is in already.
    pub fn add(&mut self, item: &RugzakItem) {
        if !self.0.iter().any(|i| i.id == item.id) {
            self.0.push(item.clone());
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.0.retain(|i| i.id.0 != id);
    }

    /// How many items of kind `def` it holds.
    pub fn count(&self, def: &str) -> usize {
        self.0.iter().filter(|i| i.def == def).count()
    }

    /// The oldest item of kind `def`.
    pub fn first(&self, def: &str) -> Option<u64> {
        self.0.iter().find(|i| i.def == def).map(|i| i.id.0)
    }

    /// All items of kind `def`, oldest first.
    pub fn all(&self, def: &str) -> Vec<u64> {
        self.0
            .iter()
            .filter(|i| i.def == def)
            .map(|i| i.id.0)
            .collect()
    }
}

/// The player wants to choose where a deurmat goes: the Plattegrond opens
/// to pick a plek.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DestinationWanted(pub u64);

/// The player wants to go to another plek.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomChosen(pub u64);

/// A form has the keyboard, so typing does not go to the chat bar. Each
/// form keeps its own flag.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardTaken {
    /// The login form.
    pub account: bool,
    /// The Plattegrond or the plek settings.
    pub plekken: bool,
    /// The Buren panel.
    pub buren: bool,
    /// The zin on your own visitekaartje.
    pub kaartje: bool,
    /// Een boodschap in het gastenboek.
    pub gastenboek: bool,
    /// De naam van een nieuw huisdier.
    pub dieren: bool,
    /// De naam en zinnen van een bot.
    pub bot: bool,
    /// Een opschrift op een beker.
    pub beker: bool,
}

impl KeyboardTaken {
    pub fn any(&self) -> bool {
        self.account
            || self.plekken
            || self.buren
            || self.kaartje
            || self.gastenboek
            || self.dieren
            || self.bot
            || self.beker
    }
}

/// How the connection is, while there is no plek: "Verbinden...", why you
/// are out (banned, logged in elsewhere, the session ran out). The status
/// bar shows it instead of the plek, and the login form says why it is
/// there. What just happened is a [`crate::melding::Melding`] instead.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct StatusLine(pub String);

/// An avatar entered the plek, or was already there when we came in.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct AvatarAppeared {
    pub id: u32,
    pub name: String,
    pub pos: TilePos,
    pub z: Height,
    pub appearance: Appearance,
    /// A lasting gesture (sitting, dancing) it is making.
    pub gesture: Option<GestureKind>,
    /// Asleep.
    pub asleep: bool,
    /// The way it looks.
    pub dir: Direction,
}

/// An avatar changed how it looks.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarRestyled {
    pub id: u32,
    pub appearance: Appearance,
}

/// An avatar made a gesture; `None` ends sitting or dancing.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarGestured {
    pub id: u32,
    pub kind: Option<GestureKind>,
}

/// An avatar took something from a fridge; `None` when it is eaten up.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarHeld {
    pub id: u32,
    pub snack: Option<Snack>,
}

/// How the player wants to look. Starts random (or as saved in the
/// browser) and changes in the editor.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MyLook(pub Appearance);

/// The player settled on a new look in the editor.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookChosen(pub Appearance);

/// The player picked a gesture.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GestureChosen(pub GestureKind);

/// An avatar moved one tile.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarStepped {
    pub id: u32,
    pub to: TilePos,
    pub z: Height,
    /// Een rolpad schoof het door: glijden, niet lopen.
    pub rolled: bool,
}

/// An avatar left the plek.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarGone(pub u32);

/// An avatar said something.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChatSaid {
    pub from: u32,
    pub text: String,
    /// How it was said: the kind of cloud it gets.
    pub kind: SaidKind,
}

impl ChatSaid {
    /// `text`, said normally by avatar `from`.
    pub fn say(from: u32, text: impl Into<String>) -> Self {
        Self {
            from,
            text: text.into(),
            kind: SaidKind::Say,
        }
    }
}

/// How a line of chat was said, as the client shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaidKind {
    /// Normal speech.
    #[default]
    Say,
    /// Shouted: the cloud stands out.
    Shout,
    /// Whispered to this avatar: only the two of them see it.
    Whisper(u32),
    /// A thought (`/denk`).
    Think,
    /// An announcement from a beheerder (`/omroep`).
    Announce,
}

impl From<pixelplein_protocol::ChatMode> for SaidKind {
    fn from(mode: pixelplein_protocol::ChatMode) -> Self {
        use pixelplein_protocol::ChatMode;
        match mode {
            ChatMode::Say => Self::Say,
            ChatMode::Shout => Self::Shout,
            ChatMode::Whisper { target } => Self::Whisper(target.0),
            ChatMode::Think => Self::Think,
            ChatMode::Announce => Self::Announce,
        }
    }
}

/// The player typed a chat line and pressed Enter.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChatTyped(pub String);

/// Order within a frame: whatever changes the plek (the server or the
/// offline room) runs before whatever draws it, so a message is on screen
/// in the frame it arrives.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoomSystems {
    /// Writes [`CurrentRoom`] and the avatar and chat messages.
    Sources,
    /// Reads them: the plek and its avatars.
    Views,
    /// Drawn on top of the avatars, such as chat balloons.
    Overlays,
}

/// Registers the resource, messages and system order above. Every plugin that uses them
/// calls this, so plugins can be combined freely (in tests too).
pub fn register(app: &mut App) {
    app.init_resource::<CurrentRoom>()
        .init_resource::<StatusLine>()
        .init_resource::<KeyboardTaken>()
        .init_resource::<MyLook>()
        .init_resource::<RoomSpul>()
        .init_resource::<PlekDetails>()
        .init_resource::<MyKnopen>()
        .init_resource::<MyRugzak>()
        .init_resource::<MijnPatronen>()
        .add_message::<crate::melding::Melding>()
        .add_message::<BuildRequest>()
        .add_message::<RoomChosen>()
        .add_message::<DestinationWanted>()
        .add_message::<AvatarRestyled>()
        .add_message::<AvatarGestured>()
        .add_message::<AvatarHeld>()
        .add_message::<LookChosen>()
        .add_message::<GestureChosen>()
        .add_message::<AvatarAppeared>()
        .add_message::<AvatarStepped>()
        .add_message::<AvatarGone>()
        .add_message::<ChatSaid>()
        .add_message::<ChatTyped>()
        .configure_sets(
            Update,
            (
                RoomSystems::Sources,
                RoomSystems::Views,
                RoomSystems::Overlays,
            )
                .chain(),
        );
}
