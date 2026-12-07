//! The Pixelplein colours: warm cream, pastel floors, dark blue ink and one
//! orange accent (design 2.2). Every shape in the client takes its colour
//! from here.

use bevy::color::Color;

/// Warm cream background.
pub const BACKGROUND: Color = Color::srgb(0.98, 0.95, 0.89);

/// Dark blue, for text and small details such as eyes.
pub const INK: Color = Color::srgb(0.14, 0.19, 0.29);

/// The one accent colour, used for the hover marker.
pub const ACCENT: Color = Color::srgb(0.96, 0.55, 0.22);

/// Pastel mint floor, top face.
pub const FLOOR: Color = Color::srgb(0.80, 0.91, 0.84);

/// The thin grid line around each floor tile.
pub const FLOOR_GRID: Color = Color::srgb(0.72, 0.85, 0.77);

/// Side of a floor slab facing the bottom left.
pub const FLOOR_SIDE_LEFT: Color = Color::srgb(0.60, 0.75, 0.66);

/// Side of a floor slab facing the bottom right.
pub const FLOOR_SIDE_RIGHT: Color = Color::srgb(0.51, 0.66, 0.58);

/// Wall along the top-left edge of the room.
pub const WALL_LEFT: Color = Color::srgb(0.98, 0.82, 0.71);

/// Wall along the top-right edge of the room (a shade darker).
pub const WALL_RIGHT: Color = Color::srgb(0.93, 0.74, 0.62);

/// The lighter band along the top of every wall.
pub const WALL_TOP: Color = Color::srgb(1.0, 0.90, 0.82);

/// The opening of the door.
pub const DOOR: Color = Color::srgb(0.36, 0.30, 0.40);

/// The avatar's body.
pub const AVATAR_BODY: Color = Color::srgb(0.33, 0.56, 0.86);
/// Body colours handed out to avatars by id, until players pick their own
/// (M6).
pub const AVATAR_BODIES: [Color; 6] = [
    AVATAR_BODY,
    Color::srgb(0.90, 0.45, 0.50),
    Color::srgb(0.45, 0.72, 0.48),
    Color::srgb(0.66, 0.50, 0.84),
    Color::srgb(0.95, 0.70, 0.30),
    Color::srgb(0.30, 0.70, 0.75),
];
/// The player's own name label, and other things that are "yours".
pub const ACCENT_DARK: Color = Color::srgb(0.78, 0.38, 0.10);
/// Chat balloons.
pub const BALLOON: Color = Color::srgb(1.0, 1.0, 1.0);
pub const BALLOON_LOUD: Color = Color::srgb(1.0, 0.93, 0.80);
pub const BALLOON_QUIET: Color = Color::srgb(0.90, 0.92, 0.97);
/// Panels on screen: the chat bar and the status line.
pub const PANEL: Color = Color::srgba(0.14, 0.19, 0.29, 0.85);
pub const PANEL_TEXT: Color = Color::srgb(0.98, 0.95, 0.89);
pub const PANEL_HINT: Color = Color::srgb(0.70, 0.72, 0.78);

/// The avatar's head and arms.
pub const AVATAR_SKIN: Color = Color::srgb(0.95, 0.78, 0.62);

/// The soft shadow under an avatar.
pub const SHADOW: Color = Color::srgba(0.14, 0.19, 0.29, 0.22);
