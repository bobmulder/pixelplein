//! Drawing spul (design M7, style "Grote koppen"). Every item in
//! `assets/data/spul.ron` is built in code from boxes with three flat tones
//! and one ink outline ([`crate::blok`]), in the furniture language of the
//! design system: wood or metal, fronts a tone darker, gold knobs. There
//! are no image assets.
//!
//! An item is drawn in one piece, at the depth of its front tile, so it
//! covers whatever stands behind it. Flat items you walk over (a rug, a
//! floor tile) are drawn per tile just above the floor instead, so avatars
//! on them stay in front.

use std::sync::OnceLock;

use bevy::prelude::*;
use pixelplein_protocol::{Catalogue, DICE_ROLLING, ItemDef};
use pixelplein_world::{HALF_STEP_PIXELS, Item, TILE_HEIGHT, TILE_WIDTH, TilePos, footprint};

use crate::blok::{self, Blok, blok};
use crate::iso::{WALL_DEPTH, layer, tile_depth, tile_translation};
use crate::palette;
use crate::room::{self, CurrentRoom, RoomSpul};
use crate::shape::ShapeBuilder;
use crate::spul_ds;

const HALF_W: f32 = (TILE_WIDTH / 2) as f32;
const HALF_H: f32 = (TILE_HEIGHT / 2) as f32;
const STEP: f32 = HALF_STEP_PIXELS as f32;

/// The built-in catalogue, read once.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::builtin)
}

/// A point on or above the floor, in tiles from the centre of an item's
/// first tile and pixels up, as a world offset.
fn point(x: f32, y: f32, up: f32) -> Vec2 {
    Vec2::new((x - y) * HALF_W, -(x + y) * HALF_H + up)
}

/// A piece of an item: a box in item space, `u` along its width and `v`
/// along its length in tiles from its first tile's corner, `h` in pixels.
type Piece = Blok;

/// The pieces of an item, in groups that each get their own outline (the
/// things standing on a piece of furniture are a group of their own).
type Groups = Vec<Vec<Piece>>;

fn b(u: (f32, f32), v: (f32, f32), h: (f32, f32), color: Color) -> Piece {
    blok(u, v, h, color)
}

const WOOD: Color = Color::srgb(0.690, 0.478, 0.314);
const METAL: Color = Color::srgb(0.227, 0.208, 0.314);
const GOLD: Color = Color::srgb(0.878, 0.690, 0.251);
const FABRIC: Color = Color::srgb(0.227, 0.416, 0.690);
const TERRA: Color = Color::srgb(0.847, 0.353, 0.251);
const ORANGE: Color = Color::srgb(0.941, 0.627, 0.188);
const ROSE: Color = Color::srgb(1.0, 0.416, 0.541);
const WHITE: Color = Color::srgb(0.965, 0.949, 0.918);
const LINEN: Color = Color::srgb(1.0, 1.0, 1.0);
const POT: Color = Color::srgb(0.847, 0.353, 0.251);
const LEAF: Color = Color::srgb(0.247, 0.659, 0.353);
const STEM: Color = Color::srgb(0.420, 0.267, 0.188);
const SHADE_ON: Color = Color::srgb(1.0, 0.957, 0.816);
const SHADE_OFF: Color = Color::srgb(0.788, 0.765, 0.722);
const ROOM: Color = Color::srgb(0.965, 0.922, 0.847);
const PLINTH: Color = Color::srgb(0.416, 0.353, 0.478);
const DICE: Color = Color::srgb(0.984, 0.965, 0.925);
const PIP: Color = blok::INK;
const RUG: Color = Color::srgb(0.847, 0.353, 0.251);
const RUG_EDGE: Color = Color::srgb(0.965, 0.922, 0.847);
const TILE: Color = Color::srgb(0.941, 0.867, 0.706);
const PLATE: Color = Color::srgb(0.353, 0.392, 0.533);
const GLOW: Color = Color::srgb(0.498, 0.878, 0.941);
/// De rand van de laadpaal van een bot, in de kleur van de bot.
const BOT_PAD: Color = Color::srgb(0.95, 0.45, 0.62);
/// De bliksem op de laadpaal van een bot.
const BOLT: Color = Color::srgb(1.0, 0.85, 0.25);
const MAT: Color = Color::srgb(0.659, 0.459, 0.310);
const BAND: Color = Color::srgb(0.290, 0.271, 0.376);
const ROLLER: Color = Color::srgb(0.596, 0.576, 0.659);
const ARROW: Color = Color::srgb(1.0, 0.847, 0.290);
const POOL_BLUE: Color = Color::srgb(0.310, 0.561, 0.878);
const POOL_ORANGE: Color = Color::srgb(1.0, 0.541, 0.239);

/// Where the springplank's plank ends, in tiles from the back of the
/// tower, and how high its top is, in pixels.
pub const PLANK_END: f32 = 1.9;
pub const PLANK_TOP: f32 = 78.0;

/// Four legs under a top of `w` by `l` tiles, each `t` thick, `h` high.
fn legs(w: f32, l: f32, inset: f32, t: f32, h: f32, color: Color) -> Vec<Piece> {
    let mut legs = Vec::new();
    for u in [inset, w - inset - t] {
        for v in [inset, l - inset - t] {
            legs.push(b((u, u + t), (v, v + t), (0.0, h), color));
        }
    }
    legs
}

/// Where the pips of a dice showing `number` are, from its centre.
fn pips(number: u8) -> &'static [(f32, f32)] {
    const C: (f32, f32) = (0.0, 0.0);
    const A: (f32, f32) = (-1.0, -1.0);
    const B: (f32, f32) = (1.0, 1.0);
    const D: (f32, f32) = (-1.0, 1.0);
    const E: (f32, f32) = (1.0, -1.0);
    match number {
        1 => &[C],
        2 => &[A, B],
        3 => &[A, C, B],
        4 => &[A, D, E, B],
        5 => &[A, D, C, E, B],
        6 => &[A, D, (-1.0, 0.0), (1.0, 0.0), E, B],
        _ => &[],
    }
}

/// Colours of the generated design system that show whether an item is
/// on: the glow of a lamp, the lights of a jukebox, the screen of an
/// arcade cabinet, the oven window. The tables draw everything on; off
/// swaps these.
fn ds_off_colour(key: &str, rgb: u32) -> u32 {
    const OFF_LIGHT: u32 = 0xC9C3B8;
    const DARK: u32 = 0x4A4560;
    match (key, rgb) {
        ("lantaarn", 0xFFE9A8) | ("bijzettafel", 0xFFF4D0) => OFF_LIGHT,
        ("jukebox", 0xFF6A8A | 0xFFD84A | 0x8ADCF0 | 0x4AC07A) => DARK,
        ("koffiemachine", 0xFFD84A | 0x4AC07A) => DARK,
        ("arcadekast", 0x3A8AE0) | ("platenspeler" | "fornuis", 0xF0A030) => DARK,
        ("openhaard", 0xF0A030 | 0xFFD84A | 0xFFF4D0) => 0x2E2A3A,
        ("magnetron", 0xFFE9A8 | 0x4AC07A) | ("vaatwasser", 0x4AC07A) => DARK,
        ("broodrooster", 0xF0A030) => DARK,
        ("discobal", 0xFF6A8A | 0x8ADCF0 | 0xFFD84A) => 0xD8DCE4,
        ("fotohokje", 0xFFF4D0) => OFF_LIGHT,
        ("lavalamp", 0xB89AF0) => 0x7A5AC0,
        ("lavalamp", 0xFF8A3D) => 0xB06A40,
        ("tent", 0xFFE9A8) => 0x2E2A3A,
        ("barbecue", 0xF0A030) => 0x4A4560,
        ("hometrainer", 0x3A8AE0) => DARK,
        ("nachtkastje", 0xFFF4D0) => OFF_LIGHT,
        ("bureau", 0x5AB0F0) => DARK,
        ("ufo", 0xFFD84A) => 0x9A94A8,
        ("ufo", 0x8ADCF0) => 0x6A8090,
        ("meteoriet", 0xC06AF0) => 0x6A4A80,
        ("campinglamp", 0xFFE9A8) => OFF_LIGHT,
        ("sterrenlantaarn", 0xFFE9A8) => OFF_LIGHT,
        ("sterrenlantaarn", 0xE0B040) => 0xB89A50,
        _ => rgb,
    }
}

/// Whether a block of the design system only shows while the item is on:
/// the jet of the fountain, the flag on a sandcastle, the strip of photos
/// out of a photo booth, the flames of a campfire and of birthday candles,
/// sausages on a barbecue, the bird at its house.
fn ds_only_when_on(key: &str, (u0, _, v0, _, h0, _, rgb): spul_ds::DsPiece) -> bool {
    match key {
        "fontein" | "zandkasteel" => h0 >= 34.0,
        "fotohokje" => u0 >= 0.935,
        "kampvuur" => matches!(rgb, 0xF0A030 | 0xFFD84A | 0xFFF4D0),
        "taart" => rgb == 0xFFC040,
        "barbecue" => rgb == 0xB85A3A,
        "raket" => matches!(rgb, 0xF0A030 | 0xFFD84A),
        "vogelhuisje" => v0 >= 0.7 && h0 >= 54.0,
        _ => false,
    }
}

/// Steam: three small puffs rising from `(u, v)` at height `h`.
fn steam(u: f32, v: f32, h: f32) -> Vec<Piece> {
    const STEAM: Color = Color::srgb(0.965, 0.949, 0.918);
    [(0.0, 0.0, 0.0), (0.06, 0.03, 6.0), (-0.02, 0.06, 12.0)]
        .into_iter()
        .map(|(du, dv, dh)| {
            let (u, v) = (u + du, v + dv);
            b((u, u + 0.08), (v, v + 0.08), (h + dh, h + dh + 4.0), STEAM)
        })
        .collect()
}

/// A colour from a `0xRRGGBB` number.
fn srgb(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::srgb_u8(r, g, b)
}

/// A programme on a television: a sky, a hill and a sun.
fn tv_picture() -> Vec<Piece> {
    let v = (0.49, 0.495);
    vec![
        b((0.31, 1.69), v, (24.0, 43.0), srgb(0x8ADCF0)),
        b((0.31, 1.2), (0.495, 0.5), (24.0, 31.0), srgb(0x4AC07A)),
        b((1.3, 1.5), (0.495, 0.5), (36.0, 40.0), srgb(0xFFD84A)),
    ]
}

/// Fish behind the front glass of an aquarium, swimming to another spot
/// each time they are fed, with flakes floating on top.
fn aquarium_fish(state: u8) -> Vec<Piece> {
    let spots = [
        [(0.4, 36.0), (1.3, 28.0)],
        [(1.1, 38.0), (0.6, 30.0)],
        [(0.8, 33.0), (1.5, 38.0)],
    ];
    let [a, c] = spots[usize::from(state.max(1) - 1) % spots.len()];
    let mut p = vec![
        b(
            (a.0, a.0 + 0.16),
            (0.76, 0.77),
            (a.1, a.1 + 3.0),
            srgb(0xF08A2A),
        ),
        b(
            (c.0, c.0 + 0.12),
            (0.76, 0.77),
            (c.1, c.1 + 2.5),
            srgb(0xFFD84A),
        ),
    ];
    p.extend(
        [(0.5, 0.4), (0.9, 0.6), (1.4, 0.45)]
            .into_iter()
            .map(|(u, v)| b((u, u + 0.05), (v, v + 0.05), (44.0, 44.5), srgb(0xD8A060))),
    );
    p
}

/// A painting on an easel, a new one for each turn: a sea, a flower, a
/// house.
fn painting(state: u8) -> Vec<Piece> {
    let v = (0.645, 0.65);
    match state % 3 {
        1 => vec![
            b((0.2, 0.8), v, (36.0, 48.0), srgb(0x8ED0F5)),
            b((0.2, 0.8), v, (24.0, 34.0), srgb(0x3A8AE0)),
            b((0.55, 0.7), (0.65, 0.655), (40.0, 45.0), srgb(0xFFD84A)),
        ],
        2 => vec![
            b((0.47, 0.53), v, (24.0, 38.0), srgb(0x4AC07A)),
            b((0.38, 0.62), v, (38.0, 46.0), srgb(0xFF6A8A)),
            b((0.46, 0.54), (0.65, 0.655), (40.0, 44.0), srgb(0xFFD84A)),
        ],
        _ => vec![
            b((0.3, 0.7), v, (24.0, 36.0), srgb(0xE8C890)),
            b((0.26, 0.74), v, (36.0, 44.0), srgb(0xC8735A)),
            b((0.44, 0.54), (0.65, 0.655), (24.0, 31.0), srgb(0x7A5232)),
        ],
    }
}

/// A burst of confetti in the air in front of a confetti cannon, a
/// different burst for each shot.
fn confetti(state: u8) -> Vec<Piece> {
    const COLOURS: [u32; 5] = [0xFF6A8A, 0xFFD84A, 0x4AC07A, 0x3A8AE0, 0x8A6AF0];
    let seed = u32::from(state) * 7;
    (0..14u32)
        .map(|i| {
            let k = i * 5 + seed;
            let u = 0.1 + ((k * 37) % 80) as f32 / 100.0;
            let v = 0.55 + ((k * 53) % 45) as f32 / 100.0;
            let h = 46.0 + ((k * 29) % 36) as f32;
            let c = COLOURS[((i + u32::from(state)) % 5) as usize];
            b((u, u + 0.05), (v, v + 0.03), (h, h + 2.0), srgb(c))
        })
        .collect()
}

