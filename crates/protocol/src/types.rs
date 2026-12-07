//! Data carried inside messages.

use serde::{Deserialize, Serialize};

use crate::ids::{AvatarId, ItemId, RoomId, UserId};

/// A floor tile in a Plek's grid.
///
/// Same shape and JSON form (`{"x":..,"y":..}`) as `TilePos` in
/// `pixelplein-world`; once both are on `main` this becomes a re-export of
/// that type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TilePos {
    pub x: i16,
    pub y: i16,
}

impl TilePos {
    pub const fn new(x: i16, y: i16) -> Self {
        Self { x, y }
    }
}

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
}

/// A one-off or lasting body action of an avatar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureKind {
    Wave,
    Dance,
    Sit,
}

/// Why the server refused or could not carry out a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The client speaks another [`PROTOCOL_VERSION`](crate::PROTOCOL_VERSION).
    VersionMismatch,
    /// The frame was not a valid message.
    BadMessage,
    /// A message arrived before `Hello`, or `Hello` arrived twice.
    NotLoggedIn,
    /// The session token is unknown or has expired.
    BadToken,
    /// The guest name breaks the naming rules or is taken.
    BadName,
    /// The request needs the player to be in a Plek.
    NotInRoom,
    /// No Plek with that id.
    RoomNotFound,
    /// The Plek has reached its maximum number of visitors.
    RoomFull,
    /// The Plek's door is locked, or the password is wrong.
    RoomLocked,
    /// The target tile cannot be walked to.
    BadTile,
    /// The chat message is empty or too long.
    BadChat,
    /// The whisper target is not in the Plek.
    BadTarget,
    /// Too many messages in a short time.
    RateLimited,
    /// Something went wrong on the server.
    Internal,
}

/// The logged-in player, as the server sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: UserId,
    pub name: String,
    /// `true` for a guest without an account.
    pub guest: bool,
}

/// What a client needs to know about a Plek it enters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomInfo {
    pub id: RoomId,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub max_users: u16,
}

/// Full state of one avatar, sent when it enters or in a snapshot.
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
}

/// One avatar's step during a tick: where it stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarStep {
    pub id: AvatarId,
    pub pos: TilePos,
    /// Height in half steps.
    pub z: i16,
    pub dir: Direction,
}

/// A piece of Spul placed in a Plek.
///
/// Preliminary: rooms have no Spul until milestone M7, which may extend
/// this type. Snapshots in the MVP carry an empty list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemState {
    pub id: ItemId,
    /// Key of the item definition in `assets/data/spul.ron`.
    pub def: String,
    pub pos: TilePos,
    /// Height in half steps.
    pub z: i16,
    /// Rotation: 0, 2, 4 or 6.
    pub rot: u8,
}
