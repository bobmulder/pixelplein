//! The avatar figure in the style "Grote koppen" (design 2.2): a big
//! block head with a face on its front, a short body, arms with hands and
//! legs with shoes, all boxes with three tones and one ink outline. A port
//! of `figure` in `design/stijl/ds_eng.py`.
//!
//! The figure faces the viewer's lower left. The other three directions
//! are the back view and the two mirror images.

use bevy::color::{Color, Mix};
use bevy::math::Vec2;
use pixelplein_protocol::{Appearance, Eyes, Hat, Pattern, Snack};

use crate::blok::{self, Blok, INK, blok, pixels, shade};
use crate::palette;
use crate::shape::ShapeBuilder;

/// One design pixel across, in tiles.
const S: f32 = 1.0 / 32.0;

/// Body measures in pixels (design board 03).
const LEG: f32 = 9.0;
const TORSO: f32 = 12.0;
const HEAD: f32 = 19.0;
const TORSO_HALF: f32 = 6.5;
const LEG_WIDTH: f32 = 4.0;
const ARM_WIDTH: f32 = 3.0;
const ARM: f32 = 9.0;
const HEAD_HALF_X: f32 = 10.0;
const HEAD_HALF_Y: f32 = HEAD / 2.0;
const EYE_SPREAD: f32 = 3.5;

/// Height of the top of the hair above the feet.
pub const HAIR_TOP: f32 = LEG + TORSO + HEAD + 2.0;

const WHITE: Color = Color::srgb(1.0, 1.0, 1.0);
const SOLE: Color = Color::srgb(0.965, 0.949, 0.918);
const SHOES: Color = Color::srgb(0.227, 0.208, 0.314);
const TROUSERS: Color = Color::srgb(0.290, 0.290, 0.541);
const MOUTH: Color = Color::srgb(0.478, 0.165, 0.227);
const BLUSH: Color = Color::srgb(0.941, 0.478, 0.478);
const GOLD: Color = Color::srgb(0.878, 0.690, 0.251);
const GEM: Color = Color::srgb(0.847, 0.353, 0.251);
const METAL: Color = Color::srgb(0.227, 0.208, 0.314);

/// The hair styles of design board 04.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hair {
    Short,
    Fringe,
    Side,
    Long,
    Bun,
    Ponytail,
    High,
    Afro,
    Curls,
}

impl Hair {
    pub const ALL: [Self; 9] = [
        Self::Short,
        Self::Fringe,
        Self::Side,
        Self::Long,
        Self::Bun,
        Self::Ponytail,
        Self::High,
        Self::Afro,
        Self::Curls,
    ];
}

/// Hair colours, from dark brown to blond.
pub const HAIR_COLOURS: [Color; 8] = [
    Color::srgb(0.353, 0.227, 0.157),
    Color::srgb(0.141, 0.125, 0.180),
    Color::srgb(0.478, 0.180, 0.133),
    Color::srgb(0.941, 0.722, 0.251),
    Color::srgb(0.227, 0.165, 0.125),
    Color::srgb(0.690, 0.353, 0.188),
    Color::srgb(0.180, 0.125, 0.094),
    Color::srgb(0.541, 0.353, 0.188),
];

/// The faces of design board 05.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Expression {
    Plain,
    Happy,
    Surprised,
    Sleepy,
}

/// Everything the figure is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outfit {
    pub skin: Color,
    pub top: Color,
    pub hair: Hair,
    pub hair_colour: Color,
    pub hat: Hat,
    pub hat_colour: Color,
    pub pattern: Pattern,
    pub face: Expression,
}

