//! Pictures of avatars for the panels: the big preview in the
//! Uiterlijk editor and the small examples on its choices. The figure is
//! drawn with the same code that draws it in a plek ([`crate::figuur`]),
//! then painted on the CPU into a small image in flat colours, like the
//! pictures of spul ([`crate::icoon`]). A UI node shows it at a whole
//! number of screen pixels per pixel, so it stays pixel art.

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, Direction};

use crate::avatar::Facing;
use crate::figuur::{Frame, Outfit, figure_shape};
use crate::icoon::{paint_window, pixel_image};
use crate::palette;
use crate::render::diamond;
use crate::shape::ShapeBuilder;

/// What part of the figure a picture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Crop {
    /// The whole figure on a floor tile: the preview.
    Stage,
    /// The whole figure, small: the examples of skin, colour and pattern.
    Body,
    /// The head with what is on it: the examples of hats and eyes.
    Head,
    /// The middle of the figure: the examples of shirts and jackets.
    Romp,
    /// The legs and feet: the examples of trousers, dresses and shoes.
    Benen,
}

impl Crop {
    /// Size of the picture in its own pixels.
    pub fn size(self) -> UVec2 {
        match self {
            Self::Stage => UVec2::new(72, 80),
            Self::Body => UVec2::new(56, 68),
            Self::Head => UVec2::new(56, 44),
            Self::Romp => UVec2::new(56, 36),
            Self::Benen => UVec2::new(56, 28),
        }
    }

    /// The world point in the middle of the picture; the feet stand at
    /// the origin.
    fn centre(self) -> Vec2 {
        match self {
            Self::Stage => Vec2::new(0.0, 20.0),
            Self::Body => Vec2::new(0.0, 26.0),
            Self::Head => Vec2::new(0.0, 39.0),
            Self::Romp => Vec2::new(0.0, 15.0),
            Self::Benen => Vec2::new(0.0, 6.0),
        }
    }
}

/// The figure of `appearance` looking `facing`, standing still at the
/// origin, with a floor tile under it for [`Crop::Stage`].
pub fn look_shape(appearance: &Appearance, facing: Direction, crop: Crop) -> ShapeBuilder {
    let (view, back, mirror) = Facing(facing).drawn();
    let frame = Frame {
        view,
        back,
        mirror,
        ..Frame::default()
    };
    let figure = figure_shape(&Outfit::of(appearance), frame);
    let mut shape = ShapeBuilder::new();
    if crop == Crop::Stage {
        let floor = palette::floor_colours(0);
        let [top, right, bottom, left] = diamond(1.0);
        // A rim of ink around the tile, two pixels wide at the sides.
        shape.quad(
            top + Vec2::Y,
            right + Vec2::X * 2.0,
            bottom - Vec2::Y,
            left - Vec2::X * 2.0,
            palette::INK,
        );
        let at = |u: f32, v: f32| top + (right - top) * u + (left - top) * v;
        for (i, (u, v)) in [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)]
            .into_iter()
            .enumerate()
        {
            shape.quad(
                at(u, v),
                at(u + 0.5, v),
                at(u + 0.5, v + 0.5),
                at(u, v + 0.5),
                if i == 0 || i == 3 {
                    floor.top
                } else {
                    floor.checker
                },
            );
        }
        shape.polygon(&shadow(), palette::darker(floor.top, 0.18));
    }
    shape.append(&figure, Vec2::ZERO);
    shape
}

/// The shadow under the feet, as an octagon of about the avatar's shadow.
fn shadow() -> Vec<Vec2> {
    (0..12)
        .map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            Vec2::new(a.cos() * 14.0, a.sin() * 5.0)
        })
        .collect()
}

/// The RGBA bytes of a picture of `appearance`.
pub fn paint_look(appearance: &Appearance, facing: Direction, crop: Crop) -> Vec<u8> {
    paint_window(
        &look_shape(appearance, facing, crop),
        crop.size(),
        crop.centre(),
        1.0,
    )
}

/// A picture of `appearance` as an image.
pub fn look_image(appearance: &Appearance, facing: Direction, crop: Crop) -> Image {
    pixel_image(crop.size(), paint_look(appearance, facing, crop))
}

