//! The building block of the style "Grote koppen" (design 2.2): every
//! figure, piece of spul and detail is a box on the isometric grid with
//! three flat tones (top light, left the colour itself, right in shadow)
//! and one ink outline around the silhouette of the whole thing.
//!
//! This is a port of the scripts in `design/stijl/` that draw the design
//! system, so the game and the style guide look the same pixel for pixel.

use bevy::color::{Color, Hsla, Mix, Srgba};
use bevy::math::Vec2;

use crate::shape::ShapeBuilder;

/// Ink: outlines, eyes and small dark details. Never pure black.
pub const INK: Color = Color::srgb(0.169, 0.137, 0.251);

/// How far the top face moves towards warm white.
pub const TOP: f32 = 0.28;
/// How far the right face moves towards cool plum.
pub const SIDE: f32 = 0.34;

/// Half a tile, in pixels.
const HALF_W: f32 = 32.0;
const HALF_H: f32 = 16.0;

/// Moves hue `from` (degrees) part of the way to `to`, the short way round.
fn hue_towards(from: f32, to: f32, amount: f32) -> f32 {
    let d = (to - from + 540.0).rem_euclid(360.0) - 180.0;
    (from + d * amount).rem_euclid(360.0)
}

/// A highlight of `color`: lighter, a little warmer, a little less
/// saturated.
pub fn light(color: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    let base: Srgba = color.into();
    let hsl: Hsla = base.into();
    Color::from(Srgba::from(Hsla::new(
        hue_towards(hsl.hue, 47.0, amount * 0.35),
        hsl.saturation * (1.0 - amount * 0.15),
        hsl.lightness + (0.97 - hsl.lightness) * amount,
        base.alpha,
    )))
}

/// A shadow of `color`: mixed towards a deep plum of its own family.
pub fn shade(color: Color, amount: f32) -> Color {
    let base: Srgba = color.into();
    let hsl: Hsla = base.into();
    let target: Srgba = Hsla::new(
        hue_towards(hsl.hue, 259.2, 0.35),
        hsl.saturation.clamp(0.25, 0.55),
        0.14,
        base.alpha,
    )
    .into();
    Color::from(base.mix(&target, amount.clamp(0.0, 1.0)))
}

/// The three tones of a box of `color`: top, left and right face.
pub fn tones(color: Color) -> [Color; 3] {
    [light(color, TOP), color, shade(color, SIDE)]
}

/// A point `x`, `y` tiles from the origin and `up` pixels above the floor,
/// rounded to whole pixels as the design scripts do.
pub fn point(x: f32, y: f32, up: f32) -> Vec2 {
    Vec2::new(((x - y) * HALF_W).round(), (-(x + y) * HALF_H + up).round())
}

/// A box: `x` and `y` in tiles, `h` in pixels above the floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blok {
    pub x: (f32, f32),
    pub y: (f32, f32),
    pub h: (f32, f32),
    pub color: Color,
}

/// A box, with its corners in any order.
pub fn blok(x: (f32, f32), y: (f32, f32), h: (f32, f32), color: Color) -> Blok {
    Blok {
        x: (x.0.min(x.1), x.0.max(x.1)),
        y: (y.0.min(y.1), y.0.max(y.1)),
        h: (h.0.min(h.1), h.0.max(h.1)),
        color,
    }
}

impl Blok {
    /// Whether `self` has to be drawn before `other`: it lies wholly
    /// behind it along one axis (further from the viewer, or below it).
    fn behind(&self, other: &Self) -> bool {
        const E: f32 = 1e-4;
        self.x.1 <= other.x.0 + E || self.y.1 <= other.y.0 + E || self.h.1 <= other.h.0 + E
    }

    /// The silhouette, six corners clockwise from the bottom left.
    fn silhouette(&self) -> [Vec2; 6] {
        let (x0, x1, y0, y1, h0, h1) = (self.x.0, self.x.1, self.y.0, self.y.1, self.h.0, self.h.1);
        [
            point(x0, y1, h0),
            point(x1, y1, h0),
            point(x1, y0, h0),
            point(x1, y0, h1),
            point(x0, y0, h1),
            point(x0, y1, h1),
        ]
    }

    /// The silhouette pushed out by one pixel, for the outline.
    fn grown(&self) -> [Vec2; 6] {
        let corners = self.silhouette();
        let centre = corners.iter().copied().sum::<Vec2>() / 6.0;
        corners.map(|p| {
            let dx = if p.x > centre.x + 0.5 {
                1.0
            } else if p.x < centre.x - 0.5 {
                -1.0
            } else {
                0.0
            };
            let dy = if p.y < centre.y { -1.0 } else { 1.0 };
            p + Vec2::new(dx, dy)
        })
    }

