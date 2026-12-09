//! Data carried inside messages.

use serde::{Deserialize, Serialize};

use crate::ids::{AvatarId, ItemId, RoomId, UserId};
use crate::kleding::Gedragen;
use crate::rooms::DoorMode;

/// A floor tile in a Plek's grid: the same type as in `pixelplein-world`,
/// on the wire `{"x":..,"y":..}`.
pub use pixelplein_world::TilePos;

/// One of eight directions an avatar can face, in screen terms of the
/// isometric view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    North,
    NorthEast,
    East,
    SouthEast,
    #[default]
    South,
    SouthWest,
    West,
    NorthWest,
}

impl Direction {
    /// The way an item with rotation `rot` faces, and so the way someone
    /// sitting on it looks: 0 faces `+y`, and each step of 2 turns a
    /// quarter clockwise on screen.
    pub fn from_rotation(rot: u8) -> Self {
        match rot {
            2 => Self::NorthWest,
            4 => Self::NorthEast,
            6 => Self::SouthEast,
            _ => Self::SouthWest,
        }
    }
}

/// How a chat message is spoken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatMode {
    /// Normal speech, seen by everyone in the Plek.
    #[default]
    Say,
    /// Shouted, shown louder to everyone in the Plek.
    Shout,
    /// Only the speaker and the target see it.
    Whisper { target: AvatarId },
    /// A thought: seen by everyone, in a thought cloud (`/denk`).
    Think,
    /// An announcement from a beheerder, in the dark cloud of the game
    /// (`/omroep`). The server refuses it from anyone else.
    Announce,
}

/// A one-off or lasting body action of an avatar.
///
/// Dancing and sitting last until the avatar walks. Sleeping lasts until
/// the avatar does anything at all, and comes on its own after a while of
/// standing still; it can go with sitting ([`AvatarState::asleep`]). The
/// rest is over in a moment and changes nothing that lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureKind {
    Wave,
    Dance,
    Sit,
    Jump,
    Laugh,
    Angry,
    Surprised,
    Sad,
    Wink,
    Clap,
    Point,
    Sleep,
    /// Throwing a ball, at a basketball hoop. Not in the actions menu.
    Throw,
    /// Punching, at a punching bag. Not in the actions menu.
    Punch,
}

impl GestureKind {
    /// Every gesture, in the order of the actions menu.
    pub const ALL: [Self; 12] = [
        Self::Wave,
        Self::Dance,
        Self::Sit,
        Self::Jump,
        Self::Clap,
        Self::Point,
        Self::Laugh,
        Self::Wink,
        Self::Surprised,
        Self::Sad,
        Self::Angry,
        Self::Sleep,
    ];

    /// Dancing and sitting last until the avatar walks away.
    pub fn is_lasting(self) -> bool {
        matches!(self, Self::Dance | Self::Sit)
    }

    /// Over in a moment: everything but dancing, sitting and sleeping.
    pub fn is_brief(self) -> bool {
        !self.is_lasting() && self != Self::Sleep
    }
}

/// Why the server refused or could not carry out a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The client speaks another [`PROTOCOL_VERSION`](crate::PROTOCOL_VERSION).
    VersionMismatch,
    /// The frame was not a valid message.
    BadMessage,
    /// A message arrived before `Hello`, `Hello` arrived twice, or it came
    /// without a session token.
    NotLoggedIn,
    /// The session token is unknown or has expired.
    BadToken,
    /// The account is already logged in elsewhere.
    BadName,
    /// The request needs the player to be in a Plek.
    NotInRoom,
    /// No Plek with that id.
    RoomNotFound,
    /// The Plek has reached its maximum number of visitors.
    RoomFull,
    /// The Plek's door is locked.
    RoomLocked,
    /// The Plek is private and the player is not on its guest list.
    RoomPrivate,
    /// The Plek's door needs a password, and none or a wrong one came.
    PasswordNeeded,
    /// The settings of a Plek break the rules.
    BadSettings,
    /// The player owns as many Plekken as allowed.
    TooManyRooms,
    /// The player has a star on as many Plekken as allowed.
    TooManyFavorites,
    /// No account with that name.
    UnknownPlayer,
    /// The item cannot be used, or not like this.
    CannotUse,
    /// Not enough Knopen for this.
    NotEnoughKnopen,
    /// That is not for sale in the Markt, or not in your rugzak.
    NotForSale,
    /// The target tile cannot be walked to.
    BadTile,
    /// The chat message is empty or too long.
    BadChat,
    /// The whisper target is not in the Plek.
    BadTarget,
    /// The appearance has a colour out of range.
    BadAppearance,
    /// The player may not change the spul in this Plek.
    NoRights,
    /// The item cannot go there, or is not known.
    BadPlacement,
    /// That player is not your Buur, or there is no such request.
    NotBuren,
    /// You or they have as many Buren, or open requests, as allowed.
    TooManyBuren,
    /// The Buur is offline or in no Plek, or cannot receive more messages.
    BuurAway,
    /// No ruil, or no request to ruil, with that player; or one of you
    /// is busy with another ruil.
    NoRuil,
    /// The owner or a beheerder muted you in this Plek.
    Muted,
    /// You are banned from this Plek.
    Banned,
    /// Your account is banned from Pixelplein; the server closes the
    /// connection.
    BannedEverywhere,
    /// Only the owner of the Plek or a beheerder may do that.
    NotModerator,
    /// Nobody inside can open the door.
    NoAnswer,
    /// The account was deleted; the server closes the connection.
    AccountDeleted,
    /// Too many messages in a short time.
    RateLimited,
    /// Something went wrong on the server.
    Internal,
    /// Die functie staat uit (zie [`Flag`](crate::Flag)).
    FeatureOff,
}