/// The eight ways the preview turns through, clockwise on screen from
/// the way the figure is drawn on the design board.
pub const TURNS: [Direction; 8] = [
    Direction::SouthWest,
    Direction::West,
    Direction::NorthWest,
    Direction::North,
    Direction::NorthEast,
    Direction::East,
    Direction::SouthEast,
    Direction::South,
];

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::Hat;

    fn opaque_rows(bytes: &[u8], size: UVec2) -> (u32, u32) {
        let row_has = |y: u32| (0..size.x).any(|x| bytes[((y * size.x + x) * 4 + 3) as usize] > 0);
        let first = (0..size.y).find(|&y| row_has(y)).unwrap_or(size.y);
        let last = (0..size.y).rev().find(|&y| row_has(y)).unwrap_or(0);
        (first, last)
    }

    fn opaque_columns(bytes: &[u8], size: UVec2) -> (u32, u32) {
        let column_has =
            |x: u32| (0..size.y).any(|y| bytes[((y * size.x + x) * 4 + 3) as usize] > 0);
        let first = (0..size.x).find(|&x| column_has(x)).unwrap_or(size.x);
        let last = (0..size.x).rev().find(|&x| column_has(x)).unwrap_or(0);
        (first, last)
    }

    #[test]
    fn every_look_fits_in_its_picture_from_every_side() {
        // A crown or headphones reach highest and widest.
        for hat in Hat::ALL {
            let look = Appearance {
                hat,
                ..Appearance::default()
            };
            for facing in TURNS {
                for crop in [Crop::Stage, Crop::Body] {
                    let size = crop.size();
                    let bytes = paint_look(&look, facing, crop);
                    let (top, bottom) = opaque_rows(&bytes, size);
                    let (left, right) = opaque_columns(&bytes, size);
                    assert!(top > 0, "{hat:?} {facing:?} {crop:?}: top cut off");
                    assert!(
                        left > 0 && right < size.x - 1,
                        "{hat:?} {facing:?} {crop:?}: side"
                    );
                    if crop == Crop::Body {
                        assert!(bottom < size.y - 1, "{hat:?} {facing:?}: feet cut off");
                    }
                }
                let size = Crop::Head.size();
                let (top, _) = opaque_rows(&paint_look(&look, facing, Crop::Head), size);
                assert!(top > 0, "{hat:?} {facing:?}: head cut off");
            }
        }
    }

    #[test]
    fn a_new_hat_changes_the_picture() {
        let plain = Appearance::default();
        let crowned = Appearance {
            hat: Hat::Crown,
            ..plain
        };
        for crop in [Crop::Stage, Crop::Head] {
            assert_ne!(
                paint_look(&plain, Direction::SouthWest, crop),
                paint_look(&crowned, Direction::SouthWest, crop)
            );
        }
    }

    /// Writes the pictures as raw RGBA to `$PORTRET_DIR`, to look at them.
    #[test]
    #[ignore = "writes files; for looking at the pictures by hand"]
    fn write_pictures() {
        use pixelplein_protocol::{Eyes, Pattern};
        let Ok(dir) = std::env::var("PORTRET_DIR") else {
            return;
        };
        let write = |name: String, look: &Appearance, facing: Direction, crop: Crop| {
            let size = crop.size();
            let path = format!("{dir}/{name}-{}x{}.rgba", size.x, size.y);
            std::fs::write(path, paint_look(look, facing, crop)).expect("write");
        };
        let base = Appearance {
            skin: 2,
            body: 3,
            pattern: Pattern::Stripes,
            ..Appearance::default()
        };
        for (t, facing) in TURNS.into_iter().enumerate() {
            write(format!("stage-{t}"), &base, facing, Crop::Stage);
        }
        let sw = Direction::SouthWest;
        for skin in 0..pixelplein_protocol::SKIN_TONES {
            write(
                format!("skin-{skin}"),
                &Appearance { skin, ..base },
                sw,
                Crop::Body,
            );
        }
        for body in 0..pixelplein_protocol::BODY_COLOURS {
            write(
                format!("body-{body}"),
                &Appearance { body, ..base },
                sw,
                Crop::Body,
            );
        }
        for (i, pattern) in Pattern::ALL.into_iter().enumerate() {
            write(
                format!("pattern-{i}"),
                &Appearance { pattern, ..base },
                sw,
                Crop::Body,
            );
        }
        for (i, hat) in Hat::ALL.into_iter().enumerate() {
            write(
                format!("hat-{i}"),
                &Appearance { hat, ..base },
                sw,
                Crop::Head,
            );
        }
        for (i, eyes) in Eyes::ALL.into_iter().enumerate() {
            write(
                format!("eyes-{i}"),
                &Appearance { eyes, ..base },
                sw,
                Crop::Head,
            );
        }
        use pixelplein_protocol::kleding::{Stuk, Vak, kleding};
        for k in kleding().iter() {
            let mut look = base;
            look.kleding.set(k.vak(), Some(Stuk { id: k.id, kleur: 0 }));
            let crop = match k.vak() {
                Vak::Hoofd => Crop::Head,
                Vak::Boven | Vak::Jas | Vak::Extra => Crop::Romp,
                Vak::Onder | Vak::Schoenen => Crop::Benen,
            };
            write(format!("stuk-{}", k.id), &look, sw, crop);
        }
    }
}