impl Outfit {
    /// The outfit for `appearance`. The protocol has no hair yet, so the
    /// style and colour follow from the rest of the look: the same look
    /// always has the same hair.
    pub fn of(appearance: &Appearance) -> Self {
        let pattern_index = Pattern::ALL
            .iter()
            .position(|p| *p == appearance.pattern)
            .unwrap_or(0);
        let eyes_index = Eyes::ALL
            .iter()
            .position(|e| *e == appearance.eyes)
            .unwrap_or(0);
        let mix = usize::from(appearance.skin) * 7
            + usize::from(appearance.body) * 3
            + pattern_index * 5
            + eyes_index * 2;
        let body = usize::from(appearance.body);
        Self {
            skin: palette::SKIN_TONES[usize::from(appearance.skin) % palette::SKIN_TONES.len()],
            top: palette::BODY_COLOURS[body % palette::BODY_COLOURS.len()],
            hair: Hair::ALL[mix % Hair::ALL.len()],
            hair_colour: HAIR_COLOURS
                [(mix / 3 + usize::from(appearance.skin)) % HAIR_COLOURS.len()],
            hat: appearance.hat,
            hat_colour: match appearance.hat {
                Hat::Crown => GOLD,
                Hat::Headphones => METAL,
                _ => palette::BODY_COLOURS[(body + 3) % palette::BODY_COLOURS.len()],
            },
            pattern: appearance.pattern,
            face: match appearance.eyes {
                Eyes::Dots => Expression::Plain,
                Eyes::Round => Expression::Surprised,
                Eyes::Sleepy => Expression::Sleepy,
                Eyes::Happy => Expression::Happy,
            },
        }
    }
}

/// How the figure stands at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Frame {
    /// Seen from behind: no face, the back of the hair.
    pub back: bool,
    /// Mirrored: facing the lower right (or upper left from behind).
    pub mirror: bool,
    /// Walking: -1 or 1 puts one leg forward and the other back.
    pub step: i8,
    /// The right arm up, waving.
    pub wave: bool,
    /// Both arms up, dancing.
    pub arms_up: bool,
    /// What the right hand holds, from a fridge.
    pub snack: Option<Snack>,
}