/// What an item that is on adds on top of its drawing: notes above music,
/// steam above coffee and a pan, water running down the shower door.
fn on_extras(key: &str, state: u8) -> Option<Vec<Piece>> {
    if state == 0 {
        return None;
    }
    let note = |u: f32, h: f32| {
        [
            b((u, u + 0.1), (0.5, 0.6), (h, h + 3.0), palette::ACCENT),
            b(
                (u + 0.07, u + 0.1),
                (0.5, 0.53),
                (h + 3.0, h + 10.0),
                palette::ACCENT,
            ),
        ]
    };
    match key {
        "jukebox" | "platenspeler" => {
            let top = if key == "jukebox" { 64.0 } else { 32.0 };
            let mut p = note(0.22, top + 4.0).to_vec();
            p.extend(note(0.6, top + 9.0));
            Some(p)
        }
        "koffiemachine" => Some(steam(0.45, 0.4, 55.0)),
        "ijskar" => {
            // An ice cream rises out of the open lid.
            let cone = Color::srgb_u8(0xD8, 0xA0, 0x60);
            let scoop = Color::srgb_u8(0xFF, 0x8A, 0xA8);
            Some(vec![
                b((0.62, 0.7), (0.62, 0.7), (34.0, 40.0), cone),
                b((0.58, 0.74), (0.58, 0.74), (40.0, 45.0), scoop),
            ])
        }
        "fornuis" => Some(steam(0.28, 0.28, 37.0)),
        "broodrooster" => Some(steam(0.42, 0.45, 50.0)),
        "vaatwasser" => Some(steam(0.3, 0.7, 30.0)),
        "confettikanon" => Some(confetti(state)),
        "tv-meubel" => Some(tv_picture()),
        "dozen" => {
            // A cat peeks out of the top box.
            const FUR: Color = Color::srgb(0.6, 0.58, 0.66);
            const EYE: Color = Color::srgb(0.29, 0.75, 0.48);
            Some(vec![
                b((0.28, 0.46), (0.32, 0.5), (32.5, 40.0), FUR),
                b((0.28, 0.32), (0.32, 0.36), (40.0, 43.0), FUR),
                b((0.42, 0.46), (0.32, 0.36), (40.0, 43.0), FUR),
                b((0.31, 0.35), (0.5, 0.51), (36.0, 38.0), EYE),
                b((0.39, 0.43), (0.5, 0.51), (36.0, 38.0), EYE),
            ])
        }
        "archiefkast" => {
            // The top drawer pulled out, with files in it.
            Some(vec![
                b((0.24, 0.76), (0.82, 1.0), (31.0, 41.0), srgb(0xA4AEBE)),
                b((0.3, 0.7), (0.86, 0.96), (41.0, 44.0), srgb(0xF6F2EA)),
                b((0.42, 0.58), (1.0, 1.02), (37.0, 39.0), srgb(0xC8D0DC)),
            ])
        }
        "dressoir" => {
            // The middle drawer open, with a folded jumper.
            Some(vec![
                b((0.72, 1.28), (0.82, 1.0), (7.0, 23.0), srgb(0xA6724C)),
                b((0.8, 1.2), (0.86, 0.98), (23.0, 26.0), srgb(0xFF6A8A)),
                b((0.94, 1.06), (1.0, 1.02), (15.0, 17.0), srgb(0xE0B040)),
            ])
        }
        "cactus" => {
            // The cactus flowers.
            Some(vec![
                b((0.42, 0.58), (0.42, 0.58), (48.0, 52.0), srgb(0xFF6A8A)),
                b((0.47, 0.53), (0.47, 0.53), (52.0, 53.0), srgb(0xFFD84A)),
                b((0.26, 0.34), (0.47, 0.55), (40.0, 43.0), srgb(0xFF8AA8)),
            ])
        }
        "bad" => {
            // Foam on the water and the tap running.
            const FOAM: Color = Color::srgb(0.98, 0.98, 1.0);
            const WATER: Color = Color::srgb(0.416, 0.784, 0.910);
            let mut p: Vec<Piece> = [(0.3, 0.3), (0.6, 0.55), (0.9, 0.35), (1.2, 0.6), (1.4, 0.3)]
                .into_iter()
                .map(|(u, v)| b((u, u + 0.2), (v, v + 0.16), (20.0, 23.0), FOAM))
                .collect();
            p.push(b((1.64, 1.68), (0.47, 0.51), (20.0, 28.0), WATER));
            Some(p)
        }
        "wastafel" => {
            const WATER: Color = Color::srgb(0.416, 0.784, 0.910);
            Some(vec![b((0.48, 0.52), (0.26, 0.3), (26.0, 30.0), WATER)])
        }
        "waterkoeler" => {
            // Bubbles rising up the front of the bottle.
            const BUBBLE: Color = Color::srgb(0.95, 0.98, 1.0);
            Some(
                [(0.4, 38.0), (0.55, 44.0), (0.45, 50.0)]
                    .into_iter()
                    .map(|(u, h)| b((u, u + 0.05), (0.67, 0.68), (h, h + 2.0), BUBBLE))
                    .collect(),
            )
        }
        "printer" => {
            // A printed sheet coming out of the front.
            const INKY: Color = Color::srgb(0.3, 0.28, 0.4);
            Some(vec![
                b((0.28, 0.72), (0.86, 1.0), (24.0, 24.5), Color::WHITE),
                b((0.34, 0.6), (0.9, 0.92), (24.5, 24.8), INKY),
                b((0.34, 0.66), (0.94, 0.96), (24.5, 24.8), INKY),
            ])
        }
        "radiator" => {
            // Warm air shimmering above.
            const WARM: Color = Color::srgb(1.0, 0.71, 0.45);
            Some(
                [
                    (0.3, 30.0),
                    (0.7, 34.0),
                    (1.1, 30.0),
                    (1.4, 35.0),
                    (0.5, 38.0),
                    (1.25, 40.0),
                ]
                .into_iter()
                .map(|(u, h)| b((u, u + 0.08), (0.1, 0.14), (h, h + 2.0), WARM))
                .collect(),
            )
        }
        "kerstboom" => {
            // Fairy lights round the branches.
            let lights = [
                (0.12, 0.88, 20.0, 0xFFF4A8),
                (0.86, 0.6, 24.0, 0xFF6A8A),
                (0.24, 0.8, 33.0, 0x8ADCF0),
                (0.78, 0.72, 37.0, 0xFFF4A8),
                (0.3, 0.74, 47.0, 0xFF6A8A),
                (0.68, 0.66, 52.0, 0x8ADCF0),
                (0.42, 0.66, 60.0, 0xFFF4A8),
            ];
            let mut p: Vec<Piece> = lights
                .into_iter()
                .map(|(u, v, h, rgb): (f32, f32, f32, u32)| {
                    b((u, u + 0.05), (v, v + 0.05), (h, h + 2.0), srgb(rgb))
                })
                .collect();
            p.push(b((0.42, 0.58), (0.42, 0.58), (76.0, 78.0), srgb(0xFFF4A8)));
            Some(p)
        }
        "speaker" => {
            let mut p = note(0.2, 52.0).to_vec();
            p.extend(note(0.62, 58.0));
            Some(p)
        }
        "dj-tafel" => {
            let mut p = note(0.4, 34.0).to_vec();
            p.extend(note(1.3, 40.0));
            p.extend(note(0.9, 46.0));
            Some(p)
        }
        "aquarium" => Some(aquarium_fish(state)),
        "schildersezel" => Some(painting(state)),
        "barbecue" => Some(steam(0.45, 0.5, 40.0)),
        "raket" => Some(steam(0.3, 0.55, 0.0)),
        "ufo" => {
            // A beam of light down from the saucer, wider towards the floor.
            const BEAM: Color = Color::srgb(1.0, 0.957, 0.659);
            Some(vec![
                b((0.42, 0.58), (0.42, 0.58), (30.0, 40.0), BEAM),
                b((0.36, 0.64), (0.36, 0.64), (16.0, 22.0), BEAM),
                b((0.3, 0.7), (0.3, 0.7), (3.0, 8.0), BEAM),
            ])
        }
        "sneeuwbol" => {
            // Snow whirling round the little house, in another spot each
            // time it is shaken.
            const FLAKE: Color = Color::srgb(1.0, 1.0, 1.0);
            let spots = [
                [(0.3, 0.76, 26.0), (0.62, 0.76, 15.0), (0.68, 0.5, 28.0)],
                [(0.66, 0.76, 24.0), (0.32, 0.76, 17.0), (0.7, 0.36, 20.0)],
            ];
            Some(
                spots[usize::from(state) % spots.len()]
                    .into_iter()
                    .map(|(u, v, h)| b((u, u + 0.04), (v, v + 0.01), (h, h + 2.0), FLAKE))
                    .collect(),
            )
        }
        "pleinbeker" => {
            // Glints round the cup.
            const GLINT: Color = Color::srgb(1.0, 0.973, 0.816);
            Some(
                [(0.22, 0.5, 42.0), (0.72, 0.4, 36.0), (0.5, 0.74, 44.0)]
                    .into_iter()
                    .map(|(u, v, h)| b((u, u + 0.05), (v, v + 0.05), (h, h + 3.0), GLINT))
                    .collect(),
            )
        }
        "meteoriet" => {
            // Sparkles round the glowing crystals.
            const SPARK: Color = Color::srgb(0.937, 0.784, 1.0);
            Some(
                [
                    (0.2, 0.5, 30.0),
                    (0.7, 0.3, 36.0),
                    (0.5, 0.8, 26.0),
                    (0.4, 0.2, 40.0),
                ]
                .into_iter()
                .map(|(u, v, h)| b((u, u + 0.04), (v, v + 0.04), (h, h + 2.0), SPARK))
                .collect(),
            )
        }
        "sproeier" => {
            // Drops of water flung round in a ring.
            const WATER: Color = Color::srgb(0.416, 0.784, 0.910);
            Some(
                [
                    (0.1, 0.5, 14.0),
                    (0.2, 0.2, 20.0),
                    (0.5, 0.08, 24.0),
                    (0.8, 0.2, 20.0),
                    (0.9, 0.5, 14.0),
                    (0.8, 0.8, 18.0),
                    (0.5, 0.9, 22.0),
                    (0.2, 0.8, 18.0),
                ]
                .into_iter()
                .map(|(u, v, h)| b((u, u + 0.05), (v, v + 0.05), (h, h + 3.0), WATER))
                .collect(),
            )
        }
        "vogelhuisje" => {
            // The bird sings.
            Some(vec![
                b((0.6, 0.66), (0.8, 0.86), (66.0, 68.0), palette::ACCENT),
                b((0.64, 0.66), (0.8, 0.82), (68.0, 74.0), palette::ACCENT),
            ])
        }
        "pinata" if state == 3 => {
            // It burst: sweets all over the floor.
            let sweets = [
                (0.2, 0.7, 0xFF6A8A),
                (0.5, 0.8, 0xFFD84A),
                (0.7, 0.62, 0x4AC07A),
                (0.35, 0.55, 0x8A6AF0),
                (0.8, 0.82, 0x3A8AE0),
            ];
            Some(
                sweets
                    .into_iter()
                    .map(|(u, v, rgb): (f32, f32, u32)| {
                        b((u, u + 0.08), (v, v + 0.06), (0.0, 2.5), srgb(rgb))
                    })
                    .collect(),
            )
        }
        "kampvuur" => {
            // Sparks above the flames, and a wisp of smoke.
            const SPARK: Color = Color::srgb(1.0, 0.847, 0.290);
            let mut p = steam(0.46, 0.5, 46.0);
            p.extend(
                [(0.36, 0.42, 38.0), (0.6, 0.5, 42.0), (0.5, 0.62, 36.0)]
                    .into_iter()
                    .map(|(u, v, h)| b((u, u + 0.04), (v, v + 0.04), (h, h + 2.0), SPARK)),
            );
            Some(p)
        }
        "discobal" => {
            // Coloured spots of light on the floor around the ball.
            let spots = [
                (0.08, 0.2, 0xFF6A8A),
                (0.7, 0.12, 0x8ADCF0),
                (0.82, 0.62, 0xFFD84A),
                (0.15, 0.78, 0x8ADCF0),
                (0.5, 0.86, 0xFF6A8A),
                (0.62, 0.36, 0xFFD84A),
            ];
            Some(
                spots
                    .into_iter()
                    .map(|(u, v, rgb): (f32, f32, u32)| {
                        let [_, r, g, bl] = rgb.to_be_bytes();
                        b(
                            (u, u + 0.08),
                            (v, v + 0.08),
                            (0.2, 0.6),
                            Color::srgb_u8(r, g, bl),
                        )
                    })
                    .collect(),
            )
        }
        "douche" => {
            const WATER: Color = Color::srgb(0.416, 0.784, 0.910);
            Some(
                [(0.3, 54.0), (0.5, 46.0), (0.7, 50.0)]
                    .into_iter()
                    .map(|(u, h)| b((u, u + 0.04), (0.95, 0.96), (h - 30.0, h), WATER))
                    .collect(),
            )
        }
        _ => None,
    }
}

/// A box from the generated tables of the design system, for an item of
/// kind `key` showing `state`.
/// Colours of the balls in a ball pit, in the order the stijlgids uses.
const BALLS: [u32; 5] = [0xFF6A8A, 0xFFD84A, 0x4AC07A, 0x3A8AE0, 0x8A6AF0];

