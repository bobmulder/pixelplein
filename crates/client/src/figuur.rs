//! The avatar figure in the style "Grote koppen" (design 2.2): a big
//! block head with a face on its front, a short body, arms with hands and
//! legs with shoes, all boxes with three tones and one ink outline. A port
//! of `figure` in `design/stijl/ds_eng.py`.
//!
//! The figure faces eight ways. Along the diagonals of the grid it is drawn
//! as in the design board, facing the viewer's lower left, with the back
//! view and the mirror images for the other three. Straight up, down, left
//! and right on screen it is turned 45 degrees ([`View::Front`] and
//! [`View::Side`]): one side faces the viewer and the boxes are flat.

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

/// Where the water comes up to on a swimming figure, above its feet.
pub const WATERLINE: f32 = 14.0;

/// The ring of foam around a swimmer.
const FOAM: Color = Color::srgb(0.839, 0.949, 0.980);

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

/// The seven faces of design board 05.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Expression {
    Plain,
    Happy,
    Surprised,
    Sleepy,
    Wink,
    Sad,
    Angry,
}

impl Expression {
    pub const ALL: [Self; 7] = [
        Self::Plain,
        Self::Happy,
        Self::Surprised,
        Self::Wink,
        Self::Sad,
        Self::Angry,
        Self::Sleepy,
    ];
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
    /// In swimwear: bare arms and legs, swimming trunks in the top colour.
    pub swim: bool,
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
            swim: appearance.swim,
        }
    }
}

/// From which side the figure is seen. Avatars walk in eight directions;
/// the four diagonals of the grid use [`View::Diagonal`], the four
/// straight screen directions (down, up, left, right) the flat views, in
/// which the figure is turned 45 degrees so one side faces the viewer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    /// Facing the lower left; from behind the upper right.
    #[default]
    Diagonal,
    /// Facing the viewer; from behind facing straight away.
    Front,
    /// In profile, facing left; mirrored facing right.
    Side,
}

/// How the figure stands at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Frame {
    /// Which side of the figure the viewer sees.
    pub view: View,
    /// Seen from behind: no face, the back of the hair. Not in profile.
    pub back: bool,
    /// Mirrored: facing the lower right (or upper left from behind), or
    /// facing right in profile.
    pub mirror: bool,
    /// Walking: -1 or 1 puts one leg forward and the other back.
    pub step: i8,
    /// The right arm up, waving.
    pub wave: bool,
    /// Both arms up, dancing.
    pub arms_up: bool,
    /// The right arm stretched out forward, pointing.
    pub point: bool,
    /// Both arms forward to clap: `Some(true)` with the hands together.
    pub clap: Option<bool>,
    /// A face for a moment instead of the one of the look.
    pub face: Option<Expression>,
    /// What the right hand holds, from a fridge.
    pub snack: Option<Snack>,
    /// Standing, sitting or lying.
    pub posture: Posture,
    /// In the water: only what is above [`WATERLINE`] shows, with a ring
    /// of foam; `step` takes turns with the arms instead of the legs.
    pub swim: bool,
}

/// How the body is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Posture {
    #[default]
    Stand,
    /// Sitting with the hips `hip` pixels above the origin and `back`
    /// pixels behind it (towards the backrest), with the floor `floor`
    /// pixels above the origin (0 or below). The thighs go forward; the
    /// lower legs hang down if there is room, or lie on the floor.
    Sit { hip: i8, back: i8, floor: i8 },
    /// Lying on its back on `bed` turned `rot` (as spul), standing on the
    /// tile `dx`, `dy` from the bed's first tile. See [`lie_shape`].
    Lie { bed: Bed, rot: u8, dx: i8, dy: i8 },
}

/// What a figure lies on: each of one tile by two (a hangmat turned a
/// quarter), with the head end at the first tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Bed {
    /// A bed: the head on the pillow, the body on the mattress.
    #[default]
    Bed,
    /// A ligbed by the pool: on the striped cushion, the head just past
    /// the backrest.
    Ligbed,
    /// A ligstoel: on the striped cloth, the head just past the lowest
    /// step of the backrest.
    Ligstoel,
    /// A hangmat, two half steps high: in the dip of the cloth between
    /// the poles.
    Hangmat,
}

impl Bed {
    /// The top of the item (where the figure's origin is), the top of
    /// what the body lies on and of what the head lies on, in pixels above
    /// the floor, and where the crown of the head is (in tiles from the
    /// head end), as drawn in `spul.rs` and `spul_ds.rs`.
    fn measures(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Bed => (16.0, 14.0, 15.0, 0.12),
            Self::Ligbed => (16.0, 13.0, 13.0, 0.47),
            Self::Ligstoel => (16.0, 10.0, 10.0, 0.73),
            Self::Hangmat => (32.0, 17.0, 18.0, 0.32),
        }
    }
}

/// A box of the figure in its own pixels: `x` across, `y` forward (after
/// turning round for the back view), `h` up.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    x: (f32, f32),
    y: (f32, f32),
    h: (f32, f32),
    color: Color,
}

/// One design pixel sideways in a flat view, in screen pixels.
const FLAT: f32 = std::f32::consts::SQRT_2;

/// A point of a flat view (`lat` across the screen, `dep` towards the
/// viewer, both in figure pixels, `up` in screen pixels), `y` up.
fn flat_point(lat: f32, dep: f32, up: f32) -> Vec2 {
    Vec2::new((lat * FLAT).round(), (up - dep * FLAT / 2.0).round())
}

/// The same point in the design scripts' screen coordinates (`y` down),
/// for the pixels of the face.
fn flat_screen(lat: f32, dep: f32, up: f32) -> Vec2 {
    let p = flat_point(lat, dep, up);
    Vec2::new(p.x, -p.y)
}

/// A box in a flat view: `lat` across the screen, `dep` towards the
/// viewer, `h` up, all in figure pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flat {
    lat: (f32, f32),
    dep: (f32, f32),
    h: (f32, f32),
    color: Color,
}

impl Flat {
    fn of(part: &Part, view: View) -> Self {
        let (lat, dep) = match view {
            View::Side => ((-part.y.1, -part.y.0), part.x),
            _ => (part.x, part.y),
        };
        Self {
            lat,
            dep,
            h: part.h,
            color: part.color,
        }
    }