/// The figure for `outfit` in `frame`, with its feet at the origin.
pub fn figure_shape(outfit: &Outfit, frame: Frame) -> ShapeBuilder {
    let mut boxes = Vec::new();
    let back = frame.back;
    let step = f32::from(frame.step);
    // In the back view the front of the body (+y) is turned away.
    let mut cb = |x0: f32, x1: f32, ya: f32, yb: f32, h0: f32, h1: f32, c: Color| {
        let (y0, y1) = if back { (-yb, -ya) } else { (ya, yb) };
        boxes.push(blok((x0 * S, x1 * S), (y0 * S, y1 * S), (h0, h1), c));
    };
    let (leg, tor, hd) = (LEG, TORSO, HEAD);
    let (tw, lw, aw, hw, hy) = (TORSO_HALF, LEG_WIDTH, ARM_WIDTH, HEAD_HALF_X, HEAD_HALF_Y);
    let (sk, tp) = (outfit.skin, outfit.top);

    for sx in [-1.0, 1.0] {
        let x0 = if sx < 0.0 { -0.5 - lw } else { 0.5 };
        let dy = step * sx * 2.5;
        cb(x0, x0 + lw, -3.0 + dy, 3.0 + dy, 3.0, leg, TROUSERS);
        cb(x0, x0 + lw, -3.0 + dy, 4.5 + dy, 0.0, 3.0, SHOES);
        cb(x0, x0 + lw, -3.0 + dy, 4.5 + dy, 0.0, 1.0, SOLE);
    }
    cb(-tw, tw, -4.0, 4.0, leg, leg + tor, tp);
    match outfit.pattern {
        Pattern::Plain => {}
        Pattern::Stripes => cb(
            -tw,
            tw,
            -4.05,
            4.05,
            leg + tor * 0.4,
            leg + tor * 0.6,
            WHITE,
        ),
        Pattern::Dots => {
            if !back {
                cb(
                    2.0,
                    5.0,
                    4.0,
                    4.4,
                    leg + tor * 0.45,
                    leg + tor * 0.7,
                    shade(tp, 0.15),
                );
                for hh in [0.3, 0.6] {
                    cb(
                        -0.5,
                        0.5,
                        4.0,
                        4.3,
                        leg + tor * hh,
                        leg + tor * hh + 1.0,
                        WHITE,
                    );
                }
            }
        }
    }
    if !back && outfit.pattern != Pattern::Dots {
        cb(-3.0, 3.0, 3.6, 4.4, leg + tor - 2.0, leg + tor, WHITE);
    }
    for sx in [-1.0, 1.0] {
        let x0 = if sx < 0.0 { -tw - aw } else { tw };
        let raised = frame.arms_up || (frame.wave && sx > 0.0);
        if raised {
            cb(
                x0,
                x0 + aw,
                -2.0,
                2.0,
                leg + tor - 1.0,
                leg + tor + ARM - 1.0,
                tp,
            );
            cb(
                x0,
                x0 + aw,
                -2.0,
                2.0,
                leg + tor + ARM - 1.0,
                leg + tor + ARM + 2.0,
                sk,
            );
        } else {
            let dy = -step * sx * 2.0;
            cb(
                x0,
                x0 + aw,
                -2.0 + dy,
                2.0 + dy,
                leg + tor - ARM,
                leg + tor,
                tp,
            );
            cb(
                x0,
                x0 + aw,
                -2.0 + dy,
                2.0 + dy,
                leg + tor - ARM - 3.0,
                leg + tor - ARM,
                sk,
            );
        }
    }
    if let Some(snack) = frame.snack {
        // In the right hand, a little in front of it.
        let raised = frame.arms_up || frame.wave;
        let hand = if raised {
            leg + tor + ARM - 1.0
        } else {
            leg + tor - ARM - 3.0
        };
        let dy = if raised { 0.0 } else { -step * 2.0 };
        let x0 = tw - 0.5;
        snack_boxes(&mut cb, snack, x0, x0 + aw + 1.0, 2.0 + dy, hand);
    }
    let h0 = leg + tor;
    cb(-hw, hw, -hy, hy, h0, h0 + hd, sk);
    let hc = outfit.hair_colour;
    let top = h0 + hd;
    if back {
        cb(
            -hw - 0.5,
            hw + 0.5,
            -hy + 1.0,
            hy + 0.5,
            h0 + hd * 0.3,
            top - 1.5,
            hc,
        );
    } else {
        cb(
            -hw - 0.5,
            hw + 0.5,
            -hy - 0.5,
            hy - 4.0,
            h0 + hd * 0.35,
            top - 1.5,
            hc,
        );
    }
    let cap = |cb: &mut dyn FnMut(f32, f32, f32, f32, f32, f32, Color)| {
        cb(
            -hw - 0.5,
            hw + 0.5,
            -hy - 0.5,
            hy + 0.5,
            top - 1.5,
            top + 2.0,
            hc,
        );
    };
    cap(&mut cb);
    match outfit.hair {
        Hair::Short => {}
        Hair::Fringe if !back => cb(
            -hw - 0.5,
            hw + 0.5,
            hy - 3.0,
            hy + 0.6,
            top - 5.0,
            top + 2.0,
            hc,
        ),
        Hair::Side if !back => {
            cb(
                -hw - 0.5,
                hw + 0.5,
                hy - 4.0,
                hy + 0.6,
                top - 4.0,
                top + 2.0,
                hc,
            );
            cb(hw - 3.0, hw + 0.5, -hy, hy + 0.6, h0 + hd * 0.45, top, hc);
        }
        Hair::Long => {
            cb(
                -hw - 1.0,
                -hw + 2.0,
                -hy - 0.5,
                hy + 0.6,
                h0 + hd * 0.05,
                top - 1.5,
                hc,
            );
            if back {
                cb(
                    hw - 2.0,
                    hw + 1.0,
                    -hy - 0.5,
                    hy + 0.6,
                    h0 + hd * 0.05,
                    top - 1.5,
                    hc,
                );
            }
            cap(&mut cb);
        }
        Hair::Bun => cb(-3.0, 3.0, -4.0, 2.0, top + 2.0, top + 7.0, hc),
        Hair::High => cb(
            -hw - 0.5,
            hw + 0.5,
            -hy - 0.5,
            hy + 0.5,
            top - 1.5,
            top + 6.0,
            hc,
        ),
        Hair::Afro => {
            cb(
                -hw - 2.5,
                hw + 2.5,
                -hy - 2.5,
                hy - 2.0,
                h0 + hd * 0.3,
                top + 6.0,
                hc,
            );
            cb(
                -hw - 2.5,
                hw + 2.5,
                -hy - 2.5,
                hy + 1.0,
                top - 1.0,
                top + 6.0,
                hc,
            );
        }
        Hair::Ponytail => cb(
            -2.0,
            2.0,
            -hy - 4.0,
            -hy - 0.5,
            h0 + hd * 0.15,
            h0 + hd * 0.75,
            hc,
        ),
        Hair::Curls => {
            for (i, (a, b)) in [(-hw - 1.0, -hw + 4.0), (-2.0, 3.0), (hw - 4.0, hw + 1.0)]
                .into_iter()
                .enumerate()
            {
                let extra = if i % 2 == 1 { 2.0 } else { 0.0 };
                cb(a, b, -hy - 1.0, hy + 1.0, top + 1.0, top + 4.0 + extra, hc);
            }
        }
        _ => {}
    }
    let c = outfit.hat_colour;
    match outfit.hat {
        Hat::None => {}
        Hat::Cap => {
            cb(
                -hw - 0.5,
                hw + 0.5,
                -hy - 0.5,
                hy + 0.5,
                top - 1.0,
                top + 4.0,
                c,
            );
            cb(-hw, hw, hy, hy + 5.0, top - 1.0, top, shade(c, 0.1));
        }
        Hat::Beanie => {
            cb(
                -hw - 0.6,
                hw + 0.6,
                -hy - 0.6,
                hy + 0.6,
                top - 3.0,
                top - 0.5,
                WHITE,
            );
            cb(
                -hw - 0.3,
                hw + 0.3,
                -hy - 0.3,
                hy + 0.3,
                top - 0.5,
                top + 5.0,
                c,
            );
            cb(-2.0, 2.0, -2.0, 2.0, top + 5.0, top + 9.0, WHITE);
        }
        Hat::Crown => {
            // A ring around the top of the head, open so the hair shows:
            // the two walls at the back first, then the two at the front.
            let (x0, x1, y0, y1, t) = (-hw - 0.5, hw + 0.5, -hy - 0.5, hy + 0.5, 1.5);
            cb(x0, x1, y0, y0 + t, top - 1.0, top + 3.0, c);
            cb(x0, x0 + t, y0, y1, top - 1.0, top + 3.0, c);
            cb(x1 - t, x1, y0, y1, top - 1.0, top + 3.0, c);
            cb(x0, x1, y1 - t, y1, top - 1.0, top + 3.0, c);
            for a in [-hw - 0.5, hw - 2.5] {
                for b in [-hy - 0.5, hy - 2.5] {
                    cb(a, a + 3.0, b, b + 3.0, top + 3.0, top + 6.0, c);
                }
            }
            if !back {
                cb(-1.5, 1.5, hy + 0.5, hy + 0.9, top, top + 2.0, GEM);
            }
        }
        Hat::Headphones => {
            cb(
                -hw - 1.0,
                -hw + 0.5,
                -2.0,
                2.0,
                h0 + hd * 0.45,
                h0 + hd * 0.75,
                c,
            );
            cb(
                hw - 0.5,
                hw + 1.0,
                -2.0,
                2.0,
                h0 + hd * 0.45,
                h0 + hd * 0.75,
                c,
            );
            cb(-hw - 1.0, hw + 1.0, -1.0, 1.0, top + 2.0, top + 3.5, c);
        }
    }
    let mut shape = ShapeBuilder::new();
    draw_in_order(&mut shape, &boxes);
    if !back {
        face(&mut shape, outfit, h0);
    }
    if frame.mirror {
        shape.mirror_x();
    }
    shape
}

