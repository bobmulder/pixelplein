//! The Pixelplein colours, style "Zondagmiddag" (design 2.2): warm cream,
//! pastel floors and walls, deep plum ink and one orange accent. Light comes
//! from the top left. Every base colour has a fixed ladder of shades:
//! [`lighter`] shifts towards warm yellow, [`darker`] towards a deep tone of
//! the colour's own family (never grey or black), and [`outline`] gives the
//! one-pixel coloured rim around every piece. Every shape in the client
//! takes its colour from here.

use bevy::color::{Color, Hsla, Mix, Srgba};
use pixelplein_tekst::Tekst;

/// Warm cream background.
pub const BACKGROUND: Color = Color::srgb(0.984, 0.953, 0.894);

/// Deep plum ink, for text and small details such as eyes.
pub const INK: Color = Color::srgb(0.169, 0.137, 0.251);

/// The one accent colour, used for the hover marker.
pub const ACCENT: Color = Color::srgb(1.0, 0.541, 0.239);

/// Pastel mint floor, top face.
pub const FLOOR: Color = Color::srgb(0.765, 0.902, 0.796);

/// Peach wall, the left (lit) face.
pub const WALL_LEFT: Color = Color::srgb(0.973, 0.788, 0.651);

/// The opening of the door.
pub const DOOR: Color = Color::srgb(0.353, 0.290, 0.471);

/// The avatar's body.
/// Body colours players pick from, by `Appearance::body`.
pub const BODY_COLOURS: [Color; pixelplein_protocol::BODY_COLOURS as usize] = [
    Color::srgb(0.310, 0.561, 0.878),
    Color::srgb(0.933, 0.478, 0.576),
    Color::srgb(0.384, 0.722, 0.408),
    Color::srgb(0.612, 0.482, 0.878),
    Color::srgb(0.961, 0.639, 0.231),
    Color::srgb(0.247, 0.702, 0.722),
    Color::srgb(0.878, 0.314, 0.290),
    Color::srgb(0.969, 0.835, 0.306),
    Color::srgb(0.553, 0.580, 0.639),
    Color::srgb(0.604, 0.416, 0.306),
];
/// Dutch names of the body colours, for the editor.
pub const BODY_NAMES: [Tekst; pixelplein_protocol::BODY_COLOURS as usize] = [
    Tekst::Blauw,
    Tekst::Roze,
    Tekst::Groen,
    Tekst::Paars,
    Tekst::Oranje,
    Tekst::Zeegroen,
    Tekst::Rood,
    Tekst::Geel,
    Tekst::Grijs,
    Tekst::Bruin,
];
/// Skin tones players pick from, by `Appearance::skin`.
pub const SKIN_TONES: [Color; pixelplein_protocol::SKIN_TONES as usize] = [
    Color::srgb(0.988, 0.878, 0.769),
    Color::srgb(0.957, 0.773, 0.612),
    Color::srgb(0.867, 0.635, 0.447),
    Color::srgb(0.706, 0.478, 0.314),
    Color::srgb(0.525, 0.337, 0.212),
    Color::srgb(0.361, 0.227, 0.149),
];
/// The crown.
pub const GOLD: Color = Color::srgb(1.0, 0.788, 0.235);

/// Moves hue `from` (degrees) part of the way towards `to`, the short way
/// round the colour wheel.
fn hue_towards(from: f32, to: f32, amount: f32) -> f32 {
    let d = (to - from + 540.0).rem_euclid(360.0) - 180.0;
    (from + d * amount).rem_euclid(360.0)
}

/// A shade of `color`: mixed `amount` of the way towards a deep tone of its
/// own family (hue nudged towards blue violet, lightness 16%), so shadows
/// stay coloured instead of turning grey.
pub fn darker(color: Color, amount: f32) -> Color {
    let base: Srgba = color.into();
    let hsl: Hsla = base.into();
    let target = Hsla::new(
        hue_towards(hsl.hue, 259.0, 0.35),
        hsl.saturation.clamp(0.25, 0.5),
        0.16,
        base.alpha,
    );
    let target: Srgba = target.into();
    Color::from(base.mix(&target, amount.clamp(0.0, 1.0)))
}