    fn faces(&self, shape: &mut ShapeBuilder) {
        let (x0, x1, y0, y1, h0, h1) = (self.x.0, self.x.1, self.y.0, self.y.1, self.h.0, self.h.1);
        let [top, left, right] = tones(self.color);
        if h1 > h0 {
            shape.quad(
                point(x0, y1, h0),
                point(x1, y1, h0),
                point(x1, y1, h1),
                point(x0, y1, h1),
                left,
            );
            shape.quad(
                point(x1, y1, h0),
                point(x1, y0, h0),
                point(x1, y0, h1),
                point(x1, y1, h1),
                right,
            );
        }
        shape.quad(
            point(x0, y0, h1),
            point(x1, y0, h1),
            point(x1, y1, h1),
            point(x0, y1, h1),
            top,
        );
    }
}

/// Puts `boxes` in the order they have to be drawn in: a box that lies
/// behind or below another comes first; boxes that touch keep the order
/// they were given in.
pub fn painter_order(boxes: &[Blok]) -> Vec<Blok> {
    let mut left: Vec<Blok> = boxes.to_vec();
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        // The first box that nothing left has to come before.
        let next = (0..left.len())
            .find(|&i| {
                (0..left.len()).all(|j| {
                    j == i || !left[j].behind(&left[i]) || left[i].behind(&left[j]) && j > i
                })
            })
            .unwrap_or(0);
        out.push(left.remove(next));
    }
    out
}

/// Draws a group of boxes: first one ink outline around all of them, then
/// their faces from back to front. Draw a group per layer that should have
/// its own outline, such as the things standing on a table.
pub fn draw(shape: &mut ShapeBuilder, group: &[Blok]) {
    let ordered = painter_order(group);
    for b in &ordered {
        shape.polygon(&b.grown(), INK);
    }
    for b in &ordered {
        b.faces(shape);
    }
}

/// Draws `boxes` in the order given, later ones over earlier ones, with
/// one outline around all of them. For figures, which are built up like
/// the design script draws them.
pub fn draw_ordered(shape: &mut ShapeBuilder, boxes: &[Blok]) {
    for b in boxes {
        shape.polygon(&b.grown(), INK);
    }
    for b in boxes {
        b.faces(shape);
    }
}

/// Fills `w` by `h` pixels whose top left pixel is `at` in the design
/// scripts' screen coordinates (`y` grows downwards from the origin).
pub fn pixels(shape: &mut ShapeBuilder, at: Vec2, w: f32, h: f32, color: Color) {
    let (x, y) = (at.x, -at.y);
    shape.quad(
        Vec2::new(x, y),
        Vec2::new(x + w, y),
        Vec2::new(x + w, y - h),
        Vec2::new(x, y - h),
        color,
    );
}

/// A point in the design scripts' screen coordinates: `y` grows downwards.
pub fn screen(x: f32, y: f32, up: f32) -> Vec2 {
    let p = point(x, y, up);
    Vec2::new(p.x, -p.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(color: Color) -> String {
        let c = Srgba::from(color);
        format!(
            "#{:02X}{:02X}{:02X}",
            (c.red * 255.0).round() as u8,
            (c.green * 255.0).round() as u8,
            (c.blue * 255.0).round() as u8
        )
    }

    #[test]
    fn tones_match_the_design_system() {
        // From design/stijl/ds/tones.json: the palette board of the guide.
        let blue = Color::srgb_u8(0x3A, 0x6A, 0xB0);
        let [top, left, right] = tones(blue);
        assert_eq!(hex(left), "#3A6AB0");
        assert!(
            hex(top) == "#68ABCB" || hex(top) == "#68ABCC",
            "{}",
            hex(top)
        );
        // Python rounds the mix per channel; one step off is the same tone.
        let close = |a: Color, b: Color| {
            let (a, b) = (Srgba::from(a), Srgba::from(b));
            (a.red - b.red).abs() < 1.5 / 255.0
                && (a.green - b.green).abs() < 1.5 / 255.0
                && (a.blue - b.blue).abs() < 1.5 / 255.0
        };
        assert!(
            close(right, Color::srgb_u8(0x2C, 0x4E, 0x87)),
            "{}",
            hex(right)
        );
    }

    #[test]
    fn boxes_behind_come_first() {
        let back = blok((0.0, 1.0), (0.0, 0.2), (0.0, 30.0), INK);
        let seat = blok((0.0, 1.0), (0.2, 1.0), (0.0, 10.0), INK);
        let cushion = blok((0.2, 0.8), (0.3, 0.9), (10.0, 14.0), INK);
        let order = painter_order(&[cushion, seat, back]);
        let pos = |b: &Blok| order.iter().position(|o| o == b).unwrap_or(9);
        assert!(pos(&seat) < pos(&cushion));
        // The backrest is behind the seat along y.
        assert!(pos(&back) < pos(&seat));
    }
}