/// The boxes of `snack` held in a hand from `x0` to `x1`, in front of `y`,
/// with the bottom of the hand at height `hand`.
fn snack_boxes(
    cb: &mut dyn FnMut(f32, f32, f32, f32, f32, f32, Color),
    snack: Snack,
    x0: f32,
    x1: f32,
    y: f32,
    hand: f32,
) {
    let c = |rgb: u32| Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    let (mid, y1) = ((x0 + x1) / 2.0, y + 3.0);
    match snack {
        Snack::Cola => {
            cb(x0, x1, y, y1, hand - 1.0, hand + 6.0, c(0xD83A3A));
            cb(x0, x1, y, y1 + 0.1, hand + 2.0, hand + 3.0, WHITE);
            cb(x0, x1, y, y1, hand + 6.0, hand + 6.5, c(0xC8C0B0));
        }
        Snack::Appelsap => {
            cb(x0, x1, y, y1, hand - 1.0, hand + 7.0, c(0xFFD84A));
            cb(x0, x1, y, y1 + 0.1, hand + 1.0, hand + 4.0, c(0x4AC07A));
            cb(
                mid - 0.5,
                mid + 0.5,
                y + 1.0,
                y + 2.0,
                hand + 7.0,
                hand + 9.0,
                WHITE,
            );
        }
        Snack::Ijsje => {
            cb(
                mid - 1.0,
                mid + 1.0,
                y + 0.5,
                y1 - 0.5,
                hand - 2.0,
                hand + 3.0,
                c(0xD8A060),
            );
            cb(
                x0 - 0.5,
                x1 + 0.5,
                y - 0.5,
                y1 + 0.5,
                hand + 3.0,
                hand + 7.0,
                c(0xFF8AA8),
            );
        }
        Snack::Kaas => {
            cb(
                x0 - 1.0,
                x1 + 1.0,
                y,
                y1,
                hand + 1.0,
                hand + 4.0,
                c(0xFFD84A),
            );
            cb(
                x0,
                x0 + 1.0,
                y,
                y1 + 0.1,
                hand + 2.0,
                hand + 3.0,
                c(0xE0B030),
            );
        }
        Snack::Appel => {
            cb(
                x0 - 0.5,
                x1 + 0.5,
                y - 0.5,
                y1 + 0.5,
                hand,
                hand + 5.0,
                c(0xE04848),
            );
            cb(
                mid - 0.5,
                mid + 0.5,
                y + 1.0,
                y + 2.0,
                hand + 5.0,
                hand + 7.0,
                c(0x6B4430),
            );
            cb(
                mid + 0.5,
                mid + 2.0,
                y + 1.0,
                y + 2.0,
                hand + 6.0,
                hand + 7.0,
                c(0x4AC07A),
            );
        }
    }
}