/// A highlight of `color`: lighter, a little warmer and a little less
/// saturated, like afternoon sun.
pub fn lighter(color: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    let base: Srgba = color.into();
    let hsl: Hsla = base.into();
    let light = Hsla::new(
        hue_towards(hsl.hue, 47.0, amount * 0.35),
        hsl.saturation * (1.0 - amount * 0.15),
        hsl.lightness + (0.97 - hsl.lightness) * amount,
        base.alpha,
    );
    Color::from(Srgba::from(light))
}

/// The one-pixel rim around a piece of this colour.
pub fn outline(color: Color) -> Color {
    darker(color, 0.62)
}
/// The player's own name label, and other things that are "yours".
pub const ACCENT_DARK: Color = Color::srgb(0.788, 0.333, 0.122);
/// Panels on screen; the look itself comes from [`crate::uikit`].
pub const PANEL: Color = crate::uikit::CREAM;
/// Text in panels: ink.
pub const PANEL_TEXT: Color = crate::uikit::INK;
/// Hints in panels.
pub const PANEL_HINT: Color = crate::uikit::MUTED;

/// The shadow under an avatar: plum, not grey.
pub const SHADOW: Color = Color::srgba(0.231, 0.184, 0.361, 0.28);

/// The colours of one floor a plek can have, all from its top colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloorColours {
    pub top: Color,
    /// Every other square of the two by two per tile, a touch darker.
    pub checker: Color,
    /// Not drawn in the style "Grote koppen"; kept for older callers.
    pub grid: Color,
    /// Not drawn in the style "Grote koppen"; kept for older callers.
    pub highlight: Color,
    pub side_left: Color,
    pub side_right: Color,
    /// The line along the bottom of the slab.
    pub edge: Color,
}

/// The colours of one kind of wall a plek can have, all from its left face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallColours {
    pub left: Color,
    pub right: Color,
    /// The light cap along the top of the left side.
    pub top: Color,
    /// The cap along the top of the right side, a shade darker.
    pub edge: Color,
    /// The baseboard along the floor, per side.
    pub plinth_left: Color,
    pub plinth_right: Color,
    /// The flat panel on every tile of wall, per side.
    pub seam_left: Color,
    pub seam_right: Color,
}

const ROOM_COLOURS: usize = pixelplein_protocol::ROOM_COLOURS as usize;

/// Top faces of the floors to choose from; the first is the mint of the
/// Plein.
const FLOOR_TOPS: [Color; ROOM_COLOURS] = [
    FLOOR,
    Color::srgb(0.941, 0.867, 0.706),
    Color::srgb(0.851, 0.816, 0.941),
    Color::srgb(0.749, 0.878, 0.961),
    Color::srgb(0.929, 0.749, 0.639),
    Color::srgb(0.725, 0.761, 0.827),
];

/// Names of the floors, in the plek settings.
pub const FLOOR_NAMES: [Tekst; ROOM_COLOURS] = [
    Tekst::Mint,
    Tekst::Zand,
    Tekst::Lavendel,
    Tekst::Hemel,
    Tekst::Klei,
    Tekst::Leisteen,
];

/// Left faces of the walls to choose from; the first is the peach of the
/// Plein.
const WALL_FACES: [Color; ROOM_COLOURS] = [
    WALL_LEFT,
    Color::srgb(0.965, 0.929, 0.839),
    Color::srgb(0.784, 0.867, 0.725),
    Color::srgb(0.847, 0.784, 0.933),
    Color::srgb(0.624, 0.796, 0.855),
    Color::srgb(0.851, 0.518, 0.431),
];

/// Names of the walls, in the plek settings.
pub const WALL_NAMES: [Tekst; ROOM_COLOURS] = [
    Tekst::Perzik,
    Tekst::Room,
    Tekst::Salie,
    Tekst::Lila,
    Tekst::Zee,
    Tekst::Baksteen,
];