/// A block of the design system as spul in `state` shows it, from group
/// `group`: the seat of a swing swung forward, a seesaw tipped the other
/// way, the balls of a ball pit stirred, the mat of a trampoline bouncing.
fn ds_move(key: &str, state: u8, group: usize, p: spul_ds::DsPiece) -> spul_ds::DsPiece {
    let (u0, u1, v0, v1, h0, h1, rgb) = p;
    match (key, state, group) {
        (_, 0, _) => p,
        ("schommel", _, 1) => {
            let (dv, dh) = (0.3, 6.0);
            let top = if h1 >= 70.0 { h1 } else { h1 + dh };
            (u0, u1, v0 + dv, v1 + dv, h0 + dh, top, rgb)
        }
        // The seesaw is the same both ways round: mirror it along its width.
        ("wip", _, _) => (2.0 - u1, 2.0 - u0, v0, v1, h0, h1, rgb),
        ("ballenbak", _, 1) => {
            let i = BALLS.iter().position(|&c| c == rgb).unwrap_or(0);
            (
                u0,
                u1,
                v0,
                v1,
                h0,
                h1,
                BALLS[(i + usize::from(state)) % BALLS.len()],
            )
        }
        // Balls flying: through the hoop, into the goal, over the net.
        ("basketbalpaal" | "voetbaldoel" | "pingpongtafel", _, _) => {
            let Some((du, dv, dh)) = ball_shift(key, state, group) else {
                return p;
            };
            (u0 + du, u1 + du, v0 + dv, v1 + dv, h0 + dh, h1 + dh, rgb)
        }
        // A rocket lifting off on its flames.
        ("raket", _, 1 | 2) => (u0, u1, v0, v1, h0 + 16.0, h1 + 16.0, rgb),
        // A telescope turned to another bit of sky.
        ("telescoop", _, 1) => {
            let (du, dv) = match state {
                1 => (-0.05, 0.0),
                2 => (0.05, 0.0),
                _ => (0.0, -0.05),
            };
            (u0 + du, u1 + du, v0 + dv, v1 + dv, h0, h1, rgb)
        }
        // A robot raising its left arm, its right, then both.
        ("robot", _, 1) => {
            let left = u0 < 0.5;
            let up = match state {
                1 => left,
                2 => !left,
                _ => true,
            };
            let dh = if up { 16.0 } else { 0.0 };
            (u0, u1, v0, v1, h0 + dh, h1 + dh, rgb)
        }
        // A polar bear waving with its paw up.
        ("ijsbeer", _, 1) => (u0, u1, v0, v1, h0 + 14.0, h1 + 14.0, rgb),
        // A punching bag swinging after a punch.
        ("boksbal", _, 1) => {
            let du = if state % 2 == 1 { 0.1 } else { -0.07 };
            (u0 + du, u1 + du, v0, v1, h0, h1, rgb)
        }
        // The pedals of an exercise bike round the other way.
        ("hometrainer", s, 1) if s % 2 == 1 => {
            let dh = if h0 < 12.0 { 6.0 } else { -6.0 };
            (u0, u1, v0, v1, h0 + dh, h1 + dh, rgb)
        }
        // A globe turned: the land on its sides moves round.
        ("wereldbol", _, _) if rgb == 0x4AC07A => {
            let d = [0.0, 0.12, -0.1, 0.06][usize::from(state % 4)];
            if v0 >= 0.7 {
                (u0 + d, u1 + d, v0, v1, h0, h1, rgb)
            } else if u0 >= 0.7 {
                (u0, u1, v0 - d, v1 - d, h0, h1, rgb)
            } else {
                (u0 - d, u1 - d, v0 + d, v1 + d, h0, h1, rgb)
            }
        }
        // Fish swimming round the pond.
        ("vijver", _, 1) => {
            let turn = f32::from(state) * 0.35;
            let (du, dv) = ((turn * 1.7).sin() * 0.25, (turn * 2.3).cos() * 0.2);
            (u0 + du, u1 + du, v0 + dv, v1 + dv, h0, h1, rgb)
        }
        // A garden gnome waving: the arm up, then up and out.
        ("tuinkabouter", _, 1) => {
            let (du, dh) = if state % 2 == 1 {
                (0.0, 12.0)
            } else {
                (0.05, 14.0)
            };
            (u0 + du, u1 + du, v0, v1, h0 + dh, h1 + dh, rgb)
        }
        // Balloons bobbing in a draught, a pinata swinging after a hit.
        ("ballonnen", _, 1) => {
            let (du, dh) = if state % 2 == 1 {
                (0.05, 5.0)
            } else {
                (-0.04, 2.0)
            };
            (u0 + du, u1 + du, v0, v1, h0 + dh, h1 + dh, rgb)
        }
        ("pinata", 1 | 2, 1) => {
            let du = if state == 1 { -0.08 } else { 0.08 };
            (u0 + du, u1 + du, v0, v1, h0, h1, rgb)
        }
        // A bouncy castle: the floor bounces down and up.
        ("springkussen", _, 1) => {
            let dh = if state % 2 == 1 { -3.0 } else { 2.0 };
            (u0, u1, v0, v1, h0 + dh, h1 + dh, rgb)
        }
        // The pendulum of a grandfather clock, swung one way, then the other.
        ("staandeklok", _, 1) => {
            let du = if state % 2 == 1 { -0.07 } else { 0.07 };
            (u0 + du, u1 + du, v0, v1, h0, h1, rgb)
        }
        ("trampoline", _, _) if h0 >= 12.0 => {
            let dh = if state % 2 == 1 { -4.0 } else { 3.0 };
            (u0, u1, v0, v1, h0 + dh, h1 + dh, rgb)
        }
        _ => p,
    }
}

/// Where the ball of a basketball hoop, a goal or a ping-pong table has
/// gone after a shot, from where the drawing has it.
fn ball_shift(key: &str, state: u8, group: usize) -> Option<(f32, f32, f32)> {
    match (key, state, group) {
        // In the air above the ring, dropping through the net, bounced away.
        ("basketbalpaal", 1, 1) => Some((-0.26, -0.02, 88.0)),
        ("basketbalpaal", 2, 1) => Some((-0.26, -0.02, 70.0)),
        ("basketbalpaal", 3, 1) => Some((-0.5, 0.0, 0.0)),
        // In the back of the net, then on the spot again a little aside.
        ("voetbaldoel", 1, 1) => Some((0.3, -0.7, 0.0)),
        ("voetbaldoel", 2, 1) => Some((-0.4, 0.0, 0.0)),
        // Over the net, at the far end, back again.
        ("pingpongtafel", 1, 2) => Some((0.3, 0.1, 6.0)),
        ("pingpongtafel", 2, 2) => Some((0.9, 0.2, -4.0)),
        ("pingpongtafel", 3, 2) => Some((-0.4, -0.2, -2.0)),
        _ => None,
    }
}

/// How far a block of the design system rises while the item is on: the
/// hat of a snowman raised to greet, the lid of a present lifted off, the
/// toast popped up, the lid of a pedal bin held open, the wax of a lava
/// lamp floating up, the lid of a cool box.
fn ds_lift(key: &str, h0: f32) -> f32 {
    match key {
        "sneeuwpop" if h0 >= 50.0 => 8.0,
        "cadeautjes" if h0 >= 26.0 => 10.0,
        "broodrooster" if (33.0..35.0).contains(&h0) => 7.0,
        "pedaalemmer" if h0 >= 24.0 => 7.0,
        "lavalamp" if (10.0..21.0).contains(&h0) => 8.0,
        "prullenbak" if h0 >= 16.0 => 6.0,
        "koelbox" if h0 >= 18.0 => 10.0,
        _ => 0.0,
    }
}

fn ds_piece(key: &str, state: u8, (u0, u1, v0, v1, h0, h1, rgb): spul_ds::DsPiece) -> Piece {
    let toggles = catalogue()
        .get(key)
        .is_some_and(|def| def.interaction.switches());
    let rgb = if toggles && state == 0 {
        ds_off_colour(key, rgb)
    } else {
        rgb
    };
    let channel = |shift: u32| ((rgb >> shift) & 0xFF) as u8;
    let lift = if state != 0 { ds_lift(key, h0) } else { 0.0 };
    b(
        (u0, u1),
        (v0, v1),
        (h0 + lift, h1 + lift),
        Color::srgb_u8(channel(16), channel(8), channel(0)),
    )
}

/// Hues, in degrees, of the other colours spul comes in: colour 1 is
/// pink, 2 green, 3 yellow, 4 purple, 5 red, 6 blue, 7 sea green and
/// 8 orange. Most spul comes in the first four; the afscheidingen in all.
pub const COLOUR_HUES: [f32; 8] = [330.0, 135.0, 48.0, 268.0, 2.0, 214.0, 172.0, 24.0];

/// The swatch for colour `n` in the Markt; colour 0 is the item's own.
pub fn colour_swatch(n: u8) -> Color {
    match COLOUR_HUES.get(usize::from(n).wrapping_sub(1)) {
        Some(&hue) => Color::hsl(hue, 0.62, 0.6),
        None => WOOD,
    }
}

/// Whether a colour has a hue worth changing: not grey, black or white.
fn has_hue(hsl: Hsla) -> bool {
    hsl.saturation >= 0.3 && (0.12..=0.92).contains(&hsl.lightness)
}

/// How far apart two hues are, in degrees.
fn hue_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The hue that colour `n` gives a thing whose main hue is `accent`: the
/// colour's own hue, unless that is too much like the accent already.
fn target_hue(accent: f32, n: u8) -> Option<f32> {
    let hue = *COLOUR_HUES.get(usize::from(n).checked_sub(1)?)?;
    Some(if hue_distance(hue, accent) < 40.0 {
        (hue + 180.0).rem_euclid(360.0)
    } else {
        hue
    })
}

/// `color` with hues near `accent` turned towards `target`.
fn shift_hue(color: Color, accent: f32, target: f32) -> Color {
    let hsl = Hsla::from(color);
    if !has_hue(hsl) || hue_distance(hsl.hue, accent) > 25.0 {
        return color;
    }
    let hue = (target + hsl.hue - accent).rem_euclid(360.0);
    Color::from(Hsla::new(
        hue,
        hsl.saturation.max(0.45),
        hsl.lightness,
        hsl.alpha,
    ))
}

/// One colour, such as that of a rug, in colour `n`.
fn tint(color: Color, n: u8) -> Color {
    let accent = Hsla::from(color).hue;
    target_hue(accent, n).map_or(color, |target| shift_hue(color, accent, target))
}

/// The main hue of a drawing: the hue that covers the most, among the
/// colours that have one.
fn accent_hue(groups: &Groups) -> Option<f32> {
    let mut bins = [0.0f32; 12];
    let mut best: Vec<(f32, f32)> = Vec::new();
    for p in groups.iter().flatten() {
        let hsl = Hsla::from(p.color);
        if !has_hue(hsl) {
            continue;
        }
        let size = (p.x.1 - p.x.0) * (p.y.1 - p.y.0) * (p.h.1 - p.h.0).max(1.0);
        bins[(hsl.hue / 30.0) as usize % 12] += size;
        best.push((hsl.hue, size));
    }
    let (bin, _) = bins
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .filter(|(_, size)| **size > 0.0)?;
    best.into_iter()
        .filter(|(hue, _)| (hue / 30.0) as usize % 12 == bin)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(hue, _)| hue)
}

/// The pieces of `def` showing `state`, in its colour.
fn def_pieces(def: &ItemDef, state: u8) -> Groups {
    let mut groups = pieces(def.base(), state);
    let colour = def.colour();
    if let Some((accent, target)) =
        accent_hue(&groups).and_then(|a| Some((a, target_hue(a, colour)?)))
    {
        for p in groups.iter_mut().flatten() {
            p.color = shift_hue(p.color, accent, target);
        }
    }
    groups
}

/// The rim of a bath, a little above the water all round: whoever lies in
/// the bath lies behind its near side (see [`near_side`]), in the water.
fn bath_rim() -> Vec<Piece> {
    let white = srgb(0xF4F2EE);
    let h = (17.0, 22.0);
    vec![
        b((0.06, 1.94), (0.1, 0.18), h, white),
        b((0.06, 0.14), (0.1, 0.88), h, white),
        b((1.86, 1.94), (0.1, 0.88), h, white),
        b((0.06, 1.94), (0.8, 0.88), h, white),
    ]
}

/// A one-way gate facing `+v`: you go through from small `v` to large.
/// Two posts with a lamp on top, a plate with an arrow on the floor, and
/// arms that stand across the way (state 0) or swing open while someone
/// goes through (1).
fn draaihekje(state: u8) -> Groups {
    const POST: Color = Color::srgb(0.231, 0.494, 0.808);
    const GO: Color = Color::srgb(0.369, 0.851, 0.420);
    const FLOOR: Color = Color::srgb(0.420, 0.435, 0.502);
    let steel = blok::light(METAL, 0.45);
    let mut p = vec![
        b((0.06, 0.94), (0.06, 0.94), (0.0, 1.0), FLOOR),
        // The arrow on the plate, pointing the way through.
        b((0.44, 0.56), (0.18, 0.6), (1.0, 1.5), GO),
        b((0.3, 0.7), (0.6, 0.68), (1.0, 1.5), GO),
        b((0.36, 0.64), (0.68, 0.76), (1.0, 1.5), GO),
        b((0.44, 0.56), (0.76, 0.84), (1.0, 1.5), GO),
    ];
    for u in [0.04, 0.8] {
        p.push(b((u, u + 0.16), (0.32, 0.68), (1.0, 36.0), POST));
        p.push(b(
            (u - 0.02, u + 0.18),
            (0.3, 0.7),
            (36.0, 39.0),
            blok::light(POST, 0.3),
        ));
        // The lamp is green on the side you come from, red ahead.
        p.push(b((u + 0.04, u + 0.12), (0.34, 0.42), (39.0, 41.0), GO));
        p.push(b((u + 0.04, u + 0.12), (0.58, 0.66), (39.0, 41.0), ROSE));
        // A rail along the post, a hand to hold on to.
        p.push(b((u + 0.06, u + 0.1), (0.12, 0.88), (24.0, 26.0), steel));
    }
    let arms = if state == 0 {
        // Across the way, at the hips.
        vec![
            b((0.2, 0.8), (0.47, 0.53), (20.0, 23.0), steel),
            b((0.2, 0.62), (0.47, 0.53), (12.0, 15.0), steel),
        ]
    } else {
        // Swung ahead, along the posts.
        vec![
            b((0.2, 0.26), (0.5, 0.94), (20.0, 23.0), steel),
            b((0.74, 0.8), (0.5, 0.94), (20.0, 23.0), steel),
        ]
    };
    vec![p, arms]
}

/// Teleporters you step into: a glass booth, a door in a frame and a
/// wardrobe. Open towards `+v`, where you walk in; a glow on the floor
/// shows where you stand to travel.
fn teleporter(key: &str) -> Groups {
    const BEAM: Color = Color::srgb(0.596, 0.910, 0.973);
    let floor = vec![
        b((0.08, 0.92), (0.08, 0.92), (0.0, 1.0), PLATE),
        b((0.24, 0.76), (0.24, 0.76), (1.0, 1.5), BEAM),
    ];
    match key {
        "teleportcabine" => {
            // A round booth: a back wall, glass sides, a domed roof with a
            // light, and rings of light round the floor.
            let c = Color::srgb(0.475, 0.345, 0.851);
            let glass = Color::srgb(0.808, 0.937, 0.965);
            let mut p = floor;
            p.push(b((0.06, 0.94), (0.04, 0.14), (0.0, 74.0), c));
            for u in [0.04, 0.86] {
                p.push(b((u, u + 0.1), (0.14, 0.9), (0.0, 4.0), c));
                p.push(b((u + 0.02, u + 0.08), (0.14, 0.86), (4.0, 70.0), glass));
                p.push(b((u, u + 0.1), (0.86, 0.94), (0.0, 74.0), c));
            }
            p.push(b(
                (0.02, 0.98),
                (0.02, 0.98),
                (74.0, 80.0),
                blok::light(c, 0.2),
            ));
            p.push(b((0.18, 0.82), (0.18, 0.82), (80.0, 84.0), c));
            p.push(b((0.4, 0.6), (0.4, 0.6), (84.0, 88.0), BEAM));
            for h in [20.0, 44.0] {
                p.push(b((0.14, 0.86), (0.14, 0.18), (h, h + 3.0), BEAM));
            }
            vec![p]
        }
        "teleportdeur" => {
            // A door in a frame at the back of the tile, standing open,
            // with light shining through.
            let c = Color::srgb(0.851, 0.353, 0.251);
            let frame = blok::light(WOOD, 0.1);
            let mut p = floor;
            p.push(b((0.08, 0.92), (0.04, 0.12), (0.0, 4.0), frame));
            p.push(b((0.08, 0.18), (0.04, 0.14), (4.0, 78.0), frame));
            p.push(b((0.82, 0.92), (0.04, 0.14), (4.0, 78.0), frame));
            p.push(b((0.08, 0.92), (0.04, 0.14), (78.0, 84.0), frame));
            p.push(b((0.18, 0.82), (0.07, 0.1), (4.0, 78.0), BEAM));
            // The door, swung open towards +v on its hinge at the left.
            p.push(b((0.12, 0.18), (0.14, 0.76), (6.0, 76.0), c));
            p.push(b((0.11, 0.12), (0.6, 0.68), (36.0, 40.0), GOLD));
            for h in [12.0, 44.0] {
                p.push(b(
                    (0.115, 0.12),
                    (0.22, 0.68),
                    (h, h + 22.0),
                    blok::shade(c, 0.12),
                ));
            }
            vec![p]
        }
        _ => {
            // A tall wardrobe with both doors open and a light inside.
            let c = Color::srgb(0.290, 0.627, 0.475);
            let mut p = floor;
            p.push(b((0.06, 0.94), (0.04, 0.14), (0.0, 80.0), c));
            p.push(b((0.12, 0.88), (0.14, 0.16), (6.0, 74.0), BEAM));
            for u in [0.06, 0.88] {
                p.push(b((u, u + 0.06), (0.14, 0.86), (0.0, 80.0), c));
            }
            p.push(b(
                (0.04, 0.96),
                (0.02, 0.88),
                (80.0, 86.0),
                blok::light(c, 0.2),
            ));
            // The doors, open wide on either side.
            for u in [0.0, 0.94] {
                p.push(b(
                    (u, u + 0.06),
                    (0.86, 1.0),
                    (4.0, 78.0),
                    blok::shade(c, 0.1),
                ));
            }
            p.push(b((0.12, 0.88), (0.48, 0.5), (66.0, 68.0), METAL));
            vec![p]
        }
    }
}