/// Like [`blok::draw`], but in the order given: the figure is built up
/// like the design script, later boxes over earlier ones.
fn draw_in_order(shape: &mut ShapeBuilder, boxes: &[Blok]) {
    blok::draw_ordered(shape, boxes);
}

/// Eyes, brows, nose, mouth and cheeks on the front of the head.
fn face(shape: &mut ShapeBuilder, outfit: &Outfit, h0: f32) {
    let fy = HEAD_HALF_Y * S;
    let sk = outfit.skin;
    let at = |x: f32, up: f32| blok::screen(x * S, fy, up);
    let e1 = at(-EYE_SPREAD - 0.5, h0 + HEAD * 0.55);
    let e2 = at(EYE_SPREAD - 0.5, h0 + HEAD * 0.55);
    let mut px = |x: f32, y: f32, w: f32, h: f32, c: Color| pixels(shape, Vec2::new(x, y), w, h, c);
    for p in [e1, e2] {
        match outfit.face {
            Expression::Plain => {
                px(p.x - 2.0, p.y - 3.0, 4.0, 4.0, WHITE);
                px(p.x - 1.0, p.y - 2.0, 2.0, 3.0, INK);
                px(p.x - 1.0, p.y - 2.0, 1.0, 1.0, WHITE);
            }
            Expression::Sleepy => px(p.x - 2.0, p.y - 1.0, 4.0, 1.0, INK),
            Expression::Happy => {
                px(p.x - 1.0, p.y - 2.0, 2.0, 1.0, INK);
                px(p.x - 2.0, p.y - 1.0, 1.0, 1.0, INK);
                px(p.x + 1.0, p.y - 1.0, 1.0, 1.0, INK);
            }
            Expression::Surprised => {
                px(p.x - 2.0, p.y - 4.0, 4.0, 5.0, WHITE);
                px(p.x - 1.0, p.y - 3.0, 2.0, 4.0, INK);
                px(p.x - 1.0, p.y - 3.0, 1.0, 1.0, WHITE);
            }
        }
        let brow = shade(outfit.hair_colour, 0.3);
        if outfit.face == Expression::Surprised {
            px(p.x - 2.0, p.y - 7.0, 4.0, 1.0, brow);
        } else {
            px(p.x - 2.0, p.y - 5.0, 4.0, 1.0, brow);
        }
        px(p.x - 3.0, p.y + 2.0, 2.0, 1.0, sk.mix(&BLUSH, 0.45));
    }
    let nose = at(-0.5, h0 + HEAD * 0.4);
    px(nose.x, nose.y - 1.0, 1.0, 2.0, shade(sk, 0.22));
    let m = at(-0.5, h0 + HEAD * 0.24);
    let mc = shade(sk, 0.5);
    match outfit.face {
        Expression::Happy => {
            px(m.x - 2.0, m.y - 1.0, 5.0, 2.0, MOUTH);
            px(m.x - 1.0, m.y - 1.0, 3.0, 1.0, WHITE);
        }
        Expression::Surprised => px(m.x - 1.0, m.y - 2.0, 2.0, 3.0, MOUTH),
        Expression::Sleepy => px(m.x, m.y, 2.0, 1.0, mc),
        Expression::Plain => {
            px(m.x - 2.0, m.y - 1.0, 1.0, 1.0, mc);
            px(m.x - 1.0, m.y, 3.0, 1.0, mc);
            px(m.x + 2.0, m.y - 1.0, 1.0, 1.0, mc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_and_frame_draws() {
        for hat in Hat::ALL {
            for pattern in Pattern::ALL {
                for eyes in Eyes::ALL {
                    let look = Appearance {
                        hat,
                        pattern,
                        eyes,
                        ..Appearance::default()
                    };
                    let outfit = Outfit::of(&look);
                    for back in [false, true] {
                        let frame = Frame {
                            back,
                            ..Frame::default()
                        };
                        assert!(figure_shape(&outfit, frame).triangle_count() > 40);
                    }
                }
            }
        }
    }

    #[test]
    fn every_hair_style_draws_and_looks_vary() {
        let mut outfit = Outfit::of(&Appearance::default());
        let mut counts = Vec::new();
        for hair in Hair::ALL {
            outfit.hair = hair;
            counts.push(figure_shape(&outfit, Frame::default()).triangle_count());
        }
        counts.sort_unstable();
        counts.dedup();
        assert!(counts.len() >= 3, "{counts:?}");
        let styles: std::collections::HashSet<_> = (0..60)
            .map(|seed| format!("{:?}", Outfit::of(&Appearance::from_seed(seed)).hair))
            .collect();
        assert!(styles.len() >= 6, "{styles:?}");
    }

    #[test]
    fn a_hand_can_hold_every_snack() {
        let outfit = Outfit::of(&Appearance::default());
        let empty = figure_shape(&outfit, Frame::default()).triangle_count();
        let mut seen = Vec::new();
        for snack in Snack::ALL {
            for wave in [false, true] {
                let frame = Frame {
                    snack: Some(snack),
                    wave,
                    ..Frame::default()
                };
                let shape = figure_shape(&outfit, frame);
                assert!(shape.triangle_count() > empty, "{snack:?} shows");
                if !wave {
                    seen.push(format!("{shape:?}"));
                }
            }
        }
        seen.dedup();
        assert_eq!(seen.len(), Snack::ALL.len(), "every snack looks its own");
    }

    #[test]
    fn the_back_has_no_face_and_steps_move_the_legs() {
        let outfit = Outfit::of(&Appearance::default());
        let front = figure_shape(&outfit, Frame::default()).triangle_count();
        let back = figure_shape(
            &outfit,
            Frame {
                back: true,
                ..Frame::default()
            },
        )
        .triangle_count();
        assert!(back < front);
        let walking = figure_shape(
            &outfit,
            Frame {
                step: 1,
                ..Frame::default()
            },
        );
        assert_eq!(walking.triangle_count(), front);
    }
}