/// Floor colour `index`; out of range gives the first.
pub fn floor_colours(index: u8) -> FloorColours {
    let top = FLOOR_TOPS.get(usize::from(index)).copied().unwrap_or(FLOOR);
    FloorColours {
        top,
        checker: darker(top, 0.06),
        grid: darker(top, 0.16),
        highlight: lighter(top, 0.55),
        side_left: crate::blok::shade(top, 0.25),
        side_right: crate::blok::shade(top, 0.42),
        edge: crate::blok::shade(top, 0.65),
    }
}

/// Wall colour `index`; out of range gives the first.
pub fn wall_colours(index: u8) -> WallColours {
    let left = WALL_FACES
        .get(usize::from(index))
        .copied()
        .unwrap_or(WALL_LEFT);
    let shade = crate::blok::shade;
    let right = shade(left, 0.12);
    let top = crate::blok::light(left, 0.35);
    let plinth = shade(left, 0.35);
    WallColours {
        left,
        right,
        top,
        edge: shade(top, 0.12),
        plinth_left: plinth,
        plinth_right: shade(plinth, 0.12),
        seam_left: shade(left, 0.07),
        seam_right: shade(right, 0.07),
    }
}

/// The team colours of Kleurvlak, in the order of
/// [`TEAM_NAMES`](pixelplein_protocol::kleurvlak::TEAM_NAMES).
pub const TEAM_COLOURS: [Color; 4] = [
    Color::srgb(1.0, 0.541, 0.239),
    Color::srgb(0.310, 0.561, 0.878),
    Color::srgb(0.384, 0.722, 0.408),
    Color::srgb(0.612, 0.482, 0.878),
];

/// A colour written as `0xRRGGBB`.
pub fn hex(rgb: u32) -> Color {
    let channel = |shift: u32| ((rgb >> shift) & 0xFF) as u8;
    Color::srgb_u8(channel(16), channel(8), channel(0))
}

/// The colour the whole plek is multiplied by for a sfeerlicht (see
/// `RoomOptions::light`): gewoon, warm, koel, avond and nacht.
pub fn light_tint(light: u8) -> Color {
    match light {
        1 => Color::srgb(1.0, 0.9, 0.74),
        2 => Color::srgb(0.82, 0.92, 1.0),
        3 => Color::srgb(0.9, 0.72, 0.78),
        4 => Color::srgb(0.5, 0.56, 0.8),
        _ => Color::WHITE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lightness(color: Color) -> f32 {
        Hsla::from(Srgba::from(color)).lightness
    }

    #[test]
    fn shades_get_darker_and_highlights_lighter() {
        for base in FLOOR_TOPS.iter().chain(&WALL_FACES).chain(&BODY_COLOURS) {
            let l = lightness(*base);
            assert!(lightness(darker(*base, 0.2)) < l);
            assert!(lightness(darker(*base, 0.4)) < lightness(darker(*base, 0.2)));
            assert!(lightness(outline(*base)) < lightness(darker(*base, 0.4)));
            assert!(lightness(lighter(*base, 0.5)) > l);
        }
    }

    #[test]
    fn shadows_keep_their_colour() {
        // Mint shades stay green-blue instead of going grey.
        let shade = Hsla::from(Srgba::from(darker(FLOOR, 0.4)));
        assert!(shade.saturation > 0.15, "{shade:?}");
        assert!((120.0..220.0).contains(&shade.hue), "{shade:?}");
    }

    #[test]
    fn hue_takes_the_short_way() {
        assert!((hue_towards(350.0, 10.0, 0.5) - 0.0).abs() < 1e-3);
        assert!((hue_towards(10.0, 350.0, 0.5) - 0.0).abs() < 1e-3);
        assert!((hue_towards(100.0, 200.0, 0.25) - 125.0).abs() < 1e-3);
    }
}