    /// Whether `self` (made as number `mine`) has to be drawn before
    /// `other` (number `theirs`). As `flat_must` in `design/stijl/ds_eng.py`.
    fn before(&self, other: &Self, mine: usize, theirs: usize) -> bool {
        const E: f32 = 1e-3;
        if self.h.1 <= other.h.0 + E {
            return true;
        }
        if other.h.1 <= self.h.0 + E {
            return false;
        }
        if self.dep.1 <= other.dep.0 + E {
            return true;
        }
        if other.dep.1 <= self.dep.0 + E {
            return false;
        }
        if self.lat.1 <= other.lat.0 + E || other.lat.1 <= self.lat.0 + E {
            return false;
        }
        if (self.dep.1 - other.dep.1).abs() <= 0.5 {
            return mine < theirs;
        }
        self.dep.1 < other.dep.1
    }

    /// The outline: the front and top together, one pixel bigger.
    fn grown(&self) -> [Vec2; 4] {
        let (a0, a1, d0, d1, h0, h1) = (
            self.lat.0, self.lat.1, self.dep.0, self.dep.1, self.h.0, self.h.1,
        );
        [
            flat_point(a0, d1, h0) + Vec2::new(-1.0, -1.0),
            flat_point(a1, d1, h0) + Vec2::new(1.0, -1.0),
            flat_point(a1, d0, h1) + Vec2::new(1.0, 1.0),
            flat_point(a0, d0, h1) + Vec2::new(-1.0, 1.0),
        ]
    }

    fn faces(&self, shape: &mut ShapeBuilder) {
        let (a0, a1, d0, d1, h0, h1) = (
            self.lat.0, self.lat.1, self.dep.0, self.dep.1, self.h.0, self.h.1,
        );
        let [top, front, _] = blok::tones(self.color);
        if h1 > h0 {
            shape.quad(
                flat_point(a0, d1, h0),
                flat_point(a1, d1, h0),
                flat_point(a1, d1, h1),
                flat_point(a0, d1, h1),
                front,
            );
        }
        shape.quad(
            flat_point(a0, d0, h1),
            flat_point(a1, d0, h1),
            flat_point(a1, d1, h1),
            flat_point(a0, d1, h1),
            top,
        );
    }
}

/// Where a raised arm goes: how far out beside the body, where it starts
/// forward, and how high the hand is above the shoulder. Along the grid
/// the head is seen corner first, so the arm reaches further out, and a
/// little back, to show beside it.
fn raised_arm(flat: bool, back: bool) -> (f32, f32, f32) {
    if flat {
        (4.0, -2.0, 7.0)
    } else if back {
        // Turned round before drawing: this is still behind.
        (8.0, 3.0, 13.0)
    } else {
        (8.0, -7.0, 13.0)
    }
}

/// The order to draw flat boxes in: as `flat_order` in the design script.
fn flat_order(boxes: &[Flat]) -> Vec<Flat> {
    let mut left: Vec<(usize, Flat)> = boxes.iter().copied().enumerate().collect();
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let next = (0..left.len())
            .find(|&i| {
                (0..left.len())
                    .all(|j| j == i || !left[j].1.before(&left[i].1, left[j].0, left[i].0))
            })
            .unwrap_or(0);
        out.push(left.remove(next).1);
    }
    out
}

