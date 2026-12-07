//! What the client knows about the plek it is in, whoever runs it: the
//! offline room ([`crate::offline`]) or the server ([`crate::net`]).
//!
//! Both sources describe the plek with the same resource and messages, so
//! drawing, input and the avatars do not care where the plek comes from.

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, GestureKind};
use pixelplein_world::{Height, RoomLayout, TilePos};

/// Seconds between two room ticks, the same in the offline room and on the
/// server. An avatar takes this long to glide from one tile to the next.
pub const TICK_SECONDS: f32 = 0.5;

/// The plek on screen. `layout` is `None` until the first plek arrives.
/// Replacing it redraws the floor and removes every avatar.
#[derive(Resource, Default, Debug)]
pub struct CurrentRoom {
    pub name: String,
    pub layout: Option<RoomLayout>,
    /// The avatar the player controls, once known.
    pub own: Option<u32>,
}

impl CurrentRoom {
    /// The plek `name` with floor plan `layout`.
    pub fn new(name: impl Into<String>, layout: RoomLayout) -> Self {
        Self {
            name: name.into(),
            layout: Some(layout),
            own: None,
        }
    }
}

/// One line about the connection, shown at the top of the screen.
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
}

/// An avatar left the plek.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvatarGone(pub u32);

/// An avatar said something.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ChatSaid {
    pub from: u32,
    pub text: String,
    /// Shouted: the balloon stands out.
    pub loud: bool,
    /// Whispered: only the two of them see it.
    pub quiet: bool,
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
        .init_resource::<MyLook>()
        .add_message::<AvatarRestyled>()
        .add_message::<AvatarGestured>()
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
