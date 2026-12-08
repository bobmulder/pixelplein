//! The Pixelplein colours: warm cream, pastel floors, dark blue ink and one
//! orange accent (design 2.2). Every shape in the client takes its colour
//! from here.

use bevy::color::{Color, Mix};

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
/// Body colours players pick from, by `Appearance::body`.
pub const BODY_COLOURS: [Color; pixelplein_protocol::BODY_COLOURS as usize] = [
    Color::srgb(0.33, 0.56, 0.86),
    Color::srgb(0.90, 0.45, 0.50),
    Color::srgb(0.45, 0.72, 0.48),
    Color::srgb(0.66, 0.50, 0.84),
    Color::srgb(0.95, 0.70, 0.30),
    Color::srgb(0.30, 0.70, 0.75),
    Color::srgb(0.85, 0.30, 0.28),
    Color::srgb(0.96, 0.86, 0.38),
    Color::srgb(0.55, 0.58, 0.64),
    Color::srgb(0.58, 0.42, 0.32),
];
/// Dutch names of the body colours, for the editor.
pub const BODY_NAMES: [&str; pixelplein_protocol::BODY_COLOURS as usize] = [
    "Blauw", "Roze", "Groen", "Paars", "Oranje", "Zeegroen", "Rood", "Geel", "Grijs", "Bruin",
];
/// Skin tones players pick from, by `Appearance::skin`.
pub const SKIN_TONES: [Color; pixelplein_protocol::SKIN_TONES as usize] = [
    Color::srgb(0.98, 0.86, 0.74),
    Color::srgb(0.95, 0.78, 0.62),
    Color::srgb(0.85, 0.66, 0.48),
    Color::srgb(0.70, 0.50, 0.34),
    Color::srgb(0.52, 0.36, 0.24),
    Color::srgb(0.36, 0.25, 0.18),
];
/// The crown.
pub const GOLD: Color = Color::srgb(0.98, 0.78, 0.25);
/// Darker and lighter shades for patterns, hats and balloons.
pub fn darker(color: Color, amount: f32) -> Color {
    color.mix(&INK, amount)
}
pub fn lighter(color: Color, amount: f32) -> Color {
    color.mix(&Color::WHITE, amount)
}
/// The player's own name label, and other things that are "yours".
pub const ACCENT_DARK: Color = Color::srgb(0.78, 0.38, 0.10);
/// Panels on screen: the chat bar and the status line.
pub const PANEL: Color = Color::srgba(0.14, 0.19, 0.29, 0.85);
pub const PANEL_TEXT: Color = Color::srgb(0.98, 0.95, 0.89);
pub const PANEL_HINT: Color = Color::srgb(0.70, 0.72, 0.78);

/// The soft shadow under an avatar.
pub const SHADOW: Color = Color::srgba(0.14, 0.19, 0.29, 0.22);

/// The colours of one floor a plek can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorColours {
    pub top: Color,
    pub grid: Color,
    pub side_left: Color,
    pub side_right: Color,
}

/// The colours of one kind of wall a plek can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallColours {
    pub left: Color,
    pub right: Color,
    pub top: Color,
}

const ROOM_COLOURS: usize = pixelplein_protocol::ROOM_COLOURS as usize;

/// Top faces of the floors to choose from; the first is the mint of the
/// Plein.
const FLOOR_TOPS: [Color; ROOM_COLOURS] = [
    FLOOR,
    Color::srgb(0.93, 0.86, 0.72),
    Color::srgb(0.86, 0.82, 0.93),
    Color::srgb(0.78, 0.88, 0.95),
    Color::srgb(0.90, 0.74, 0.64),
    Color::srgb(0.72, 0.76, 0.82),
];

/// Names of the floors, in the plek settings.
pub const FLOOR_NAMES: [&str; ROOM_COLOURS] =
    ["mint", "zand", "lavendel", "hemel", "klei", "leisteen"];

/// Left faces of the walls to choose from; the first is the peach of the
/// Plein.
const WALL_FACES: [Color; ROOM_COLOURS] = [
    WALL_LEFT,
    Color::srgb(0.97, 0.94, 0.86),
    Color::srgb(0.80, 0.87, 0.76),
    Color::srgb(0.85, 0.80, 0.92),
    Color::srgb(0.66, 0.80, 0.86),
    Color::srgb(0.84, 0.56, 0.48),
];

/// Names of the walls, in the plek settings.
pub const WALL_NAMES: [&str; ROOM_COLOURS] = ["perzik", "room", "salie", "lila", "zee", "baksteen"];

/// Floor colour `index`; out of range gives the first.
pub fn floor_colours(index: u8) -> FloorColours {
    if index == 0 {
        return FloorColours {
            top: FLOOR,
            grid: FLOOR_GRID,
            side_left: FLOOR_SIDE_LEFT,
            side_right: FLOOR_SIDE_RIGHT,
        };
    }
    let top = FLOOR_TOPS.get(usize::from(index)).copied().unwrap_or(FLOOR);
    FloorColours {
        top,
        grid: darker(top, 0.07),
        side_left: darker(top, 0.22),
        side_right: darker(top, 0.32),
    }
}

/// Wall colour `index`; out of range gives the first.
pub fn wall_colours(index: u8) -> WallColours {
    if index == 0 {
        return WallColours {
            left: WALL_LEFT,
            right: WALL_RIGHT,
            top: WALL_TOP,
        };
    }
    let left = WALL_FACES
        .get(usize::from(index))
        .copied()
        .unwrap_or(WALL_LEFT);
    WallColours {
        left,
        right: darker(left, 0.08),
        top: lighter(left, 0.45),
    }
}

/// The team colours of Kleurvlak, in the order of
/// [`TEAM_NAMES`](pixelplein_protocol::kleurvlak::TEAM_NAMES).
pub const TEAM_COLOURS: [Color; 4] = [
    Color::srgb(0.96, 0.58, 0.26),
    Color::srgb(0.36, 0.58, 0.92),
    Color::srgb(0.38, 0.76, 0.44),
    Color::srgb(0.66, 0.46, 0.86),
];