/// The figure for `outfit` in `frame`, with its feet at the origin.
pub fn figure_shape(outfit: &Outfit, frame: Frame) -> ShapeBuilder {
    if let Posture::Lie { bed, rot, dx, dy } = frame.posture {
        return lie_shape(outfit, bed, rot, (dx, dy));
    }
    let view = frame.view;
    let flat = view != View::Diagonal;
    let side = view == View::Side;
    let back = frame.back && !side;
    let front = view == View::Front && !back;
    let step = f32::from(frame.step);
    let mut parts: Vec<Part> = Vec::new();
    let made = std::cell::Cell::new(0usize);
    // In the back view the front of the body (+y) is turned away.
    let mut cb = |x0: f32, x1: f32, ya: f32, yb: f32, h0: f32, h1: f32, c: Color| {
        let (y0, y1) = if back {
            (-ya.max(yb), -ya.min(yb))
        } else {
            (ya.min(yb), ya.max(yb))
        };
        made.set(made.get() + 1);
        parts.push(Part {
            x: (x0.min(x1), x0.max(x1)),
            y: (y0, y1),
            h: (h0.min(h1), h0.max(h1)),
            color: c,
        });
    };
    let (leg, tor, hd) = (LEG, TORSO, HEAD);
    let (tw, lw, aw, hw, hy) = (TORSO_HALF, LEG_WIDTH, ARM_WIDTH, HEAD_HALF_X, HEAD_HALF_Y);
    let (sk, tp) = (outfit.skin, outfit.top);
    let swimming = frame.swim;
    // Bare legs and feet in swimwear; in the water, no legs at all.
    let (trousers, shoes) = if outfit.swim {
        (sk, sk)
    } else {
        (TROUSERS, SHOES)
    };

    // Sitting moves everything above the legs: up or down to the seat,
    // and back towards the backrest.
    let (body_y, body_h) = match frame.posture {
        Posture::Sit { hip, back, floor } => {
            let (hip, back, floor) = (f32::from(hip), -f32::from(back), f32::from(floor));
            sit_legs(&mut cb, hip, back, floor);
            (back, hip - leg)
        }
        _ if swimming => (0.0, 0.0),
        _ => {
            for sx in [-1.0, 1.0] {
                let x0 = if sx < 0.0 { -0.5 - lw } else { 0.5 };
                let dy = step * sx * 2.5;
                cb(x0, x0 + lw, -3.0 + dy, 3.0 + dy, 3.0, leg, trousers);
                cb(x0, x0 + lw, -3.0 + dy, 4.5 + dy, 0.0, 3.0, shoes);
                if !outfit.swim {
                    cb(x0, x0 + lw, -3.0 + dy, 4.5 + dy, 0.0, 1.0, SOLE);
                }
            }
            if outfit.swim {
                cb(-tw - 0.3, tw + 0.3, -4.3, 4.3, leg - 3.0, leg + 1.0, tp);
            }
            (0.0, 0.0)
        }
    };
    let body_start = made.get();
    let torso_from = if swimming { WATERLINE } else { leg };
    cb(-tw, tw, -4.0, 4.0, torso_from, leg + tor, tp);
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
    if !back && outfit.pattern != Pattern::Dots && !outfit.swim {
        cb(-3.0, 3.0, 3.6, 4.4, leg + tor - 2.0, leg + tor, WHITE);
    }
    let shoulder = leg + tor;
    // Bare arms in swimwear.
    let tp = if outfit.swim { sk } else { tp };
    for sx in [-1.0, 1.0] {
        let x0 = if sx < 0.0 { -tw - aw } else { tw };
        // Swimming, the arms take turns: one comes up out of the water.
        let stroke = swimming && step != 0.0 && (step > 0.0) == (sx < 0.0);
        let raised = frame.arms_up || (frame.wave && sx > 0.0) || stroke;
        if swimming && !raised {
            // Under water up to the shoulder.
            cb(x0, x0 + aw, -2.0, 2.0, WATERLINE, shoulder, tp);
            continue;
        }
        let pointing = frame.point && sx > 0.0 && !raised;
        if let (Some(shut), false) = (frame.clap, raised) {
            // Both arms forward at belly height, under the big head: the
            // hands apart beside the body, or together in front of it.
            let (lo, hi) = (leg + 3.0, leg + 6.0);
            cb(x0, x0 + aw, -1.5, 2.5, lo, shoulder, tp);
            if shut {
                let (h0, h1) = if sx < 0.0 { (-3.0, 0.0) } else { (0.0, 3.0) };
                let (f0, f1) = if sx < 0.0 { (x0, h0) } else { (h1, x0 + aw) };
                cb(f0.min(f1), f0.max(f1), 2.5, 5.5, lo, hi, tp);
                cb(h0, h1, 4.0, 8.0, lo - 0.5, hi + 1.0, sk);
            } else {
                let (h0, h1) = if sx < 0.0 {
                    (x0 - 2.0, x0 + 1.0)
                } else {
                    (x0 + aw - 1.0, x0 + aw + 2.0)
                };
                cb(x0, x0 + aw, 2.5, 5.5, lo, hi, tp);
                cb(h0, h1, 4.0, 8.0, lo - 0.5, hi + 1.0, sk);
            }
        } else if pointing && side {
            // In profile: straight out in front, at shoulder height.
            let (lo, hi) = (shoulder - 3.0, shoulder);
            cb(x0, x0 + aw, -1.5, hy + 2.0, lo, hi, tp);
            cb(x0, x0 + aw, hy + 2.0, hy + 5.0, lo, hi, sk);
        } else if pointing {
            // Otherwise out to the side, where the big head does not hide
            // it.
            let (lo, hi) = (shoulder - 3.0, shoulder);
            cb(tw, tw + 11.0, -1.5, 1.5, lo, hi, tp);
            cb(tw + 11.0, tw + 14.0, -1.5, 1.5, lo, hi + 0.5, sk);
        } else if raised && side {
            // In profile a raised arm reaches forward and up, in front of
            // the face.
            cb(x0, x0 + aw, 2.0, hy + 4.0, shoulder - 3.0, shoulder, tp);
            cb(
                x0,
                x0 + aw,
                hy + 1.0,
                hy + 4.0,
                shoulder,
                shoulder + 7.0,
                tp,
            );
            cb(
                x0,
                x0 + aw,
                hy + 1.0,
                hy + 4.0,
                shoulder + 7.0,
                shoulder + 10.0,
                sk,
            );
        } else if raised {
            // From the front, the back or along the grid it goes out
            // sideways and up, next to the head: the big head would hide
            // an arm straight up.
            let (out, y0, up) = raised_arm(flat, back);
            let (a, b) = (tw + out, tw + aw + out);
            let (o0, o1, f0, f1) = if sx < 0.0 {
                (-b, -tw, -b, -a)
            } else {
                (tw, b, a, b)
            };
            cb(o0, o1, y0, y0 + 4.0, shoulder - 3.0, shoulder, tp);
            cb(f0, f1, y0, y0 + 4.0, shoulder, shoulder + up, tp);
            cb(f0, f1, y0, y0 + 4.0, shoulder + up, shoulder + up + 3.0, sk);
        } else {
            let dy = -step * sx * 2.0;
            cb(
                x0,
                x0 + aw,
                -2.0 + dy,
                2.0 + dy,
                shoulder - ARM,
                shoulder,
                tp,
            );
            cb(
                x0,
                x0 + aw,
                -2.0 + dy,
                2.0 + dy,
                shoulder - ARM - 3.0,
                shoulder - ARM,
                sk,
            );
        }
    }
    // Pointing or clapping puts the snack away for a moment.
    if let (Some(snack), false, None) = (frame.snack, frame.point, frame.clap) {
        // In the right hand, a little in front of it.
        let raised = frame.arms_up || frame.wave;
        if raised && !side {
            let (out, y0, up) = raised_arm(flat, back);
            let x0 = tw + out - 0.5;
            snack_boxes(&mut cb, snack, x0, x0 + aw + 1.0, y0 + 4.0, shoulder + up);
        } else {
            let hand = if raised {
                leg + tor + ARM - 1.0
            } else {
                leg + tor - ARM - 3.0
            };
            let dy = if raised { 0.0 } else { -step * 2.0 };
            let x0 = tw - 0.5;
            snack_boxes(&mut cb, snack, x0, x0 + aw + 1.0, 2.0 + dy, hand);
        }
    }
    let h0 = leg + tor;
    cb(-hw, hw, -hy, hy, h0, h0 + hd, sk);
    let hc = outfit.hair_colour;
    let top = h0 + hd;
    if back {
        // The back of the head is all hair. In the flat views it reaches
        // past the head, or the head would hide it.
        let ya = if flat { -hy - 0.5 } else { -hy + 1.0 };
        cb(
            -hw - 0.5,
            hw + 0.5,
            ya,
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
    if front {
        // Seen from the front: hair down the sides of the face.
        for a in [-hw - 0.5, hw - 1.5] {
            cb(
                a,
                a + 2.0,
                -hy - 0.5,
                hy + 0.5,
                h0 + hd * 0.5,
                top - 1.5,
                hc,
            );
        }
    }
    // In profile, hair at the near side stops behind the eye.
    let behind_eye = hy - 4.0;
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
            let reach = if side { behind_eye } else { hy + 0.6 };
            cb(hw - 3.0, hw + 0.5, -hy, reach, h0 + hd * 0.45, top, hc);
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
            if back || flat {
                let reach = if side { behind_eye } else { hy + 0.6 };
                cb(
                    hw - 2.0,
                    hw + 1.0,
                    -hy - 0.5,
                    reach,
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
            let reach = if side { behind_eye } else { hy - 2.0 };
            cb(
                -hw - 2.5,
                hw + 2.5,
                -hy - 2.5,
                reach,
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
    if side {
        // In profile the nose sticks out of the front of the head.
        cb(-1.0, 1.0, hy, hy + 1.5, h0 + hd * 0.36, h0 + hd * 0.46, sk);
    }
    let turned_y = if back { -body_y } else { body_y };
    for p in &mut parts[body_start..] {
        p.y = (p.y.0 + turned_y, p.y.1 + turned_y);
        p.h = (p.h.0 + body_h, p.h.1 + body_h);
    }
    let h0 = h0 + body_h;
    let expression = frame.face.unwrap_or(outfit.face);
    let mut shape = ShapeBuilder::new();
    let ring = blok::point(0.0, 0.0, WATERLINE);
    let (inner, outer) = (Vec2::new(11.0, 4.0), Vec2::new(15.0, 6.5));
    if swimming {
        // The back of the ring of foam, behind the swimmer.
        shape.arc_band(ring, inner, outer, 0.0, std::f32::consts::PI, FOAM);
    }
    if flat {
        let boxes: Vec<Flat> = parts.iter().map(|p| Flat::of(p, view)).collect();
        let ordered = flat_order(&boxes);
        for b in &ordered {
            shape.polygon(&b.grown(), INK);
        }
        for b in &ordered {
            b.faces(&mut shape);
        }
    } else {
        let boxes: Vec<Blok> = parts
            .iter()
            .map(|p| blok((p.x.0 * S, p.x.1 * S), (p.y.0 * S, p.y.1 * S), p.h, p.color))
            .collect();
        blok::draw_ordered(&mut shape, &boxes);
    }
    match view {
        _ if back => {}
        View::Diagonal => face(&mut shape, outfit, expression, h0, |x, up| {
            blok::screen(x * S, (HEAD_HALF_Y + body_y) * S, up)
        }),
        View::Front => face(&mut shape, outfit, expression, h0, |x, up| {
            flat_screen(x, HEAD_HALF_Y + body_y, up)
        }),
        View::Side => side_face(&mut shape, outfit, expression, h0, body_y),
    }
    if swimming {
        shape.arc_band(
            ring,
            inner,
            outer,
            std::f32::consts::PI,
            std::f32::consts::TAU,
            FOAM,
        );
    }
    if frame.mirror {
        shape.mirror_x();
    }
    shape
}

/// How an eye of a face is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Eye {
    Open,
    Shut,
    Happy,
    Big,
}

/// The eyes of `ex`: the left one (on the screen) and the right one. As
/// `ek` in `design/stijl/ds_eng.py`.
fn eyes_of(ex: Expression) -> (Eye, Eye) {
    match ex {
        Expression::Plain | Expression::Angry | Expression::Sad => (Eye::Open, Eye::Open),
        Expression::Happy => (Eye::Happy, Eye::Happy),
        Expression::Surprised => (Eye::Big, Eye::Big),
        Expression::Wink => (Eye::Open, Eye::Happy),
        Expression::Sleepy => (Eye::Shut, Eye::Shut),
    }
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

/// Eyes, brows, nose, mouth and cheeks on the front of the head; `at`
/// gives the screen point (`y` down) of a spot `x` pixels across the
/// front of the head and `up` pixels above the floor. As `face` in
/// `design/stijl/ds_eng.py`.
fn face(
    shape: &mut ShapeBuilder,
    outfit: &Outfit,
    ex: Expression,
    h0: f32,
    at: impl Fn(f32, f32) -> Vec2,
) {
    let sk = outfit.skin;
    let e1 = at(-EYE_SPREAD - 0.5, h0 + HEAD * 0.55);
    let e2 = at(EYE_SPREAD - 0.5, h0 + HEAD * 0.55);
    let mut px = |x: f32, y: f32, w: f32, h: f32, c: Color| pixels(shape, Vec2::new(x, y), w, h, c);
    let brow = shade(outfit.hair_colour, 0.3);
    let (left, right) = eyes_of(ex);
    for (i, (p, eye)) in [(e1, left), (e2, right)].into_iter().enumerate() {
        match eye {
            Eye::Open => {
                px(p.x - 2.0, p.y - 3.0, 4.0, 4.0, WHITE);
                px(p.x - 1.0, p.y - 2.0, 2.0, 3.0, INK);
                px(p.x - 1.0, p.y - 2.0, 1.0, 1.0, WHITE);
            }
            Eye::Shut => px(p.x - 2.0, p.y - 1.0, 4.0, 1.0, INK),
            Eye::Happy => {
                px(p.x - 1.0, p.y - 2.0, 2.0, 1.0, INK);
                px(p.x - 2.0, p.y - 1.0, 1.0, 1.0, INK);
                px(p.x + 1.0, p.y - 1.0, 1.0, 1.0, INK);
            }
            Eye::Big => {
                px(p.x - 2.0, p.y - 4.0, 4.0, 5.0, WHITE);
                px(p.x - 1.0, p.y - 3.0, 2.0, 4.0, INK);
                px(p.x - 1.0, p.y - 3.0, 1.0, 1.0, WHITE);
            }
        }
        // Brows slope down to the nose when angry, up when sad.
        let inward_down = match ex {
            Expression::Angry => Some(true),
            Expression::Sad => Some(false),
            _ => None,
        };
        match inward_down {
            Some(down) => {
                let (outer, inner) = if (i == 0) == down {
                    (p.x - 2.0, p.x + 1.0)
                } else {
                    (p.x + 1.0, p.x - 2.0)
                };
                px(outer, p.y - 6.0, 1.0, 1.0, brow);
                px(p.x - 1.0, p.y - 5.0, 2.0, 1.0, brow);
                px(inner, p.y - 4.0, 1.0, 1.0, brow);
            }
            None if ex == Expression::Surprised => px(p.x - 2.0, p.y - 7.0, 4.0, 1.0, brow),
            None => px(p.x - 2.0, p.y - 5.0, 4.0, 1.0, brow),
        }
        if ex != Expression::Angry {
            px(p.x - 3.0, p.y + 2.0, 2.0, 1.0, sk.mix(&BLUSH, 0.45));
        }
    }
    let nose = at(-0.5, h0 + HEAD * 0.4);
    px(nose.x, nose.y - 1.0, 1.0, 2.0, shade(sk, 0.22));
    let m = at(-0.5, h0 + HEAD * 0.24);
    let mc = shade(sk, 0.5);
    match ex {
        Expression::Happy | Expression::Wink => {
            px(m.x - 2.0, m.y - 1.0, 5.0, 2.0, MOUTH);
            px(m.x - 1.0, m.y - 1.0, 3.0, 1.0, WHITE);
        }
        Expression::Surprised => px(m.x - 1.0, m.y - 2.0, 2.0, 3.0, MOUTH),
        Expression::Sleepy => px(m.x, m.y, 2.0, 1.0, mc),
        Expression::Sad => {
            px(m.x - 2.0, m.y, 1.0, 1.0, mc);
            px(m.x - 1.0, m.y - 1.0, 3.0, 1.0, mc);
            px(m.x + 2.0, m.y, 1.0, 1.0, mc);
        }
        Expression::Angry => px(m.x - 2.0, m.y, 5.0, 1.0, mc),
        Expression::Plain => {
            px(m.x - 2.0, m.y - 1.0, 1.0, 1.0, mc);
            px(m.x - 1.0, m.y, 3.0, 1.0, mc);
            px(m.x + 2.0, m.y - 1.0, 1.0, 1.0, mc);
        }
    }
}

/// The legs of a sitting figure: thighs forward from the hips at `hip`,
/// which sit `back` pixels forward of the origin (negative: behind it),
/// and the lower legs hanging down to above the floor at `floor`, or
/// straight forward on the floor when there is no room to hang.
fn sit_legs(
    cb: &mut impl FnMut(f32, f32, f32, f32, f32, f32, Color),
    hip: f32,
    back: f32,
    floor: f32,
) {
    const SHIN: f32 = 6.0;
    let knee = hip - LEG_WIDTH;
    let hangs = knee - SHIN - 3.0 >= floor;
    for sx in [-1.0, 1.0] {
        let x0 = if sx < 0.0 { -0.5 - LEG_WIDTH } else { 0.5 };
        let x1 = x0 + LEG_WIDTH;
        let front = back + 9.0;
        cb(x0, x1, back - 2.0, front, knee, hip, TROUSERS);
        if hangs {
            let ankle = knee - SHIN;
            cb(x0, x1, front - 4.0, front, ankle, knee, TROUSERS);
            cb(x0, x1, front - 4.5, front + 1.5, ankle - 3.0, ankle, SHOES);
            cb(
                x0,
                x1,
                front - 4.5,
                front + 1.5,
                ankle - 3.0,
                ankle - 2.0,
                SOLE,
            );
        } else {
            cb(x0, x1, front, front + 5.0, knee, hip, TROUSERS);
            cb(x0, x1, front + 5.0, front + 7.0, knee, hip + 1.5, SHOES);
            cb(x0, x1, front + 7.0, front + 8.0, knee, hip + 1.5, SOLE);
        }
    }
}

/// The figure lying on its back on `bed` turned `rot`, its head on the
/// pillow and its feet towards the foot end, relative to the bed tile
/// `tile` (from the bed's first tile) it stands on. Built in the bed's own
/// measures (`u` across, `v` from the headboard, in tiles; heights in
/// pixels above the bed's foot) and turned like the bed, so it fits every
/// way the bed can stand. Hats come off in bed.
pub fn lie_shape(outfit: &Outfit, bed: Bed, rot: u8, tile: (i8, i8)) -> ShapeBuilder {
    const BED_W: f32 = 1.0;
    const BED_L: f32 = 2.0;
    let (bed_top, mattress, pillow, crown) = bed.measures();
    let px = |p: f32| p * S;
    let (hw, hl, hd) = (HEAD_HALF_X, HEAD, HEAD);
    let chin = crown + px(hl);
    let shoulders = chin;
    let hips = shoulders + px(TORSO);
    let mid = BED_W / 2.0;
    let (sk, tp, hc) = (outfit.skin, outfit.top, outfit.hair_colour);
    let face_up = pillow + hd;
    let mut parts: Vec<(f32, f32, f32, f32, f32, f32, Color)> = Vec::new();
    let mut add = |u0: f32, u1: f32, v0: f32, v1: f32, h0: f32, h1: f32, c: Color| {
        parts.push((u0, u1, v0, v1, h0, h1, c));
    };
    // Legs and shoes, toes up.
    for sx in [-1.0, 1.0] {
        let (a, b) = if sx < 0.0 {
            (mid - px(0.5 + LEG_WIDTH), mid - px(0.5))
        } else {
            (mid + px(0.5), mid + px(0.5 + LEG_WIDTH))
        };
        let ankle = hips + px(LEG - 3.0);
        add(a, b, hips, ankle, mattress, mattress + LEG_WIDTH, TROUSERS);
        add(
            a,
            b,
            ankle,
            ankle + px(3.0),
            mattress,
            mattress + 4.5,
            SHOES,
        );
        add(
            a,
            b,
            ankle + px(2.0),
            ankle + px(3.0),
            mattress,
            mattress + 4.5,
            SOLE,
        );
    }
    // The body, then the arms beside it with the hands at the hips.
    add(
        mid - px(TORSO_HALF),
        mid + px(TORSO_HALF),
        shoulders,
        hips,
        mattress,
        mattress + 8.0,
        tp,
    );
    if outfit.pattern == Pattern::Stripes {
        add(
            mid - px(TORSO_HALF),
            mid + px(TORSO_HALF),
            shoulders + px(TORSO * 0.4),
            shoulders + px(TORSO * 0.6),
            mattress,
            mattress + 8.05,
            WHITE,
        );
    }
    for sx in [-1.0, 1.0] {
        let (a, b) = if sx < 0.0 {
            (mid - px(TORSO_HALF + ARM_WIDTH), mid - px(TORSO_HALF))
        } else {
            (mid + px(TORSO_HALF), mid + px(TORSO_HALF + ARM_WIDTH))
        };
        let wrist = shoulders + px(ARM);
        add(a, b, shoulders, wrist, mattress, mattress + 4.0, tp);
        add(a, b, wrist, wrist + px(3.0), mattress, mattress + 4.0, sk);
    }
    // The head on the pillow, face up; the hair at the crown end.
    add(mid - px(hw), mid + px(hw), crown, chin, pillow, face_up, sk);
    add(
        mid - px(hw + 0.5),
        mid + px(hw + 0.5),
        crown - px(2.0),
        crown + px(3.5),
        pillow,
        face_up + 0.5,
        hc,
    );
    match outfit.hair {
        Hair::Long | Hair::Afro | Hair::Curls | Hair::High => add(
            mid - px(hw + 2.0),
            mid + px(hw + 2.0),
            crown - px(4.0),
            crown + px(1.0),
            mattress,
            face_up + 1.0,
            hc,
        ),
        Hair::Fringe | Hair::Side => add(
            mid - px(hw + 0.5),
            mid + px(hw + 0.5),
            crown + px(3.5),
            crown + px(6.0),
            face_up,
            face_up + 0.6,
            hc,
        ),
        _ => {}
    }
    // Hats come off in bed.
    // Turn as the bed is turned, then make the tile the figure stands on
    // the origin.
    let (tx, ty) = (f32::from(tile.0), f32::from(tile.1));
    let place = |u: f32, v: f32| {
        let (x, y) = turn(u, v, BED_W, BED_L, rot);
        (x - tx, y - ty)
    };
    let boxes: Vec<Blok> = parts
        .iter()
        .map(|&(u0, u1, v0, v1, h0, h1, c)| {
            let (ax, ay) = place(u0, v0);
            let (bx, by) = place(u1, v1);
            blok((ax, bx), (ay, by), (h0 - bed_top, h1 - bed_top), c)
        })
        .collect();
    let mut shape = ShapeBuilder::new();
    blok::draw(&mut shape, &boxes);
    // The face on top of the head: eyes, mouth and cheeks, looking up.
    let up = face_up - bed_top;
    let at = |u: f32, v: f32| {
        let (x, y) = place(u, v);
        blok::screen(x, y, up)
    };
    let eye_v = chin - px(HEAD * 0.55);
    let mut dot = |p: Vec2, w: f32, h: f32, c: Color| pixels(&mut shape, p, w, h, c);
    for side in [-1.0, 1.0] {
        let e = at(mid + px(side * EYE_SPREAD), eye_v);
        match outfit.face {
            Expression::Sleepy | Expression::Happy => dot(e - Vec2::new(2.0, 1.0), 4.0, 1.0, INK),
            _ => {
                dot(e - Vec2::new(2.0, 2.0), 4.0, 3.0, WHITE);
                dot(e - Vec2::new(1.0, 2.0), 2.0, 2.0, INK);
            }
        }
        dot(e + Vec2::new(-1.0, 2.0), 2.0, 1.0, sk.mix(&BLUSH, 0.45));
    }
    let m = at(mid, chin - px(HEAD * 0.24));
    match outfit.face {
        Expression::Happy => dot(m - Vec2::new(2.0, 1.0), 4.0, 2.0, MOUTH),
        Expression::Surprised => dot(m - Vec2::new(1.0, 1.0), 2.0, 2.0, MOUTH),
        _ => dot(m - Vec2::new(1.0, 0.0), 3.0, 1.0, shade(sk, 0.5)),
    }
    shape
}

/// Maps a point of the unturned bed (`u` across, `v` along, in tiles) to
/// tiles from its first tile's centre, for rotation `rot`: as `turn` in
/// `spul.rs`.
fn turn(u: f32, v: f32, w: f32, l: f32, rot: u8) -> (f32, f32) {
    let (x, y) = match rot {
        2 => (l - v, u),
        4 => (w - u, l - v),
        6 => (v, w - u),
        _ => (u, v),
    };
    (x - 0.5, y - 0.5)
}

/// The face in profile, facing left: one eye just behind the front of the
/// head, the mouth at the front edge and the cheek behind the eye. As
/// `side_face` in `design/stijl/ds_eng.py`.
fn side_face(shape: &mut ShapeBuilder, outfit: &Outfit, ex: Expression, h0: f32, body_y: f32) {
    let sk = outfit.skin;
    let (hx, hy) = (HEAD_HALF_X, HEAD_HALF_Y);
    let e = flat_screen(-(hy - 2.0 + body_y), hx, h0 + HEAD * 0.55);
    let m = flat_screen(-(hy - 1.0 + body_y), hx, h0 + HEAD * 0.24);
    let mut px = |x: f32, y: f32, w: f32, h: f32, c: Color| pixels(shape, Vec2::new(x, y), w, h, c);
    let brow = shade(outfit.hair_colour, 0.3);
    let mc = shade(sk, 0.5);
    // The eye seen is the one nearest: in profile a wink keeps it open.
    match eyes_of(ex).0 {
        Eye::Open => {
            px(e.x - 2.0, e.y - 3.0, 4.0, 4.0, WHITE);
            px(e.x - 2.0, e.y - 2.0, 2.0, 3.0, INK);
            px(e.x - 2.0, e.y - 2.0, 1.0, 1.0, WHITE);
        }
        Eye::Shut => px(e.x - 2.0, e.y - 1.0, 4.0, 1.0, INK),
        Eye::Happy => {
            px(e.x - 1.0, e.y - 2.0, 2.0, 1.0, INK);
            px(e.x - 2.0, e.y - 1.0, 1.0, 1.0, INK);
            px(e.x + 1.0, e.y - 1.0, 1.0, 1.0, INK);
        }
        Eye::Big => {
            px(e.x - 2.0, e.y - 4.0, 4.0, 5.0, WHITE);
            px(e.x - 2.0, e.y - 3.0, 2.0, 4.0, INK);
            px(e.x - 2.0, e.y - 3.0, 1.0, 1.0, WHITE);
        }
    }
    match ex {
        Expression::Angry => {
            px(e.x - 2.0, e.y - 5.0, 2.0, 1.0, brow);
            px(e.x, e.y - 6.0, 2.0, 1.0, brow);
        }
        Expression::Sad => {
            px(e.x - 2.0, e.y - 6.0, 2.0, 1.0, brow);
            px(e.x, e.y - 5.0, 2.0, 1.0, brow);
        }
        Expression::Surprised => px(e.x - 2.0, e.y - 7.0, 4.0, 1.0, brow),
        _ => px(e.x - 2.0, e.y - 5.0, 4.0, 1.0, brow),
    }
    match ex {
        Expression::Happy | Expression::Wink => {
            px(m.x - 1.0, m.y - 1.0, 3.0, 2.0, MOUTH);
            px(m.x - 1.0, m.y - 1.0, 2.0, 1.0, WHITE);
        }
        Expression::Surprised => px(m.x - 1.0, m.y - 2.0, 2.0, 3.0, MOUTH),
        Expression::Sad => {
            px(m.x - 1.0, m.y - 1.0, 1.0, 1.0, mc);
            px(m.x, m.y, 2.0, 1.0, mc);
        }
        Expression::Angry => px(m.x - 1.0, m.y, 3.0, 1.0, mc),
        Expression::Sleepy => px(m.x, m.y, 1.0, 1.0, mc),
        Expression::Plain => {
            px(m.x - 1.0, m.y, 2.0, 1.0, mc);
            px(m.x + 1.0, m.y - 1.0, 1.0, 1.0, mc);
        }
    }
    if ex != Expression::Angry {
        px(e.x + 2.0, e.y + 2.0, 2.0, 1.0, sk.mix(&BLUSH, 0.45));
    }
}

/// A little sign next to the head while an avatar makes a gesture: the
/// z's of a sleeper, an exclamation mark, a tear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Emote {
    /// Asleep: one, two or three z's (0, 1 or 2), growing.
    Zzz(u8),
    /// Surprised.
    Bang,
    /// Angry: a red mark.
    Anger,
    /// Sad: a tear.
    Drop,
    /// Dancing: a note.
    Note,
    /// Laughing.
    Haha,
}

const EMOTE_RED: Color = Color::srgb(0.886, 0.247, 0.247);
const EMOTE_BLUE: Color = Color::srgb(0.427, 0.722, 0.933);
const EMOTE_YELLOW: Color = Color::srgb(0.996, 0.835, 0.322);

/// Draws `rows` (`#` is a cell of two by two pixels) with its top left at
/// `at` (screen pixels, `y` down), in `fill` with an ink outline.
pub(crate) fn glyph(shape: &mut ShapeBuilder, rows: &[&str], at: Vec2, fill: Color) {
    let cells: Vec<Vec2> = rows
        .iter()
        .enumerate()
        .flat_map(|(y, row)| {
            row.bytes()
                .enumerate()
                .filter(|&(_, b)| b == b'#')
                .map(move |(x, _)| Vec2::new(x as f32, y as f32))
        })
        .collect();
    // Every cell is two pixels across, with a one pixel outline.
    for c in &cells {
        pixels(shape, at + *c * 2.0 - Vec2::ONE, 4.0, 4.0, INK);
    }
    for c in &cells {
        pixels(shape, at + *c * 2.0, 2.0, 2.0, fill);
    }
}

/// The shape of `emote`, its bottom left at the origin.
pub fn emote_shape(emote: Emote) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    let at = |x: f32, rows: usize| Vec2::new(x, -(rows as f32) * 2.0);
    match emote {
        Emote::Zzz(count) => {
            let small = ["####", "..#.", ".#..", "####"];
            let big = ["#####", "...#.", "..#..", ".#...", "#####"];
            glyph(&mut shape, &small, at(0.0, 4), WHITE);
            if count >= 1 {
                glyph(&mut shape, &small, at(10.0, 4) - Vec2::Y * 10.0, WHITE);
            }
            if count >= 2 {
                glyph(&mut shape, &big, at(20.0, 5) - Vec2::Y * 20.0, WHITE);
            }
        }
        Emote::Bang => {
            let rows = ["#", "#", "#", ".", "#"];
            glyph(&mut shape, &rows, at(0.0, rows.len()), EMOTE_YELLOW);
        }
        Emote::Anger => {
            let rows = [".#.#.", "##.##", ".....", "##.##", ".#.#."];
            glyph(&mut shape, &rows, at(0.0, rows.len()), EMOTE_RED);
        }
        Emote::Drop => {
            let rows = [".#.", ".#.", "###", "###", ".#."];
            glyph(&mut shape, &rows, at(0.0, rows.len()), EMOTE_BLUE);
        }
        Emote::Note => {
            let rows = ["..##", "..#.", "###.", "##.."];
            glyph(&mut shape, &rows, at(0.0, rows.len()), EMOTE_YELLOW);
        }
        Emote::Haha => {
            let rows = ["#.#.###", "###.#.#", "#.#.###", "#.#.#.#"];
            glyph(&mut shape, &rows, at(0.0, rows.len()), EMOTE_YELLOW);
        }
    }
    shape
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
    fn swimwear_and_swimming() {
        let dressed = Outfit::of(&Appearance::default());
        let swim = Outfit::of(&Appearance {
            swim: true,
            ..Appearance::default()
        });
        assert!(swim.swim && !dressed.swim);
        let standing = figure_shape(&swim, Frame::default());
        assert_ne!(
            standing.bounds(),
            None,
            "swimwear draws a whole figure on the side"
        );
        let in_water = figure_shape(
            &swim,
            Frame {
                swim: true,
                step: 1,
                ..Frame::default()
            },
        );
        let (low, _) = in_water.bounds().expect("drawn");
        let (low_standing, _) = standing.bounds().expect("drawn");
        assert!(
            low.y > low_standing.y,
            "no legs under the water: {low:?} {low_standing:?}"
        );
        // The arms take turns: the shape differs from one stroke to the next.
        let other = figure_shape(
            &swim,
            Frame {
                swim: true,
                step: -1,
                ..Frame::default()
            },
        );
        assert_ne!(
            format!("{:?}", in_water.bounds()),
            format!("{:?}", other.bounds()),
        );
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

    #[test]
    fn every_view_draws_every_look_and_pose() {
        let views = [View::Diagonal, View::Front, View::Side];
        for hat in Hat::ALL {
            for hair in Hair::ALL {
                let mut outfit = Outfit::of(&Appearance {
                    hat,
                    ..Appearance::default()
                });
                outfit.hair = hair;
                for view in views {
                    for back in [false, true] {
                        for (step, wave, arms_up) in [
                            (0, false, false),
                            (1, false, false),
                            (0, true, false),
                            (-1, false, true),
                        ] {
                            let frame = Frame {
                                view,
                                back,
                                step,
                                wave,
                                arms_up,
                                ..Frame::default()
                            };
                            let shape = figure_shape(&outfit, frame);
                            assert!(shape.triangle_count() > 40, "{frame:?}");
                            let (lo, hi) = shape.bounds().expect("drawn");
                            // Feet at the origin, the figure about as wide
                            // and tall in every view.
                            assert!(lo.y >= -12.0 && hi.y <= 70.0, "{frame:?} {lo} {hi}");
                            assert!(lo.x >= -32.0 && hi.x <= 32.0, "{frame:?} {lo} {hi}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_face_arm_and_sign_draws() {
        let outfit = Outfit::of(&Appearance::default());
        let plain = figure_shape(&outfit, Frame::default()).triangle_count();
        for view in [View::Diagonal, View::Front, View::Side] {
            for back in [false, true] {
                for (point, clap) in [(true, None), (false, Some(false)), (false, Some(true))] {
                    let frame = Frame {
                        view,
                        back,
                        point,
                        clap,
                        ..Frame::default()
                    };
                    let shape = figure_shape(&outfit, frame);
                    let (lo, hi) = shape.bounds().expect("drawn");
                    assert!(lo.x >= -40.0 && hi.x <= 40.0, "{frame:?} {lo} {hi}");
                }
                for face in Expression::ALL {
                    let frame = Frame {
                        view,
                        back,
                        face: Some(face),
                        ..Frame::default()
                    };
                    assert!(figure_shape(&outfit, frame).triangle_count() > 40);
                }
            }
        }
        // Each face looks different from the front.
        let faces: std::collections::HashSet<usize> = Expression::ALL
            .iter()
            .map(|&face| {
                let frame = Frame {
                    face: Some(face),
                    ..Frame::default()
                };
                let shape = figure_shape(&outfit, frame);
                shape
                    .triangles()
                    .map(|(t, c)| ((t[0].x + t[1].y * 3.0) * (c[0] + 2.0 * c[2])) as i64)
                    .sum::<i64>() as usize
            })
            .collect();
        assert_eq!(faces.len(), Expression::ALL.len());
        assert!(plain > 40);
        for emote in [
            Emote::Zzz(0),
            Emote::Zzz(2),
            Emote::Bang,
            Emote::Anger,
            Emote::Drop,
            Emote::Note,
            Emote::Haha,
        ] {
            let (lo, _) = emote_shape(emote).bounds().expect("drawn");
            assert!(lo.y >= -1.5, "{emote:?} starts at its foot");
        }
    }

    #[test]
    fn flat_views_draw_far_boxes_first() {
        let c = WHITE;
        let head = Flat {
            lat: (-10.0, 10.0),
            dep: (-9.5, 9.5),
            h: (21.0, 40.0),
            color: c,
        };
        // Hair set back into the head: behind it, though made after it.
        let hair = Flat {
            dep: (-10.0, 5.5),
            h: (27.0, 38.5),
            ..head
        };
        // A fringe over the forehead: in front, in the order made.
        let fringe = Flat {
            dep: (6.5, 10.1),
            h: (35.0, 42.0),
            ..head
        };
        let legs = Flat {
            dep: (-3.0, 5.5),
            h: (3.0, 9.0),
            ..head
        };
        let order = flat_order(&[head, hair, fringe, legs]);
        assert_eq!(order, vec![legs, hair, head, fringe]);
    }

    #[test]
    fn a_profile_shows_one_eye_and_the_front_shows_two() {
        let outfit = Outfit::of(&Appearance::default());
        let count = |view| {
            figure_shape(
                &outfit,
                Frame {
                    view,
                    ..Frame::default()
                },
            )
            .triangle_count()
        };
        assert!(count(View::Side) < count(View::Front));
        // Mirrored is the same figure.
        let side = figure_shape(
            &outfit,
            Frame {
                view: View::Side,
                mirror: true,
                ..Frame::default()
            },
        );
        assert_eq!(side.triangle_count(), count(View::Side));
    }

    #[test]
    fn sitting_and_lying_draw_every_way() {
        let outfit = Outfit::of(&Appearance::default());
        let seats = [
            Posture::Sit {
                hip: 3,
                back: 4,
                floor: -16,
            },
            Posture::Sit {
                hip: 4,
                back: 0,
                floor: 0,
            },
        ];
        let standing = figure_shape(&outfit, Frame::default())
            .bounds()
            .expect("drawn");
        for posture in seats {
            for view in [View::Diagonal, View::Front, View::Side] {
                for back in [false, true] {
                    let shape = figure_shape(
                        &outfit,
                        Frame {
                            view,
                            back,
                            posture,
                            ..Frame::default()
                        },
                    );
                    let (_, hi) = shape.bounds().expect("drawn");
                    // Sitting is lower than standing.
                    assert!(hi.y < standing.1.y, "{posture:?} {view:?}");
                }
            }
        }
        for (bed, rot) in [Bed::Bed, Bed::Ligbed, Bed::Ligstoel, Bed::Hangmat]
            .into_iter()
            .flat_map(|bed| [0, 2, 4, 6].map(|rot| (bed, rot)))
        {
            for tile in [(0, 0), (0, 1), (1, 0)] {
                let shape = lie_shape(&outfit, bed, rot, tile);
                assert!(shape.triangle_count() > 40);
                let (lo, hi) = shape.bounds().expect("drawn");
                // Lying on a bed of two tiles: never further away than
                // the bed reaches, and low.
                assert!(hi.y - lo.y < 90.0, "{bed:?} {rot} {tile:?}");
                assert!(lo.x > -110.0 && hi.x < 110.0, "{bed:?} {rot} {tile:?}");
            }
        }
        // Lying with the bed turned the other way is a different picture.
        assert_ne!(
            lie_shape(&outfit, Bed::Bed, 0, (0, 0)).bounds(),
            lie_shape(&outfit, Bed::Bed, 2, (0, 0)).bounds()
        );
        // On a ligbed the head lies further down, past the backrest.
        assert_ne!(
            lie_shape(&outfit, Bed::Bed, 0, (0, 0)).bounds(),
            lie_shape(&outfit, Bed::Ligbed, 0, (0, 0)).bounds()
        );
    }
}