/// The logged-in player, as the server sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: UserId,
    pub name: String,
}

/// What a client needs to know about a Plek it enters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomInfo {
    pub id: RoomId,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub max_users: u16,
    /// Whether this player may place, move and pick up spul here.
    #[serde(default, skip_serializing_if = "is_false")]
    pub may_build: bool,
    /// The owner's name; none for Pixelplein's own Plekken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Whether this player owns the Plek and may change its settings.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_owner: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub door: DoorMode,
    /// Wall and floor colour, each below [`ROOM_COLOURS`](crate::ROOM_COLOURS).
    #[serde(default, skip_serializing_if = "is_default")]
    pub wall: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub floor: u8,
    /// Behang, vloerpatroon en uitzicht (zie [`crate::patroon`]).
    #[serde(default, skip_serializing_if = "is_default")]
    pub wall_pattern: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub floor_pattern: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub view: u8,
    /// Sfeer en regels; de eigen filterwoorden alleen voor de eigenaar.
    #[serde(default, skip_serializing_if = "is_default")]
    pub options: crate::rooms::RoomOptions,
    /// Of deze speler hier mag dempen, wegsturen en bannen: de eigenaar,
    /// of een bouwer als de eigenaar dat toestaat.
    #[serde(default, skip_serializing_if = "is_false")]
    pub may_moderate: bool,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Full state of one avatar, sent when it enters or in a snapshot.
/// Number of skin tones a player can pick from (`Appearance::skin`).
pub const SKIN_TONES: u8 = 6;

/// Number of body colours a player can pick from (`Appearance::body`).
pub const BODY_COLOURS: u8 = 10;

/// What an avatar looks like (design 2.2). Colours are indices into the
/// client's palette, so the server only has to check ranges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Appearance {
    /// Skin tone, below [`SKIN_TONES`].
    pub skin: u8,
    /// Body colour, below [`BODY_COLOURS`].
    pub body: u8,
    pub pattern: Pattern,
    pub hat: Hat,
    pub eyes: Eyes,
    /// In swimwear, from a kleedhokje in the zwembad. Only the server
    /// sets it, and only for as long as the player is in that plek.
    #[serde(default, skip_serializing_if = "is_false")]
    pub swim: bool,
    /// Kleding uit de Markt die het account aanheeft, per vak. De server
    /// laat alleen kleding uit de eigen kledingkast toe.
    #[serde(default, skip_serializing_if = "Gedragen::is_leeg")]
    pub kleding: Gedragen,
    /// Kapsel en haarkleur, vrij te kiezen. `None` bij accounts van vóór
    /// deze keuze: die houden het haar dat uit de rest volgde
    /// ([`Appearance::haar_of_afgeleid`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haar: Option<Haar>,
}

/// Zoveel kapsels zijn er (`Haar::stijl`).
pub const HAARSTIJLEN: u8 = 9;

/// Zoveel haarkleuren zijn er (`Haar::kleur`).
pub const HAARKLEUREN: u8 = 8;

/// Het haar van een avatar: welk kapsel en welke kleur, elk een nummer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Haar {
    /// Onder [`HAARSTIJLEN`].
    pub stijl: u8,
    /// Onder [`HAARKLEUREN`].
    pub kleur: u8,
}

impl Appearance {
    /// Whether every colour index is in range.
    pub fn is_valid(&self) -> bool {
        self.skin < SKIN_TONES
            && self.body < BODY_COLOURS
            && self.kleding.is_valid()
            && self
                .haar
                .is_none_or(|h| h.stijl < HAARSTIJLEN && h.kleur < HAARKLEUREN)
    }

    /// Het haar: het gekozen, of voor oude accounts het haar dat uit huid,
    /// kleur, patroon en ogen volgde (zo zagen ze er altijd uit).
    pub fn haar_of_afgeleid(&self) -> Haar {
        if let Some(haar) = self.haar {
            return haar;
        }
        let pattern = Pattern::ALL
            .iter()
            .position(|p| *p == self.pattern)
            .unwrap_or(0);
        let eyes = Eyes::ALL.iter().position(|e| *e == self.eyes).unwrap_or(0);
        let mix = usize::from(self.skin) * 7 + usize::from(self.body) * 3 + pattern * 5 + eyes * 2;
        Haar {
            stijl: (mix % usize::from(HAARSTIJLEN)) as u8,
            kleur: ((mix / 3 + usize::from(self.skin)) % usize::from(HAARKLEUREN)) as u8,
        }
    }