/// A record in its sleeve, lying flat: each record has its own sleeve
/// colour and label, so they look different on a jukebox.
fn plaat(key: &str) -> Groups {
    const SLEEVES: [u32; 8] = [
        0xFFB84A, 0x7A4AE0, 0x4A8AE0, 0xE04A6A, 0xF0D27A, 0x2A6A5A, 0xE07A2A, 0x1A1A3A,
    ];
    let n = crate::geluid::plaat_number(key).map_or(0, usize::from);
    let rgb = SLEEVES[n % SLEEVES.len()];
    let channel = |shift: u32| ((rgb >> shift) & 0xFF) as u8;
    let sleeve = Color::srgb_u8(channel(16), channel(8), channel(0));
    let vinyl = Color::srgb(0.11, 0.1, 0.16);
    vec![vec![
        b((0.18, 0.82), (0.18, 0.82), (0.0, 2.0), sleeve),
        b((0.3, 0.9), (0.1, 0.7), (2.0, 3.0), vinyl),
        b(
            (0.5, 0.7),
            (0.3, 0.5),
            (3.0, 3.5),
            blok::light(sleeve, 0.35),
        ),
    ]]
}

/// The colour of the afscheidingen: a soft sage green, a hue far from
/// all of [`COLOUR_HUES`], so every one of the eight other colours shows.
const SAGE: Color = Color::hsl(96.0, 0.36, 0.62);

/// Zuilen, balustrades, muurtjes, an afzetkoord and a sokkel: spul to
/// part a plek with, all in [`SAGE`] with a lighter top and darker foot.
fn afscheiding(key: &str) -> Groups {
    let (c, top, foot) = (SAGE, blok::light(SAGE, 0.3), blok::shade(SAGE, 0.2));
    match key {
        "zuil" => {
            // A foot of two steps, a round-ish shaft with grooves, and a
            // wide capital with a ring under it.
            let mut p = vec![
                b((0.08, 0.92), (0.08, 0.92), (0.0, 5.0), foot),
                b((0.16, 0.84), (0.16, 0.84), (5.0, 9.0), c),
                b((0.24, 0.76), (0.24, 0.76), (9.0, 82.0), c),
            ];
            for u in [0.34, 0.5, 0.66] {
                p.push(b((u - 0.02, u + 0.02), (0.755, 0.765), (12.0, 78.0), foot));
                p.push(b((0.755, 0.765), (u - 0.02, u + 0.02), (12.0, 78.0), foot));
            }
            p.push(b((0.2, 0.8), (0.2, 0.8), (82.0, 86.0), GOLD));
            p.push(b((0.12, 0.88), (0.12, 0.88), (86.0, 92.0), c));
            p.push(b((0.06, 0.94), (0.06, 0.94), (92.0, 96.0), top));
            vec![p]
        }
        "balustrade" => {
            // A low rail on a plinth, held up by bulging spindles.
            let mut p = vec![
                b((0.02, 1.98), (0.3, 0.7), (0.0, 5.0), foot),
                b((0.02, 1.98), (0.28, 0.72), (21.0, 24.0), c),
                b((0.0, 2.0), (0.26, 0.74), (24.0, 27.0), top),
            ];
            for i in 0..5 {
                let u = 0.2 + i as f32 * 0.4;
                p.push(b((u - 0.05, u + 0.05), (0.45, 0.55), (5.0, 8.0), c));
                p.push(b((u - 0.1, u + 0.1), (0.4, 0.6), (8.0, 15.0), c));
                p.push(b((u - 0.05, u + 0.05), (0.45, 0.55), (15.0, 21.0), c));
            }
            vec![p]
        }
        "muurtje" => vec![vec![
            // A block to stack into walls, with a rim round the top.
            b((0.02, 0.98), (0.02, 0.98), (0.0, 3.0), foot),
            b((0.04, 0.96), (0.04, 0.96), (3.0, 28.0), c),
            b((0.0, 1.0), (0.0, 1.0), (28.0, 32.0), top),
        ]],
        "afzetkoord" => {
            // Two posts on round feet with a thick rope sagging between.
            let rope = Color::srgb(0.835, 0.231, 0.290);
            let mut p = Vec::new();
            for u in [0.3, 1.7] {
                p.push(b((u - 0.18, u + 0.18), (0.32, 0.68), (0.0, 3.0), foot));
                p.push(b((u - 0.05, u + 0.05), (0.45, 0.55), (3.0, 34.0), c));
                p.push(b((u - 0.08, u + 0.08), (0.42, 0.58), (34.0, 38.0), GOLD));
            }
            for (i, h) in [30.0, 27.0, 25.0, 24.0, 25.0, 27.0, 30.0]
                .into_iter()
                .enumerate()
            {
                let u = 0.35 + i as f32 * 0.19;
                p.push(b((u, u + 0.2), (0.47, 0.53), (h, h + 3.0), rope));
            }
            vec![p]
        }
        _ => vec![vec![
            // A sokkel: a pedestal to put spul on, with a foot and a lid.
            b((0.06, 0.94), (0.06, 0.94), (0.0, 4.0), foot),
            b((0.14, 0.86), (0.14, 0.86), (4.0, 44.0), c),
            b((0.14, 0.86), (0.855, 0.865), (16.0, 32.0), top),
            b((0.08, 0.92), (0.08, 0.92), (44.0, 48.0), top),
        ]],
    }
}

/// Een trofee: een gouden beker met twee oren op een houten voet met een
/// naambordje, waar het opschrift op komt.
fn trofee() -> Groups {
    let goud = GOLD;
    let licht = blok::light(GOLD, 0.35);
    let voet = Color::srgb(0.35, 0.22, 0.16);
    vec![
        vec![
            b((0.24, 0.76), (0.24, 0.76), (0.0, 12.0), voet),
            b((0.34, 0.66), (0.755, 0.765), (3.0, 9.0), licht),
        ],
        vec![
            b((0.36, 0.64), (0.36, 0.64), (12.0, 15.0), goud),
            b((0.46, 0.54), (0.46, 0.54), (15.0, 22.0), goud),
            b((0.38, 0.62), (0.38, 0.62), (22.0, 25.0), goud),
            b((0.32, 0.68), (0.32, 0.68), (25.0, 38.0), goud),
            b(
                (0.34, 0.66),
                (0.34, 0.66),
                (38.0, 39.0),
                blok::shade(GOLD, 0.3),
            ),
            b((0.24, 0.32), (0.46, 0.54), (28.0, 36.0), goud),
            b((0.68, 0.76), (0.46, 0.54), (28.0, 36.0), goud),
            b((0.38, 0.44), (0.675, 0.685), (29.0, 35.0), licht),
        ],
    ]
}

/// Een voetbal: wit met zwarte vlakjes. Rolt hij (de stand wisselt elke
/// tegel), dan zitten de vlakjes ergens anders.
fn voetbal(state: u8) -> Groups {
    let zwart = blok::INK;
    // Rond: lagen die naar boven en onder smaller worden.
    let mut p: Vec<Piece> = [
        (0.43, 0.0, 2.0),
        (0.37, 2.0, 5.0),
        (0.34, 5.0, 12.0),
        (0.37, 12.0, 15.0),
        (0.43, 15.0, 17.0),
    ]
    .into_iter()
    .map(|(lo, h0, h1)| b((lo, 1.0 - lo), (lo, 1.0 - lo), (h0, h1), WHITE))
    .collect();
    let (voor, zij) = (0.66, 0.66);
    type Vlak = ((f32, f32), (f32, f32), (f32, f32));
    let vlakjes: [Vlak; 4] = if state == 0 {
        [
            // Midden op de voorkant, op de zijkant, bovenop en onderaan.
            ((0.44, 0.56), (voor, voor + 0.01), (6.0, 11.0)),
            ((zij, zij + 0.01), (0.36, 0.46), (8.0, 13.0)),
            ((0.45, 0.55), (0.45, 0.55), (17.0, 17.5)),
            ((zij, zij + 0.01), (0.56, 0.64), (2.0, 5.0)),
        ]
    } else {
        [
            ((0.36, 0.46), (voor, voor + 0.01), (9.0, 14.0)),
            ((zij, zij + 0.01), (0.5, 0.62), (5.0, 10.0)),
            ((0.52, 0.57), (0.4, 0.5), (17.0, 17.5)),
            ((0.54, 0.64), (voor, voor + 0.01), (2.0, 5.0)),
        ]
    };
    for (u, v, h) in vlakjes {
        p.push(b(u, v, h, zwart));
    }
    vec![p]
}