    /// A varied look for a new account, the same for the same `seed`.
    pub fn from_seed(seed: u64) -> Self {
        // A small mix so neighbouring seeds look different.
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |n: u64| {
            x ^= x >> 29;
            x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            ((x >> 32) % n) as u8
        };
        Self {
            skin: pick(u64::from(SKIN_TONES)),
            body: pick(u64::from(BODY_COLOURS)),
            pattern: Pattern::ALL[usize::from(pick(Pattern::ALL.len() as u64))],
            hat: Hat::ALL[usize::from(pick(Hat::ALL.len() as u64))],
            eyes: Eyes::ALL[usize::from(pick(Eyes::ALL.len() as u64))],
            swim: false,
            kleding: Gedragen::default(),
            haar: Some(Haar {
                stijl: pick(u64::from(HAARSTIJLEN)),
                kleur: pick(u64::from(HAARKLEUREN)),
            }),
        }
    }
}

/// The pattern on an avatar's body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    #[default]
    Plain,
    Stripes,
    Dots,
}

impl Pattern {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Stripes, Self::Dots];
}

/// What an avatar wears on its head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hat {
    #[default]
    None,
    Cap,
    Beanie,
    Crown,
    Headphones,
}

impl Hat {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Cap,
        Self::Beanie,
        Self::Crown,
        Self::Headphones,
    ];
}

/// Something an avatar holds, taken from a fridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Snack {
    Cola,
    Appelsap,
    Ijsje,
    Kaas,
    Appel,
}

impl Snack {
    pub const ALL: [Self; 5] = [
        Self::Cola,
        Self::Appelsap,
        Self::Ijsje,
        Self::Kaas,
        Self::Appel,
    ];

    /// Hoe hij heet, met een lidwoord ervoor: "een cola".
    pub fn met_lidwoord(self) -> &'static str {
        match self {
            Self::Cola => pixelplein_tekst::Tekst::SnackCola,
            Self::Appelsap => pixelplein_tekst::Tekst::SnackAppelsap,
            Self::Ijsje => pixelplein_tekst::Tekst::SnackIjsje,
            Self::Kaas => pixelplein_tekst::Tekst::SnackKaas,
            Self::Appel => pixelplein_tekst::Tekst::SnackAppel,
        }
        .tekst()
    }
}

/// The shape of an avatar's eyes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eyes {
    #[default]
    Dots,
    Round,
    Sleepy,
    Happy,
}

impl Eyes {
    pub const ALL: [Self; 4] = [Self::Dots, Self::Round, Self::Sleepy, Self::Happy];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarState {
    pub id: AvatarId,
    pub user: UserId,
    pub name: String,
    pub pos: TilePos,
    /// Height in half steps, as in `pixelplein-world`.
    pub z: i16,
    pub dir: Direction,
    /// A lasting gesture (sitting, dancing), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gesture: Option<GestureKind>,
    /// Asleep: after a while without doing anything, or by choice. A
    /// sleeper can sit at the same time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asleep: bool,
    #[serde(default)]
    pub appearance: Appearance,
    /// Een bot, geen speler: de laadpaal waar hij bij hoort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<u64>,
}

/// One avatar's step during a tick: where it stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarStep {
    pub id: AvatarId,
    pub pos: TilePos,
    /// Height in half steps.
    pub z: i16,
    pub dir: Direction,
    /// Carried by a rolpad instead of walking: it glides without walking
    /// and keeps looking the way it looked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rolled: bool,
}

/// A piece of Spul placed in a Plek.
///
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemState {
    pub id: ItemId,
    /// Key of the item definition in `assets/data/spul.ron`.
    pub def: String,
    pub pos: TilePos,
    /// Height in half steps.
    pub z: i16,
    /// Rotation: 0, 2, 4 or 6.
    pub rot: u8,
    /// What it shows: on or off, the number on a dice (design M13).
    #[serde(default, skip_serializing_if = "is_default")]
    pub state: u8,
    /// Where a deurmat sends you, once chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<RoomId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haar_is_vrij_en_oude_accounts_houden_hun_haar() {
        let oud = Appearance {
            skin: 3,
            body: 5,
            ..Appearance::default()
        };
        let afgeleid = oud.haar_of_afgeleid();
        assert!(afgeleid.stijl < HAARSTIJLEN && afgeleid.kleur < HAARKLEUREN);
        let gekozen = Haar { stijl: 2, kleur: 7 };
        let nieuw = Appearance {
            haar: Some(gekozen),
            ..oud
        };
        assert_eq!(nieuw.haar_of_afgeleid(), gekozen);
        let andere_kleur = Appearance { body: 1, ..nieuw };
        assert_eq!(
            andere_kleur.haar_of_afgeleid(),
            gekozen,
            "kleding laat het haar"
        );
        assert!(nieuw.is_valid());
        let te_veel = Appearance {
            haar: Some(Haar { stijl: 9, kleur: 0 }),
            ..oud
        };
        assert!(!te_veel.is_valid());
        assert!(Appearance::from_seed(7).haar.is_some());
    }
}