/// The pieces of an item showing `state`, facing `+v` (rotation 0).
fn pieces(key: &str, state: u8) -> Groups {
    let w = WOOD;
    match key {
        "draaihekje" => draaihekje(state),
        "voetbal" => voetbal(state),
        "trofee" => trofee(),
        k if k.starts_with("plaat-") => plaat(k),
        "teleportcabine" | "teleportdeur" | "teleportkast" => teleporter(key),
        "zuil" | "balustrade" | "muurtje" | "afzetkoord" | "sokkel" => afscheiding(key),
        "kleedhokje" => {
            // Three striped walls, a little bench, a roof and a curtain
            // drawn half open (design/stijl/zwembad.py).
            let (c, curtain) = (Color::srgb(1.0, 0.788, 0.235), POOL_BLUE);
            let mut p = vec![
                b((0.04, 0.96), (0.04, 0.12), (0.0, 66.0), c),
                b((0.04, 0.12), (0.12, 0.96), (0.0, 66.0), c),
                b((0.88, 0.96), (0.12, 0.96), (0.0, 66.0), c),
                b((0.14, 0.3), (0.14, 0.22), (22.0, 24.0), w),
            ];
            for h in [14.0, 32.0, 50.0] {
                p.push(b((0.88, 0.96), (0.12, 0.96), (h, h + 6.0), WHITE));
                p.push(b((0.04, 0.12), (0.12, 0.96), (h, h + 6.0), WHITE));
            }
            p.push(b((0.0, 1.0), (0.0, 1.0), (66.0, 70.0), blok::light(c, 0.2)));
            p.push(b((0.2, 0.8), (0.2, 0.8), (70.0, 73.0), WHITE));
            let mut front = vec![b((0.12, 0.88), (0.9, 0.93), (60.0, 62.0), METAL)];
            for (i, u) in [0.12, 0.24, 0.36].into_iter().enumerate() {
                let fold = if i % 2 == 0 {
                    curtain
                } else {
                    blok::light(curtain, 0.25)
                };
                front.push(b((u, u + 0.12), (0.88, 0.94), (6.0, 60.0), fold));
            }
            vec![p, front]
        }
        "springplank" => {
            // A tower with a ladder at the back and a plank that reaches
            // out over the water, over the item's second tile.
            let (m, steel) = (WHITE, Color::srgb(0.725, 0.761, 0.827));
            let mut p = Vec::new();
            for u in [0.1, 0.78] {
                p.push(b((u, u + 0.1), (0.02, 0.12), (0.0, 74.0), m));
                p.push(b((u, u + 0.1), (0.8, 0.9), (0.0, 70.0), m));
            }
            for i in 0..6 {
                let h = 10.0 + i as f32 * 12.0;
                p.push(b((0.2, 0.78), (0.04, 0.1), (h, h + 3.0), steel));
            }
            p.push(b((0.06, 0.94), (0.0, 0.96), (70.0, 76.0), steel));
            for u in [0.06, 0.88] {
                p.push(b((u, u + 0.06), (0.0, 0.6), (76.0, 90.0), m));
                p.push(b((u, u + 0.06), (0.0, 0.6), (90.0, 93.0), ORANGE));
            }
            let plank = vec![
                b((0.3, 0.7), (0.6, PLANK_END), (74.0, 78.0), POOL_ORANGE),
                b(
                    (0.3, 0.7),
                    (PLANK_END - 0.16, PLANK_END),
                    (78.0, 79.0),
                    WHITE,
                ),
            ];
            vec![p, plank]
        }
        "ligbed" => {
            let c = Color::srgb(0.29, 0.753, 0.478);
            let mut p = Vec::new();
            for u in [0.12, 0.8] {
                for v in [0.1, 1.82] {
                    p.push(b((u, u + 0.08), (v, v + 0.08), (0.0, 8.0), WHITE));
                }
            }
            p.push(b((0.1, 0.9), (0.1, 1.9), (8.0, 11.0), WHITE));
            for i in 0..6 {
                let v = 0.5 + i as f32 * 0.23;
                let stripe = if i % 2 == 0 { c } else { WHITE };
                p.push(b((0.14, 0.86), (v, v + 0.2), (11.0, 13.0), stripe));
            }
            p.push(b((0.14, 0.86), (0.12, 0.46), (11.0, 26.0), c));
            vec![p]
        }
        "reddingsboei" => {
            let pole = vec![
                b((0.44, 0.56), (0.44, 0.56), (0.0, 58.0), w),
                b((0.2, 0.8), (0.4, 0.6), (0.0, 3.0), w),
            ];
            let mut ring = vec![
                b((0.2, 0.8), (0.56, 0.62), (24.0, 28.0), ROSE),
                b((0.2, 0.8), (0.56, 0.62), (52.0, 56.0), ROSE),
            ];
            for (i, h) in [28.0, 34.0, 40.0, 46.0].into_iter().enumerate() {
                let (l, r) = if i % 2 == 0 {
                    (ROSE, WHITE)
                } else {
                    (WHITE, ROSE)
                };
                ring.push(b((0.2, 0.34), (0.56, 0.62), (h, h + 6.0), l));
                ring.push(b((0.66, 0.8), (0.56, 0.62), (h, h + 6.0), r));
            }
            vec![pole, ring]
        }
        "stoel" => {
            let mut p = legs(1.0, 1.0, 0.2, 0.08, 14.0, w);
            p.push(b((0.16, 0.84), (0.16, 0.84), (14.0, 17.0), w));
            p.push(b((0.24, 0.78), (0.26, 0.8), (17.0, 19.0), FABRIC));
            for x in [0.16, 0.76] {
                p.push(b((x, x + 0.08), (0.16, 0.24), (17.0, 40.0), w));
            }
            p.push(b((0.16, 0.84), (0.16, 0.24), (32.0, 40.0), w));
            p.push(b((0.16, 0.84), (0.16, 0.24), (22.0, 25.0), w));
            vec![p]
        }
        "kruk" => vec![vec![
            b((0.3, 0.7), (0.3, 0.7), (0.0, 2.0), METAL),
            b((0.46, 0.54), (0.46, 0.54), (2.0, 12.0), METAL),
            b((0.26, 0.74), (0.26, 0.74), (12.0, 16.0), TERRA),
        ]],
        "bank" => {
            let f = FABRIC;
            let mut p = legs(2.0, 1.0, 0.12, 0.08, 4.0, w);
            p.push(b(
                (0.08, 1.92),
                (0.15, 0.9),
                (4.0, 12.0),
                blok::shade(f, 0.08),
            ));
            p.push(b(
                (0.08, 1.92),
                (0.12, 0.36),
                (12.0, 30.0),
                blok::shade(f, 0.12),
            ));
            for i in 0..2 {
                let c0 = 0.34 + i as f32 * 0.66;
                p.push(b((c0, c0 + 0.62), (0.34, 0.46), (14.0, 28.0), f));
            }
            for i in 0..2 {
                let c0 = 0.32 + i as f32 * 0.69;
                p.push(b((c0, c0 + 0.66), (0.42, 0.88), (12.0, 16.0), f));
            }
            for a in [0.08, 1.68] {
                p.push(b(
                    (a, a + 0.24),
                    (0.15, 0.9),
                    (12.0, 21.0),
                    blok::shade(f, 0.05),
                ));
            }
            p.push(b((0.08, 1.92), (0.89, 0.91), (8.0, 10.0), ORANGE));
            p.push(b((0.4, 0.62), (0.48, 0.58), (16.0, 25.0), ORANGE));
            p.push(b((1.3, 1.52), (0.5, 0.6), (16.0, 24.0), ROSE));
            vec![p]
        }
        "tafel" => {
            let mut p = legs(2.0, 2.0, 0.15, 0.13, 29.0, blok::shade(w, 0.05));
            p.push(b((0.1, 1.9), (0.1, 1.9), (26.0, 29.0), blok::shade(w, 0.1)));
            p.push(b((0.6, 1.4), (1.9, 1.92), (26.0, 29.0), ORANGE));
            p.push(b((0.04, 1.96), (0.04, 1.96), (29.0, 32.0), w));
            vec![p]
        }
        "kast" => {
            let mut p = legs(2.0, 1.0, 0.1, 0.08, 4.0, blok::shade(w, 0.1));
            p.push(b((0.06, 1.94), (0.12, 0.8), (4.0, 62.0), w));
            for a in [0.12, 1.0] {
                p.push(b(
                    (a, a + 0.86),
                    (0.8, 0.82),
                    (7.0, 59.0),
                    blok::shade(w, 0.08),
                ));
            }
            for a in [0.86, 1.06] {
                p.push(b((a, a + 0.08), (0.82, 0.85), (30.0, 36.0), GOLD));
            }
            p.push(b(
                (0.04, 1.96),
                (0.1, 0.82),
                (62.0, 64.0),
                blok::shade(w, 0.05),
            ));
            vec![p]
        }
        "plant" => {
            let mut p = vec![
                b((0.28, 0.72), (0.28, 0.72), (0.0, 14.0), POT),
                b(
                    (0.24, 0.76),
                    (0.24, 0.76),
                    (14.0, 18.0),
                    blok::light(POT, 0.15),
                ),
                b((0.46, 0.54), (0.46, 0.54), (18.0, 26.0), STEM),
            ];
            for (dx, dy, h, k) in [
                (0.5, 0.5, 24.0, 0),
                (0.32, 0.55, 34.0, 1),
                (0.62, 0.38, 35.0, 2),
                (0.5, 0.5, 46.0, 1),
                (0.4, 0.36, 56.0, 0),
                (0.6, 0.6, 51.0, 2),
            ] {
                let c = [LEAF, blok::light(LEAF, 0.15), blok::shade(LEAF, 0.1)][k];
                p.push(b(
                    (dx - 0.15, dx + 0.15),
                    (dy - 0.15, dy + 0.15),
                    (h, h + 9.0),
                    c,
                ));
            }
            vec![p]
        }
        "koelkast" if state != 0 => {
            // The door stands open: the cold light inside, with spul on
            // the shelves, and the door folded back along the side.
            let c = |rgb: u32| Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
            let body = c(0xF4F2EE);
            vec![
                vec![
                    b((0.12, 0.88), (0.12, 0.86), (0.0, 2.0), body),
                    b((0.12, 0.16), (0.12, 0.86), (2.0, 64.0), body),
                    b((0.84, 0.88), (0.12, 0.86), (2.0, 64.0), body),
                    b((0.16, 0.84), (0.12, 0.2), (2.0, 64.0), body),
                    b((0.16, 0.84), (0.2, 0.84), (2.0, 38.0), c(0xDDF4FF)),
                    b((0.16, 0.84), (0.12, 0.86), (38.0, 64.0), body),
                    b((0.14, 0.86), (0.86, 0.88), (40.0, 62.0), c(0xEAE7E4)),
                    b((0.74, 0.8), (0.88, 0.91), (42.0, 52.0), c(0x3A3550)),
                ],
                vec![
                    b((0.16, 0.84), (0.2, 0.84), (18.0, 19.0), c(0xB8D8E8)),
                    b((0.24, 0.34), (0.5, 0.6), (19.0, 27.0), c(0xD83A3A)),
                    b((0.44, 0.58), (0.45, 0.6), (19.0, 23.0), c(0xFFD84A)),
                    b((0.64, 0.74), (0.5, 0.62), (2.0, 10.0), c(0x4AC07A)),
                    b((0.86, 0.9), (0.86, 1.0), (2.0, 38.0), c(0xEAE7E4)),
                ],
            ]
        }
        "strandbal" if state != 0 => {
            // Kicked: the ball lies somewhere else on its tile.
            let (du, dv) = [(-0.2, 0.18), (0.2, -0.16), (0.16, 0.22)][usize::from(state - 1) % 3];
            spul_ds::pieces(key)
                .map(|groups| {
                    groups
                        .iter()
                        .map(|g| {
                            g.iter()
                                .map(|&(u0, u1, v0, v1, h0, h1, rgb)| {
                                    ds_piece(
                                        key,
                                        state,
                                        (u0 + du, u1 + du, v0 + dv, v1 + dv, h0, h1, rgb),
                                    )
                                })
                                .collect()
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        "parasol" if state != 0 => {
            // Folded: the cloth hangs down along the pole.
            let cloth = Color::srgb_u8(0xD8, 0x5A, 0x40);
            vec![vec![
                b(
                    (0.35, 0.65),
                    (0.35, 0.65),
                    (0.0, 4.0),
                    Color::srgb_u8(0xC8, 0xC0, 0xB0),
                ),
                b((0.47, 0.53), (0.47, 0.53), (4.0, 28.0), LINEN),
                b((0.41, 0.59), (0.41, 0.59), (28.0, 60.0), cloth),
                b(
                    (0.44, 0.56),
                    (0.44, 0.56),
                    (36.0, 38.0),
                    blok::shade(cloth, 0.3),
                ),
                b((0.47, 0.53), (0.47, 0.53), (60.0, 68.0), LINEN),
            ]]
        }
        "lamp" => vec![vec![
            b((0.32, 0.68), (0.32, 0.68), (0.0, 3.0), METAL),
            b((0.46, 0.54), (0.46, 0.54), (3.0, 44.0), METAL),
            b(
                (0.24, 0.76),
                (0.24, 0.76),
                (44.0, 60.0),
                if state == 0 { SHADE_OFF } else { SHADE_ON },
            ),
        ]],
        "dobbelsteen" => {
            let lift = if state == DICE_ROLLING { 10.0 } else { 0.0 };
            vec![vec![b((0.3, 0.7), (0.3, 0.7), (lift, lift + 13.0), DICE)]]
        }
        "bed" => {
            let f = Color::srgb(0.541, 0.416, 0.941);
            let mut p = legs(1.0, 2.0, 0.05, 0.08, 6.0, w);
            p.push(b((0.04, 0.96), (0.04, 0.12), (0.0, 30.0), w));
            p.push(b(
                (0.06, 0.94),
                (0.12, 1.94),
                (6.0, 10.0),
                blok::shade(w, 0.1),
            ));
            p.push(b((0.1, 0.9), (0.14, 1.9), (10.0, 14.0), LINEN));
            p.push(b((0.18, 0.82), (0.18, 0.5), (14.0, 18.0), WHITE));
            p.push(b((0.08, 0.92), (0.62, 1.92), (12.0, 17.0), f));
            p.push(b(
                (0.08, 0.92),
                (0.62, 0.72),
                (17.0, 18.0),
                blok::light(f, 0.25),
            ));
            p.push(b((0.04, 0.96), (1.9, 1.98), (0.0, 16.0), w));
            vec![p]
        }
        "wand" => vec![vec![
            b((0.0, 2.0), (0.4, 0.6), (0.0, 8.0), PLINTH),
            b((0.0, 2.0), (0.42, 0.58), (8.0, 90.0), ROOM),
            b(
                (0.0, 2.0),
                (0.4, 0.6),
                (90.0, 96.0),
                blok::light(ROOM, 0.35),
            ),
        ]],
        "bord" => vec![vec![
            b((0.3, 0.7), (0.4, 0.6), (0.0, 2.0), METAL),
            b((0.46, 0.54), (0.46, 0.54), (2.0, 46.0), METAL),
            b((0.08, 0.92), (0.44, 0.52), (44.0, 78.0), METAL),
            b((0.12, 0.88), (0.52, 0.53), (46.0, 76.0), LINEN),
            b((0.2, 0.6), (0.53, 0.54), (66.0, 70.0), palette::ACCENT),
            b((0.2, 0.75), (0.53, 0.54), (58.0, 61.0), FABRIC),
            b((0.2, 0.5), (0.53, 0.54), (51.0, 54.0), LEAF),
        ]],
        // Wall items, in wall space: `u` along the wall, `v` out of it,
        // `h` up from the floor (see `wall_item_shape`).
        "schilderij" => {
            let frame = Color::srgb(0.353, 0.243, 0.169);
            vec![vec![
                b((0.15, 1.85), (0.0, 0.05), (42.0, 78.0), frame),
                b(
                    (0.22, 1.78),
                    (0.05, 0.06),
                    (46.0, 74.0),
                    Color::srgb(0.557, 0.816, 0.961),
                ),
                b((0.22, 1.1), (0.05, 0.07), (46.0, 55.0), LEAF),
                b(
                    (0.9, 1.78),
                    (0.05, 0.065),
                    (46.0, 52.0),
                    blok::shade(LEAF, 0.15),
                ),
                b(
                    (1.35, 1.52),
                    (0.05, 0.07),
                    (63.0, 69.0),
                    Color::srgb(1.0, 0.847, 0.290),
                ),
            ]]
        }
        "raam" => {
            let frame = WHITE;
            let sky = Color::srgb(0.486, 0.769, 0.941);
            vec![vec![
                b((0.15, 1.85), (0.0, 0.14), (33.0, 36.0), frame),
                b((0.2, 1.8), (0.0, 0.05), (36.0, 82.0), frame),
                b((0.27, 1.73), (0.05, 0.055), (40.0, 58.0), sky),
                b(
                    (0.27, 1.73),
                    (0.05, 0.055),
                    (60.0, 78.0),
                    blok::light(sky, 0.3),
                ),
                b((0.97, 1.03), (0.05, 0.06), (40.0, 78.0), frame),
                b((0.27, 1.73), (0.05, 0.06), (58.0, 60.0), frame),
            ]]
        }
        "plank" => {
            let books = [
                ROSE,
                Color::srgb(0.541, 0.863, 0.941),
                Color::srgb(1.0, 0.847, 0.290),
                Color::srgb(0.541, 0.416, 0.941),
                LEAF,
            ];
            let mut p = vec![
                b((0.25, 0.31), (0.0, 0.2), (42.0, 50.0), METAL),
                b((1.69, 1.75), (0.0, 0.2), (42.0, 50.0), METAL),
                b((0.1, 1.9), (0.0, 0.26), (50.0, 53.0), w),
            ];
            for (i, colour) in books.into_iter().enumerate() {
                let u = 0.2 + i as f32 * 0.13;
                let top = 53.0 + [12.0, 10.0, 13.0, 9.0, 11.0][i];
                p.push(b((u, u + 0.11), (0.04, 0.22), (53.0, top), colour));
            }
            p.push(b((1.4, 1.7), (0.04, 0.22), (53.0, 60.0), POT));
            p.push(b((1.45, 1.65), (0.08, 0.18), (60.0, 68.0), LEAF));
            vec![p]
        }
        "klok" => vec![vec![
            b((0.22, 0.78), (0.0, 0.06), (54.0, 80.0), w),
            b((0.28, 0.72), (0.06, 0.07), (58.0, 76.0), WHITE),
            // Ten past ten.
            b((0.49, 0.52), (0.07, 0.075), (67.0, 74.0), blok::INK),
            b((0.5, 0.64), (0.07, 0.075), (66.5, 68.0), blok::INK),
            b((0.47, 0.55), (0.0, 0.04), (80.0, 83.0), GOLD),
        ]],
        "lichtslinger" => {
            let colours = [
                ROSE,
                Color::srgb(1.0, 0.847, 0.290),
                Color::srgb(0.541, 0.863, 0.941),
                LEAF,
            ];
            let mut p = vec![b((0.05, 1.95), (0.0, 0.03), (85.0, 86.0), METAL)];
            for i in 0..7 {
                let u = 0.12 + i as f32 * 0.26;
                let sag = [0.0, 2.0, 3.0, 3.5, 3.0, 2.0, 0.0][i];
                let lit = if state == 0 {
                    SHADE_OFF
                } else {
                    colours[i % colours.len()]
                };
                p.push(b(
                    (u, u + 0.08),
                    (0.02, 0.09),
                    (79.0 - sag, 84.0 - sag),
                    lit,
                ));
            }
            vec![p]
        }
        "prikbord" => {
            let cork = Color::srgb(0.784, 0.627, 0.376);
            vec![vec![
                b(
                    (0.15, 1.85),
                    (0.0, 0.05),
                    (38.0, 70.0),
                    blok::shade(cork, 0.25),
                ),
                b((0.2, 1.8), (0.05, 0.055), (41.0, 67.0), cork),
                b((0.3, 0.7), (0.055, 0.06), (52.0, 63.0), WHITE),
                b(
                    (0.85, 1.15),
                    (0.055, 0.06),
                    (45.0, 56.0),
                    Color::srgb(1.0, 0.847, 0.290),
                ),
                b((1.3, 1.7), (0.055, 0.06), (54.0, 64.0), ROSE),
                b((0.45, 0.53), (0.06, 0.07), (61.0, 63.0), TERRA),
                b((1.46, 1.54), (0.06, 0.07), (62.0, 64.0), FABRIC),
            ]]
        }
        // The rest of the design system, generated from its scripts.
        // Anything new in the catalogue without a drawing: no pieces, and
        // `item_shape` draws a plain box.
        _ => {
            let mut groups: Groups = spul_ds::pieces(key)
                .map(|groups| {
                    groups
                        .iter()
                        .enumerate()
                        .map(|(g, group)| {
                            group
                                .iter()
                                .filter(|&&p| state != 0 || !ds_only_when_on(key, p))
                                .map(|&p| ds_piece(key, state, ds_move(key, state, g, p)))
                                .collect()
                        })
                        .collect()
                })
                .unwrap_or_default();
            groups.extend(on_extras(key, state));
            if key == "bad"
                && let Some(tub) = groups.first_mut()
            {
                tub.extend(bath_rim());
            }
            groups
        }
    }
}

/// Maps a point of the unturned item (`u` along its width, `v` along its
/// length) to tiles from its first tile's centre, for rotation `rot`.
fn turn(u: f32, v: f32, w: f32, l: f32, rot: u8) -> (f32, f32) {
    let (x, y) = match rot {
        2 => (l - v, u),
        4 => (w - u, l - v),
        6 => (v, w - u),
        _ => (u, v),
    };
    (x - 0.5, y - 0.5)
}

/// The mesh of `groups` for an item `w` by `l` tiles, turned to `rot`.
fn turned_shape(groups: &Groups, w: f32, l: f32, rot: u8) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    for group in groups {
        let turned: Vec<Blok> = group
            .iter()
            .map(|p| {
                let (ax, ay) = turn(p.x.0, p.y.0, w, l, rot);
                let (bx, by) = turn(p.x.1, p.y.1, w, l, rot);
                blok((ax, bx), (ay, by), p.h, p.color)
            })
            .collect();
        blok::draw(&mut shape, &turned);
    }
    shape
}

/// Frames in the game on an arcade cabinet's screen.
pub const ARCADE_FRAMES: u8 = 8;

/// Frame `frame` of the game on the screen of an arcade cabinet that is
/// on: a ball bouncing between two bats, drawn on the screen's face.
fn arcade_frame(frame: u8) -> Vec<Piece> {
    const PIXEL: Color = Color::srgb(0.965, 0.949, 0.918);
    const BALL: Color = Color::srgb(1.0, 0.847, 0.290);
    let f = f32::from(frame % ARCADE_FRAMES);
    let half = f32::from(ARCADE_FRAMES / 2);
    // Across and back again, and up and down twice as fast.
    let across = if f < half { f } else { 2.0 * half - f } / half;
    let up = ((f * 2.0) % half - half / 2.0).abs() / (half / 2.0);
    let (v0, v1) = (0.831, 0.836);
    let u = 0.31 + across * 0.34;
    let h = 44.0 + up * 8.0;
    let bat = |u: f32, h: f32| b((u, u + 0.03), (v0, v1), (h, h + 4.0), PIXEL);
    vec![
        bat(0.27, 43.0 + across * 7.0),
        bat(0.70, 50.0 - across * 7.0),
        b((u, u + 0.04), (v0, v1), (h, h + 2.0), BALL),
    ]
}

/// The mesh of frame `frame` on the screen of an arcade cabinet `def`
/// turned to `rot`; drawn over the cabinet.
pub fn arcade_screen(def: &ItemDef, rot: u8, frame: u8) -> ShapeBuilder {
    let (w, l) = (f32::from(def.width), f32::from(def.length));
    turned_shape(&vec![arcade_frame(frame)], w, l, rot)
}

/// The mesh of an item of kind `def` showing `state`, turned to `rot`,
/// around the centre of its first tile at the height it stands on.
/// Whether a piece of an item turned to `rot`, `w` by `l` tiles, rises
/// above a seat and lies mostly in the near half (towards the viewer) of
/// the item's last tile along `x` or `y`: there it covers whoever sits or
/// lies on the item, such as a backrest turned towards the viewer or the
/// pole at the near end of a hammock. Legs and other low pieces stay
/// behind the sitter's legs.
fn near_side(p: &Piece, w: f32, l: f32, rot: u8) -> bool {
    /// Higher than the seats, in pixels above the floor.
    const ABOVE_SEAT: f32 = 20.0;
    if p.h.1 <= ABOVE_SEAT {
        return false;
    }
    let (ax, ay) = turn(p.x.0, p.y.0, w, l, rot);
    let (bx, by) = turn(p.x.1, p.y.1, w, l, rot);
    let (fw, fl) = if rot % 4 == 2 { (l, w) } else { (w, l) };
    // Tiles are counted from the first tile's centre: the last one has
    // its centre at `front - 1`.
    let near = |a: f32, b: f32, front: f32| {
        let (lo, hi) = (a.min(b), a.max(b));
        let centre = front - 1.0;
        lo > centre - 0.25 && hi > centre + 0.25
    };
    near(ax, bx, fw) || near(ay, by, fl)
}

/// The mesh of an item on the floor in two parts: what lies behind an
/// avatar on its tiles, and what lies in front of it ([`near_side`]).
pub fn item_shape_split(def: &ItemDef, rot: u8, state: u8) -> (ShapeBuilder, ShapeBuilder) {
    let (w, l) = (f32::from(def.width), f32::from(def.length));
    if def.wall || def.base() == "dobbelsteen" || def.is_kleding() {
        return (item_shape(def, rot, state), ShapeBuilder::new());
    }
    let groups = def_pieces(def, state);
    if groups.is_empty() {
        return (item_shape(def, rot, state), ShapeBuilder::new());
    }
    let (mut back, mut front): (Groups, Groups) = (Vec::new(), Vec::new());
    for group in groups {
        let (near, far): (Vec<Piece>, Vec<Piece>) =
            group.into_iter().partition(|p| near_side(p, w, l, rot));
        back.push(far);
        front.push(near);
    }
    (
        turned_shape(&back, w, l, rot),
        turned_shape(&front, w, l, rot),
    )
}

pub fn item_shape(def: &ItemDef, rot: u8, state: u8) -> ShapeBuilder {
    let (w, l) = (f32::from(def.width), f32::from(def.length));
    if def.wall {
        return wall_item_shape(def, rot, state);
    }
    if let Some((_, stuk)) = pixelplein_protocol::kleding::kleding().van_spul(&def.key) {
        return paspop_shape(stuk, rot);
    }
    let mut groups = def_pieces(def, state);
    if groups.is_empty() {
        let top = f32::from(def.height.max(1)) * STEP;
        groups.push(vec![b((0.1, w - 0.1), (0.1, l - 0.1), (0.0, top), WOOD)]);
    }
    let mut shape = turned_shape(&groups, w, l, rot);
    if def.base() == "dobbelsteen" && state != DICE_ROLLING {
        // Pips on the top face, two by one pixels each.
        let number = if (1..=6).contains(&state) { state } else { 1 };
        for &(du, dv) in pips(number) {
            let (x, y) = turn(0.5 + du * 0.12, 0.5 + dv * 0.12, w, l, rot);
            let at = point(x, y, 13.0).round();
            shape.quad(
                at + Vec2::new(-1.0, 0.0),
                at + Vec2::new(1.0, 0.0),
                at + Vec2::new(1.0, 1.0),
                at + Vec2::new(-1.0, 1.0),
                PIP,
            );
        }
    }
    shape
}

/// Een paspop op een voet met kledingstuk `stuk` aan, die de kant van
/// draaiing `rot` op kijkt: de figuur van een avatar in paspopkleur.
pub fn paspop_shape(stuk: pixelplein_protocol::kleding::Stuk, rot: u8) -> ShapeBuilder {
    use crate::avatar::Facing;
    use crate::figuur::{Frame, Outfit, figure_shape};
    const VOET: f32 = 3.0;
    let (view, back, mirror) = Facing(pixelplein_protocol::Direction::from_rotation(rot)).drawn();
    let frame = Frame {
        view,
        back,
        mirror,
        ..Frame::default()
    };
    let foot = vec![vec![
        b((0.18, 0.82), (0.18, 0.82), (0.0, VOET - 1.0), METAL),
        b((0.22, 0.78), (0.22, 0.78), (VOET - 1.0, VOET), PLINTH),
    ]];
    let mut shape = turned_shape(&foot, 1.0, 1.0, rot);
    shape.append(
        &figure_shape(&Outfit::paspop(stuk), frame),
        Vec2::new(0.0, VOET),
    );
    shape
}

/// Where the drawing goes on a whiteboard, in item space: `u` across,
/// `v` the plane just in front of the white face, `h` from top to bottom
/// in pixels. Matches the white piece of `WHITEBOARD` in [`spul_ds`].
const BOARD_FACE_U: (f32, f32) = (0.12, 1.88);
const BOARD_FACE_V: f32 = 0.475;
const BOARD_FACE_H: (f32, f32) = (56.0, 24.0);

/// The drawing on a whiteboard of kind `def` turned to `rot`, as a mesh
/// to draw just in front of the item. `None` when there is nothing to
/// see: an empty drawing, another kind of spul, or a board turned with
/// its back to us.
pub fn drawing_shape(
    def: &ItemDef,
    rot: u8,
    drawing: &pixelplein_protocol::tekening::Drawing,
) -> Option<ShapeBuilder> {
    use pixelplein_protocol::tekening::{COLOURS, HEIGHT, WIDTH};
    if def.key != "whiteboard" || !matches!(rot, 0 | 6) || drawing.is_empty() {
        return None;
    }
    let (w, l) = (f32::from(def.width), f32::from(def.length));
    let du = (BOARD_FACE_U.1 - BOARD_FACE_U.0) / WIDTH as f32;
    let dh = (BOARD_FACE_H.0 - BOARD_FACE_H.1) / HEIGHT as f32;
    let at = |u: f32, h: f32| {
        let (x, y) = turn(u, BOARD_FACE_V, w, l, rot);
        point(x, y, h)
    };
    let mut shape = ShapeBuilder::new();
    for py in 0..HEIGHT {
        let mut px = 0;
        while px < WIDTH {
            let c = drawing.get(px, py);
            // One quad for a run of the same colour.
            let start = px;
            while px < WIDTH && drawing.get(px, py) == c {
                px += 1;
            }
            if c == 0 {
                continue;
            }
            let (u0, u1) = (
                BOARD_FACE_U.0 + start as f32 * du,
                BOARD_FACE_U.0 + px as f32 * du,
            );
            let (h0, h1) = (
                BOARD_FACE_H.0 - py as f32 * dh,
                BOARD_FACE_H.0 - (py + 1) as f32 * dh,
            );
            let colour = palette::hex(COLOURS[usize::from(c)]);
            shape.quad(at(u0, h1), at(u1, h1), at(u1, h0), at(u0, h0), colour);
        }
    }
    Some(shape)
}

/// Het uitzicht `view` (zie [`crate::bekleding::uitzicht`]) in het glas
/// van een raam van soort `def`, gehangen zoals `rot` zegt, met de sponning
/// en de kozijnstijl er weer overheen. `None` voor ander spul en voor de
/// gewone lucht, die al in het raam zelf zit.
pub fn view_shape(def: &ItemDef, rot: u8, view: u8) -> Option<ShapeBuilder> {
    if def.base() != "raam" || view == 0 {
        return None;
    }
    let on_x_wall = rot.is_multiple_of(4);
    let at = |u: f32, v: f32, h: f32| {
        let (x, y) = if on_x_wall { (u, v) } else { (v, u) };
        point(x - 0.5, y - 0.5, h)
    };
    let mut shape = ShapeBuilder::new();
    if !crate::bekleding::uitzicht(&mut shape, |u, h| at(u, 0.056, h), view) {
        return None;
    }
    // De stijl en de dwarslat van het raam, net voor het uitzicht.
    let (u0, u1) = crate::bekleding::GLAS_U;
    let (h0, h1) = crate::bekleding::GLAS_H;
    let mut lat = |u: (f32, f32), h: (f32, f32)| {
        shape.quad(
            at(u.0, 0.057, h.0),
            at(u.1, 0.057, h.0),
            at(u.1, 0.057, h.1),
            at(u.0, 0.057, h.1),
            WHITE,
        );
    };
    lat((0.97, 1.03), (h0, h1));
    lat((u0, u1), (58.0, 60.0));
    Some(shape)
}

/// The mesh of a wall item: its pieces are drawn in wall space, `x` along
/// the wall from its first tile, `y` out of the wall, and hung on the wall
/// that rotation `rot` says (see [`Item::on_x_wall`]).
fn wall_item_shape(def: &ItemDef, rot: u8, state: u8) -> ShapeBuilder {
    let on_x_wall = rot.is_multiple_of(4);
    let mut shape = ShapeBuilder::new();
    for group in &def_pieces(def, state) {
        let hung: Vec<Blok> = group
            .iter()
            .map(|p| {
                let ((x0, x1), (y0, y1)) = if on_x_wall { (p.x, p.y) } else { (p.y, p.x) };
                blok((x0 - 0.5, x1 - 0.5), (y0 - 0.5, y1 - 0.5), p.h, p.color)
            })
            .collect();
        blok::draw(&mut shape, &hung);
    }
    shape
}

/// Frames of the moving belt of a rolpad, and how many go by per second:
/// the arrows and ribs go round in half a second, as fast as the rolpad
/// carries you.
pub const ROLPAD_FRAMES: u8 = 6;
const ROLPAD_FPS: f64 = 12.0;

/// How far the arrows travel in one round, in tiles: the belt between the
/// rollers plus the length of an arrow, so an arrow comes out from under
/// one roller as the other goes under the far one.
const ROLPAD_ROUND: f32 = 0.94;
/// The belt between the rollers, along the way it carries.
const BELT: (f32, f32) = (-0.36, 0.36);

/// A rolpad of one tile, turned `rot`, around the tile's centre: a dark
/// belt between two rails in its own colour, a roller at each end, and on
/// the belt ribs and two yellow arrows that run the way it carries you
/// (see `pixelplein_world::roll_offset`), at frame `frame` of
/// [`ROLPAD_FRAMES`]. It is a few pixels high, low enough to step onto,
/// and drawn flat so whoever rides it stays in front.
fn rolpad_shape(colour: u8, rot: u8, frame: u8) -> ShapeBuilder {
    // `a` runs the way it carries, `b` across; both from -0.5 to 0.5.
    let at = |a: f32, b: f32| -> (f32, f32) {
        match rot {
            2 => (-a, b),
            0 => (b, a),
            4 => (b, -a),
            _ => (a, b),
        }
    };
    let piece = |a: (f32, f32), b: (f32, f32), h: (f32, f32), color: Color| {
        let (x0, y0) = at(a.0, b.0);
        let (x1, y1) = at(a.1, b.1);
        blok::blok((x0, x1), (y0, y1), h, color)
    };
    let rail = tint(ORANGE, colour);
    let mut shape = ShapeBuilder::new();
    blok::draw(
        &mut shape,
        &[
            piece((-0.44, 0.44), (-0.27, 0.27), (0.0, 3.0), BAND),
            piece((-0.46, -0.36), (-0.27, 0.27), (0.0, 4.0), ROLLER),
            piece((0.36, 0.46), (-0.27, 0.27), (0.0, 4.0), ROLLER),
            piece((-0.46, 0.46), (-0.44, -0.27), (0.0, 6.0), rail),
            piece((-0.46, 0.46), (0.27, 0.44), (0.0, 6.0), rail),
        ],
    );
    // On the belt: what goes under a roller is cut off there.
    let top = 3.0;
    let p = |a: f32, b: f32| {
        let (x, y) = at(a.clamp(BELT.0, BELT.1), b);
        blok::point(x, y, top)
    };
    let shift = ROLPAD_ROUND * f32::from(frame % ROLPAD_FRAMES) / f32::from(ROLPAD_FRAMES);
    let visible = |a0: f32, a1: f32| a1 > BELT.0 && a0 < BELT.1;
    // Ribs across the belt, a quarter round apart.
    let rib = ROLPAD_ROUND / 4.0;
    let mut a = BELT.0 + shift % rib;
    while a < BELT.1 {
        if visible(a, a + 0.03) {
            shape.quad(
                p(a, -0.2),
                p(a + 0.03, -0.2),
                p(a + 0.03, 0.2),
                p(a, 0.2),
                blok::light(BAND, 0.3),
            );
        }
        a += rib;
    }
    // Two arrows, each of two arms meeting at the tip.
    for i in [0.0, 1.0] {
        let a0 = BELT.0 - 0.22 + (i * ROLPAD_ROUND / 2.0 + shift) % ROLPAD_ROUND;
        if !visible(a0, a0 + 0.22) {
            continue;
        }
        for side in [-1.0, 1.0] {
            shape.quad(
                p(a0, 0.19 * side),
                p(a0 + 0.09, 0.19 * side),
                p(a0 + 0.22, 0.0),
                p(a0 + 0.13, 0.0),
                ARROW,
            );
        }
    }
    shape
}

/// The rolpad tile `def` turned `rot` at frame `frame` of its belt.
pub fn rolpad_frame(def: &ItemDef, rot: u8, frame: u8) -> ShapeBuilder {
    rolpad_shape(def.colour(), rot, frame)
}

/// The moving belt of a rolpad tile in a plek.
#[derive(Component, Debug, Clone)]
pub struct RolpadBelt {
    def: String,
    rot: u8,
    frame: u8,
}

/// Runs every rolpad belt one frame on, when it is time. All belts share
/// the clock, so a row of rolpads runs as one band.
fn run_belts(
    time: Res<Time>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut belts: Query<(&mut RolpadBelt, &mut Mesh2d)>,
) {
    let Some(mut meshes) = meshes else {
        return;
    };
    let frame = ((time.elapsed_secs_f64() * ROLPAD_FPS) as u64 % u64::from(ROLPAD_FRAMES)) as u8;
    for (mut belt, mut mesh) in &mut belts {
        if belt.frame == frame {
            continue;
        }
        let Some(def) = catalogue().get(&belt.def) else {
            continue;
        };
        belt.frame = frame;
        mesh.0 = meshes.add(rolpad_frame(def, belt.rot, frame).build());
    }
}

/// One tile of a flat item (a rug, a floor tile, a rolpad): tile
/// `(dx, dy)` of an item `w` by `l` tiles on the floor, turned `rot`,
/// around that tile's centre.
pub fn flat_tile_shape(def: &ItemDef, w: i16, l: i16, dx: i16, dy: i16, rot: u8) -> ShapeBuilder {
    if def.base() == "rolpad" {
        return rolpad_shape(def.colour(), rot, 0);
    }
    let mut shape = ShapeBuilder::new();
    let up = 1.0;
    let corners = |inset: f32| {
        let (a, b) = (-0.5 + inset, 0.5 - inset);
        [
            point(a, a, up),
            point(b, a, up),
            point(b, b, up),
            point(a, b, up),
        ]
    };
    let colour = def.colour();
    if def.base() == "kleed" {
        shape.polygon(&corners(0.0), tint(RUG, colour));
        // A border along the outer edges of the rug.
        let t = 0.14;
        let edges = [
            (dx == 0, (-0.5, -0.5 + t), (-0.5, 0.5)),
            (dx == w - 1, (0.5 - t, 0.5), (-0.5, 0.5)),
            (dy == 0, (-0.5, 0.5), (-0.5, -0.5 + t)),
            (dy == l - 1, (-0.5, 0.5), (0.5 - t, 0.5)),
        ];
        for (on, (x0, x1), (y0, y1)) in edges {
            if on {
                shape.quad(
                    point(x0, y0, up),
                    point(x1, y0, up),
                    point(x1, y1, up),
                    point(x0, y1, up),
                    tint(RUG_EDGE, colour),
                );
            }
        }
    } else if def.base() == "schaatsijs" {
        // Lichtblauw ijs zonder rand, zodat tegels samen één baan zijn,
        // met witte krassen van schaatsen en een glimmer.
        let ijs = Color::srgb(0.725, 0.886, 0.957);
        shape.polygon(&corners(0.0), ijs);
        let kras = |x0: f32, y0: f32, x1: f32, y1: f32| {
            [
                point(x0, y0, up),
                point(x1, y1, up),
                point(x1 + 0.05, y1, up),
                point(x0 + 0.05, y0, up),
            ]
        };
        let wit = blok::light(ijs, 0.6);
        shape.polygon(&kras(-0.32, -0.2, 0.1, 0.3), wit);
        shape.polygon(&kras(0.0, -0.36, 0.3, -0.04), wit);
        shape.polygon(&corners(0.4), blok::light(ijs, 0.35));
    } else if def.base() == "teleportplaat" {
        // Flat squares, one inside the other: no rings, no glow lines.
        shape.polygon(&corners(0.04), PLATE);
        shape.polygon(&corners(0.14), blok::shade(GLOW, 0.34));
        shape.polygon(&corners(0.22), GLOW);
        shape.polygon(&corners(0.34), blok::light(GLOW, 0.5));
    } else if def.interaction == pixelplein_protocol::Interaction::Bot {
        // De laadpaal van een bot: een donkere plaat met een gekleurde
        // rand en een gele bliksem in het midden.
        shape.polygon(&corners(0.04), blok::shade(PLATE, 0.3));
        shape.polygon(&corners(0.12), tint(BOT_PAD, colour));
        shape.polygon(&corners(0.2), PLATE);
        let bolt = [
            point(0.06, -0.24, up),
            point(-0.12, 0.04, up),
            point(0.0, 0.04, up),
            point(-0.06, 0.24, up),
            point(0.12, -0.04, up),
            point(0.0, -0.04, up),
        ];
        shape.polygon(&bolt[..3], BOLT);
        shape.polygon(&bolt[3..], BOLT);
    } else if def.base() == "deurmat" {
        shape.polygon(&corners(0.06), blok::shade(MAT, 0.34));
        shape.polygon(&corners(0.12), MAT);
        // Bristle stripes across the mat, a flat tone darker.
        for i in 0..3 {
            let y = -0.28 + 0.22 * i as f32;
            shape.quad(
                point(-0.3, y, up),
                point(0.3, y, up),
                point(0.3, y + 0.1, up),
                point(-0.3, y + 0.1, up),
                blok::shade(MAT, 0.2),
            );
        }
    } else {
        // A tile of two by two flat squares, like the floors.
        let dark = blok::shade(TILE, 0.12);
        for (i, (x0, y0)) in [(-0.5, -0.5), (0.0, -0.5), (-0.5, 0.0), (0.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            shape.quad(
                point(x0, y0, up),
                point(x0 + 0.5, y0, up),
                point(x0 + 0.5, y0 + 0.5, up),
                point(x0, y0 + 0.5, up),
                if i == 0 || i == 3 { TILE } else { dark },
            );
        }
    }
    shape
}

/// De lichtstraal van een teleporter die iemand verstuurt of ontvangt:
/// een lichte zuil met een paar vonkjes eromheen.
pub fn beam_shape() -> ShapeBuilder {
    let licht = blok::light(GLOW, 0.55);
    let groups = vec![vec![
        b((0.22, 0.78), (0.22, 0.78), (0.0, 84.0), licht),
        b(
            (0.34, 0.66),
            (0.34, 0.66),
            (84.0, 90.0),
            blok::light(GLOW, 0.8),
        ),
        b((0.1, 0.18), (0.4, 0.48), (20.0, 26.0), BOLT_SPARK),
        b((0.84, 0.92), (0.5, 0.58), (44.0, 50.0), BOLT_SPARK),
        b((0.45, 0.53), (0.08, 0.16), (64.0, 70.0), BOLT_SPARK),
    ]];
    turned_shape(&groups, 1.0, 1.0, 0)
}

/// De vonkjes rond een lichtstraal.
const BOLT_SPARK: Color = Color::srgb(1.0, 0.95, 0.7);

/// Whether an item is drawn flat, per tile.
pub fn is_flat(def: &ItemDef) -> bool {
    def.height == 0
        && def.walkable
        && !def.cabin
        && !def.one_way
        && def.base() != "douche"
        && def.interaction != pixelplein_protocol::Interaction::Bal
}

/// Marks every entity that draws spul.
#[derive(Component, Clone)]
pub struct SpulPiece;

/// Where to draw an item: its first tile at its height, at the depth of
/// its front tile, a little higher the higher it is stacked.
pub fn item_translation(item: &Item) -> Vec3 {
    if item.shape.wall {
        // On the wall: in front of it, behind everything on the floor.
        let mut at = tile_translation(item.pos, item.z, 0.0);
        at.z = WALL_DEPTH + 1.0;
        return at;
    }
    let (w, l) = item.shape.size(item.rot);
    let front = TilePos::new(item.pos.x + w - 1, item.pos.y + l - 1);
    let mut at = tile_translation(item.pos, item.z, 0.0);
    at.z = tile_depth(front) + layer::ITEM + f32::from(item.z.max(0)) * 0.004;
    at
}

/// Spawns the entities that draw `item` of kind `def`, `lift` further to
/// the front than it belongs.
#[allow(clippy::too_many_arguments)]
pub fn spawn_item(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<ColorMaterial>,
    def: &ItemDef,
    item: &Item,
    state: u8,
    lift: f32,
    extra: impl Bundle + Clone,
) {
    let lift = Vec3::new(0.0, 0.0, lift);
    if is_flat(def) {
        let (w, l) = item.shape.size(item.rot);
        for tile in footprint(&item.shape, item.pos, item.rot) {
            let (dx, dy) = (tile.x - item.pos.x, tile.y - item.pos.y);
            let mesh = meshes.add(flat_tile_shape(def, w, l, dx, dy, item.rot).build());
            let mut tile_entity = commands.spawn((
                Mesh2d(mesh),
                MeshMaterial2d(material.clone()),
                Transform::from_translation(
                    tile_translation(
                        tile,
                        item.z,
                        layer::FLAT_SPUL + f32::from(item.z.max(0)) * 0.004,
                    ) + lift,
                ),
                extra.clone(),
            ));
            if def.base() == "rolpad" {
                tile_entity.insert(RolpadBelt {
                    def: def.key.clone(),
                    rot: item.rot,
                    frame: 0,
                });
            }
        }
    } else {
        let (back, front) = item_shape_split(def, item.rot, state);
        let at = item_translation(item) + lift;
        if front.triangle_count() > 0 {
            // Over who sits on the item, under the next row.
            let over = Vec3::new(0.0, 0.0, layer::NEAR_SPUL - layer::ITEM);
            commands.spawn((
                Mesh2d(meshes.add(front.build())),
                MeshMaterial2d(material.clone()),
                Transform::from_translation(at + over),
                extra.clone(),
            ));
        }
        commands.spawn((
            Mesh2d(meshes.add(back.build())),
            MeshMaterial2d(material.clone()),
            Transform::from_translation(at),
            extra,
        ));
    }
}

#[derive(Resource)]
struct SpulMaterial(Handle<ColorMaterial>);

/// Draws the spul of the current plek.
pub struct SpulPlugin;

impl Plugin for SpulPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_systems(Startup, make_material).add_systems(
            Update,
            (redraw_spul, play_arcade, run_belts)
                .chain()
                .in_set(room::RoomSystems::Views),
        );
    }
}

fn make_material(mut commands: Commands, materials: Option<ResMut<Assets<ColorMaterial>>>) {
    if let Some(mut materials) = materials {
        commands.insert_resource(SpulMaterial(
            materials.add(ColorMaterial::from(Color::WHITE)),
        ));
    }
}

/// Draws all spul again whenever it changes. A plek holds at most a few
/// hundred items of a few dozen triangles, so this stays cheap.
fn redraw_spul(
    mut commands: Commands,
    spul: Res<RoomSpul>,
    current: Res<CurrentRoom>,
    pieces: Query<Entity, With<SpulPiece>>,
    material: Option<Res<SpulMaterial>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    if !spul.is_changed() && !current.is_changed() {
        return;
    }
    for piece in &pieces {
        commands.entity(piece).despawn();
    }
    let (Some(material), Some(mut meshes)) = (material, meshes) else {
        return;
    };
    for (id, item) in spul.furniture.iter() {
        let Some(def) = spul.defs.get(&id).and_then(|key| catalogue().get(key)) else {
            continue;
        };
        spawn_item(
            &mut commands,
            &mut meshes,
            &material.0,
            def,
            item,
            spul.state(id),
            0.0,
            SpulPiece,
        );
        if def.interaction == pixelplein_protocol::Interaction::Teleport && spul.state(id) == 1 {
            // De lichtstraal van wie erin stapt of eruit komt: over het
            // poppetje heen, zodat het erin oplost.
            let over = Vec3::new(0.0, 0.0, layer::NEAR_SPUL - layer::ITEM + 0.01);
            commands.spawn((
                Mesh2d(meshes.add(beam_shape().build())),
                MeshMaterial2d(material.0.clone()),
                Transform::from_translation(item_translation(item) + over),
                SpulPiece,
            ));
        }
        if def.base() == "arcadekast" && spul.state(id) != 0 {
            let screen = ArcadeScreen {
                def: def.key.clone(),
                rot: item.rot,
                frame: 0,
            };
            let mesh = meshes.add(arcade_screen(def, item.rot, 0).build());
            commands.spawn((
                Mesh2d(mesh),
                MeshMaterial2d(material.0.clone()),
                Transform::from_translation(item_translation(item) + Vec3::Z * 0.0005),
                screen,
                SpulPiece,
            ));
        }
    }
}

/// The game on the screen of an arcade cabinet that is on.
#[derive(Component, Debug, Clone)]
pub struct ArcadeScreen {
    def: String,
    rot: u8,
    frame: u8,
}

/// Frames of the arcade game per second.
const ARCADE_FPS: f64 = 6.0;

/// Moves the game on every arcade screen one frame on, when it is time.
fn play_arcade(
    time: Res<Time>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut screens: Query<(&mut ArcadeScreen, &mut Mesh2d)>,
) {
    let Some(mut meshes) = meshes else {
        return;
    };
    let frame = ((time.elapsed_secs_f64() * ARCADE_FPS) as u64 % u64::from(ARCADE_FRAMES)) as u8;
    for (mut screen, mut mesh) in &mut screens {
        if screen.frame == frame {
            continue;
        }
        let Some(def) = catalogue().get(&screen.def) else {
            continue;
        };
        screen.frame = frame;
        mesh.0 = meshes.add(arcade_screen(def, screen.rot, frame).build());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_band_van_een_rolpad_loopt_rond() {
        let def = catalogue().get("rolpad").expect("rolpad");
        for rot in [0, 2, 4, 6] {
            let frames: Vec<String> = (0..ROLPAD_FRAMES)
                .map(|f| format!("{:?}", rolpad_frame(def, rot, f)))
                .collect();
            for (i, frame) in frames.iter().enumerate() {
                let next = &frames[(i + 1) % frames.len()];
                assert_ne!(frame, next, "rot {rot}, frame {i}: de band beweegt");
            }
            // Na een rondje is hij weer als aan het begin.
            assert_eq!(
                format!("{:?}", rolpad_frame(def, rot, ROLPAD_FRAMES)),
                frames[0]
            );
        }
    }

    #[test]
    fn every_item_in_the_catalogue_has_a_drawing() {
        for def in catalogue().iter() {
            if is_flat(def) {
                let shape = flat_tile_shape(def, 2, 2, 0, 0, 0);
                assert!(shape.triangle_count() >= 2, "{}", def.key);
            } else {
                // Kleding is een paspop: die tekent item_shape zelf, zonder stukken.
                assert!(
                    def.is_kleding() || pieces(&def.key, 0).iter().any(|g| !g.is_empty()),
                    "{} has no drawing",
                    def.key
                );
                for rot in [0, 2, 4, 6] {
                    for state in [0, 1, 6, DICE_ROLLING] {
                        assert!(
                            item_shape(def, rot, state).triangle_count() >= 6,
                            "{}",
                            def.key
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn turning_keeps_pieces_on_the_footprint() {
        // Every corner of every block lands inside the turned footprint.
        for def in catalogue().iter() {
            let (w, l) = (f32::from(def.width), f32::from(def.length));
            for rot in [0u8, 2, 4, 6] {
                let (fw, fl) = if rot % 4 == 2 { (l, w) } else { (w, l) };
                for piece in pieces(&def.key, 0).into_iter().flatten() {
                    for (pu, pv) in [(piece.x.0, piece.y.0), (piece.x.1, piece.y.1)] {
                        let (x, y) = turn(pu, pv, w, l, rot);
                        assert!(
                            (-0.5..=fw - 0.5).contains(&x) && (-0.5..=fl - 0.5).contains(&y),
                            "{} rot {rot}: ({x}, {y})",
                            def.key
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_lamp_and_the_dice_show_their_state() {
        // The shade of a lamp that is on has another colour.
        let colours = |state| {
            pieces("lamp", state)
                .into_iter()
                .flatten()
                .map(|p| format!("{:?}", p.color))
                .collect::<Vec<_>>()
        };
        assert_ne!(colours(0), colours(1), "on looks different from off");
        let dice = catalogue().get("dobbelsteen").expect("dice");
        let counts: Vec<usize> = (1..=6)
            .map(|n| item_shape(dice, 0, n).triangle_count())
            .collect();
        assert!(
            counts.windows(2).all(|w| w[0] < w[1]),
            "more pips: {counts:?}"
        );
        for n in 1..=6 {
            assert_eq!(pips(n).len(), usize::from(n));
        }
    }

    #[test]
    fn switchable_design_spul_looks_different_when_on() {
        let colours = |key, state| {
            pieces(key, state)
                .into_iter()
                .flatten()
                .map(|p| format!("{p:?}"))
                .collect::<Vec<_>>()
        };
        for def in catalogue().iter() {
            if def.interaction.switches() {
                assert_ne!(
                    colours(&def.key, 0),
                    colours(&def.key, 1),
                    "{} looks the same on and off",
                    def.key
                );
            }
        }
        // Spul that does not switch ignores the state.
        assert_eq!(colours("piano", 0), colours("piano", 1));
    }

    #[test]
    fn the_arcade_game_moves_and_the_parasol_folds() {
        let def = catalogue().get("arcadekast").expect("arcade");
        let frames: Vec<String> = (0..ARCADE_FRAMES)
            .map(|f| format!("{:?}", arcade_screen(def, 0, f)))
            .collect();
        for (i, a) in frames.iter().enumerate() {
            assert_ne!(Some(a), frames.get(i + 1), "frame {i} moves on");
        }
        for f in 0..ARCADE_FRAMES {
            for p in arcade_frame(f) {
                assert!(p.x.0 >= 0.25 && p.x.1 <= 0.75, "on the screen: {p:?}");
                assert!(p.h.0 >= 42.0 && p.h.1 <= 56.0, "on the screen: {p:?}");
            }
        }
        let top = |state| {
            pieces("parasol", state)
                .into_iter()
                .flatten()
                .map(|p| p.x.1 - p.x.0)
                .fold(0.0f32, f32::max)
        };
        assert!(top(0) > 0.9, "open, the cloth is wide");
        let look = |key, state| format!("{:?}", pieces(key, state));
        assert_ne!(
            look("koelkast", 0),
            look("koelkast", 1),
            "an open fridge shows its inside"
        );
        assert_ne!(
            look("ijskar", 0),
            look("ijskar", 1),
            "an ice cream comes out"
        );
        assert_ne!(
            look("ballenbak", 1),
            look("ballenbak", 2),
            "the balls are stirred"
        );
        assert_ne!(
            look("trampoline", 1),
            look("trampoline", 2),
            "the mat bounces"
        );
        assert_ne!(look("wip", 0), look("wip", 1), "the seesaw tips over");
        assert_ne!(
            look("staandeklok", 1),
            look("staandeklok", 2),
            "the pendulum swings"
        );
        let shots: Vec<String> = (1..=3).map(|s| look("confettikanon", s)).collect();
        assert!(
            shots[0] != shots[1] && shots[1] != shots[2],
            "every shot bursts differently"
        );
        assert_ne!(look("pinata", 1), look("pinata", 2), "the pinata swings");
        assert_ne!(look("pinata", 2), look("pinata", 3), "and bursts");
        assert_ne!(look("ballonnen", 1), look("ballonnen", 2), "balloons bob");
        let fish: Vec<String> = (0..=3).map(|s| look("vijver", s)).collect();
        for (i, a) in fish.iter().enumerate() {
            assert!(!fish[i + 1..].contains(a), "the fish swim on after {i}");
        }
        assert_ne!(
            look("tuinkabouter", 1),
            look("tuinkabouter", 2),
            "the gnome waves"
        );
        assert_ne!(
            look("springkussen", 1),
            look("springkussen", 2),
            "the castle bounces"
        );
        for (key, shots) in [
            ("basketbalpaal", 3),
            ("voetbaldoel", 2),
            ("pingpongtafel", 3),
        ] {
            let all: Vec<String> = (0..=shots).map(|s| look(key, s)).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(
                    !all[i + 1..].contains(a),
                    "{key}: the ball moves on after {i}"
                );
            }
        }
        assert_ne!(look("boksbal", 1), look("boksbal", 2), "the bag swings");
        for (key, n) in [("telescoop", 3), ("robot", 3), ("wereldbol", 3)] {
            let all: Vec<String> = (0..=n).map(|s| look(key, s)).collect();
            for (i, a) in all.iter().enumerate() {
                assert!(!all[i + 1..].contains(a), "{key} moves on after {i}");
            }
        }
        assert_ne!(
            look("koelbox", 0),
            look("koelbox", 1),
            "the lid of the cool box opens"
        );
        let balls: Vec<String> = (0..=3).map(|s| look("strandbal", s)).collect();
        for (i, a) in balls.iter().enumerate() {
            assert!(
                !balls[i + 1..].contains(a),
                "the ball lies elsewhere after kick {i}"
            );
        }
        assert!(top(1) < 0.35, "folded, it is narrow");
    }

    #[test]
    fn every_colour_looks_different() {
        let look = |def: &ItemDef, state| -> Vec<String> {
            if is_flat(def) {
                let shape = flat_tile_shape(def, 2, 2, 0, 0, 0);
                vec![format!("{shape:?}")]
            } else if def.is_kleding() {
                vec![format!("{:?}", item_shape(def, 0, state))]
            } else {
                def_pieces(def, state)
                    .into_iter()
                    .flatten()
                    .map(|p| format!("{:?}", p.color))
                    .collect()
            }
        };
        let mut checked = 0;
        for def in catalogue().iter().filter(|d| d.colours > 0) {
            for state in [0, 1] {
                let mut seen = vec![look(def, state)];
                for n in 1..=def.colours {
                    let other = catalogue()
                        .get(&pixelplein_protocol::colour_key(&def.key, n))
                        .expect("the colour exists");
                    let looks = look(other, state);
                    assert!(
                        !seen.contains(&looks),
                        "{} colour {n} looks like another",
                        def.key
                    );
                    seen.push(looks);
                    checked += 1;
                }
            }
        }
        assert!(checked >= 8 * 4 * 2, "{checked}");
        // A colour keeps the item's shape: the same blocks, other paint.
        let chair = catalogue().get("stoel").expect("chair");
        let pink = catalogue().get("stoel#1").expect("pink chair");
        assert_eq!(
            item_shape(chair, 0, 0).triangle_count(),
            item_shape(pink, 0, 0).triangle_count()
        );
        assert_eq!(tint(WOOD, 0), WOOD, "colour 0 is the item's own");
    }

    #[test]
    fn a_gate_opens_while_someone_goes_through() {
        let def = catalogue().get("draaihekje").expect("a gate");
        assert!(def.one_way && !is_flat(def), "drawn standing, not as a mat");
        assert_ne!(
            format!("{:?}", def_pieces(def, 0)),
            format!("{:?}", def_pieces(def, 1)),
            "the arms swing open"
        );
    }

    #[test]
    fn a_chair_back_faces_away_from_where_you_look() {
        // Rotation 0 looks towards +y, so the back is at small y.
        let (_, y) = turn(0.5, 0.18, 1.0, 1.0, 0);
        assert!(y < 0.0);
        // Rotation 2 looks towards -x, so the back is at large x.
        let (x, _) = turn(0.5, 0.18, 1.0, 1.0, 2);
        assert!(x > 0.0);
    }

    /// The depths at which `def`, turned to `rot` on tile (3, 3), is drawn.
    fn piece_depths(key: &str, rot: u8) -> Vec<f32> {
        let def = catalogue().get(key).expect("in the catalogue");
        let item = Item {
            shape: def.shape(),
            pos: TilePos::new(3, 3),
            rot,
            z: 0,
        };
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        let mut meshes = world.remove_resource::<Assets<Mesh>>().expect("meshes");
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        spawn_item(
            &mut commands,
            &mut meshes,
            &Handle::default(),
            def,
            &item,
            0,
            0.0,
            SpulPiece,
        );
        queue.apply(&mut world);
        let mut query = world.query_filtered::<&Transform, With<SpulPiece>>();
        query.iter(&world).map(|t| t.translation.z).collect()
    }

    #[test]
    fn a_backrest_on_the_near_side_covers_who_sits_there() {
        let sitter = tile_translation(TilePos::new(3, 3), 0, layer::SITTER).z;
        // Back towards the viewer: the backrest is drawn over the sitter.
        for rot in [2, 4] {
            let depths = piece_depths("stoel", rot);
            assert!(
                depths.iter().any(|&z| z > sitter),
                "rot {rot}: {depths:?} all under {sitter}"
            );
        }
        // Low spul, such as a kruk, stays under the sitter all round.
        for rot in [0, 2, 4, 6] {
            let depths = piece_depths("kruk", rot);
            assert!(depths.iter().all(|&z| z < sitter), "rot {rot}: {depths:?}");
        }
        // Still under an avatar on the next row.
        let next = tile_translation(TilePos::new(4, 3), 0, layer::AVATAR).z;
        assert!(piece_depths("stoel", 4).iter().all(|&z| z < next));
    }

    #[test]
    fn items_in_front_are_drawn_later() {
        let def = catalogue().get("tafel").expect("table");
        let at = |x, y, z| Item {
            shape: def.shape(),
            pos: TilePos::new(x, y),
            rot: 0,
            z,
        };
        let back = item_translation(&at(1, 1, 0));
        let front = item_translation(&at(2, 1, 0));
        let stacked = item_translation(&at(1, 1, 3));
        assert!(front.z > back.z);
        assert!(stacked.z > back.z);
        // But below an avatar standing on the next row.
        let avatar = tile_translation(TilePos::new(3, 3), 0, layer::AVATAR);
        assert!(avatar.z > back.z);
    }
}
