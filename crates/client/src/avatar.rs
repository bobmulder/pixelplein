//! The avatars (design 2.2, style "Grote koppen"): block figures with a
//! big head, drawn by [`crate::figuur`] from each avatar's [`Appearance`].
//! They appear on [`AvatarAppeared`], glide from tile to tile on
//! [`AvatarStepped`] in the time the server takes for the step (a diagonal
//! step longer than a straight one, see [`step_secs`]), turn to where they walk and
//! put one leg in front of the other on the way. Gestures change the
//! frame: a raised arm to wave, both arms up and a hop to dance, lower to
//! sit, a jump, clapping hands, a pointing arm, and a face for a moment
//! (laughing, a wink, surprised, sad, angry). A sleeper shuts its eyes and
//! z's rise next to its head. Wie op een trampoline stilstaat, springt
//! vanzelf, en de mat veert mee (zie [`trampoline_hop`]); onder de douche
//! loopt het water en in bad komt er schuim, alleen als je erin staat of
//! ligt. Figures move in
//! whole pixels, so the pixel grid stays still.

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::PI;

use bevy::prelude::*;
use pixelplein_protocol::{
    Appearance, Direction, DiveMove, GestureKind, Snack, TRAMPOLINE, split_colour,
};
use pixelplein_world::{Height, TilePos};

use crate::figuur::{self, Bed, Emote, Expression, Frame, Outfit, Posture, View};
use crate::iso::{layer, row_depth, tile_translation};
use crate::palette;
use crate::render::WATER_SINK;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarGone, AvatarHeld, AvatarRestyled, AvatarStepped,
    CurrentRoom, RoomSpul, TICK_SECONDS,
};

/// Seconds of one jump on a trampoline, from the mat up and back.
const HOP_SECONDS: f32 = 0.8;
/// How high a jump on a trampoline goes, in pixels.
const HOP_HEIGHT: f32 = 16.0;
/// How far the mat of a trampoline gives way under who lands, in pixels
/// (as far as the pressed mat in [`crate::spul`] goes down).
const MAT_SAG: f32 = 4.0;
/// Seconds before a jump on a trampoline is at full height: wie er net
/// op stapt, begint met een klein sprongetje.
const HOP_RAMP: f32 = 0.4;

/// How high in its jump everyone on a trampoline is at `now` seconds,
/// from 0 (on the mat) to 1 (at the top). Everyone jumps on the same
/// beat, so the mat can go with all of them.
pub fn trampoline_hop(now: f32) -> f32 {
    (now / HOP_SECONDS * PI).sin().abs()
}

/// What the mat of a trampoline shows while someone jumps on it, `hop`
/// into the jump: pressed down (1) on landing, sprung back (2) in the air.
pub fn trampoline_mat(hop: f32) -> u8 {
    if hop < 0.25 { 1 } else { 2 }
}

/// Spul that only does something while someone is on it or in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Erop {
    /// You jump on it, and the mat goes with you.
    Trampoline,
    /// You stand in it, and the water runs.
    Douche,
    /// You lie in it, with foam and the tap running.
    Bad,
}

impl Erop {
    fn of(key: &str) -> Option<Self> {
        match split_colour(key).0 {
            TRAMPOLINE => Some(Self::Trampoline),
            "douche" => Some(Self::Douche),
            "bad" => Some(Self::Bad),
            _ => None,
        }
    }
}

/// The spul on top at `tile` that does something while someone is on it.
fn erop_at(spul: &RoomSpul, tile: TilePos) -> Option<(u64, Erop)> {
    let (id, _) = spul.furniture.top_at(tile, None)?;
    Erop::of(spul.defs.get(&id)?).map(|kind| (id, kind))
}

/// Standing in a shower: drawn between its back walls and its glass front,
/// as whoever sits on spul is.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InDouche(pub bool);

/// Jumping on a trampoline: seconds since the avatar came to stand on it,
/// or `None` when it does not stand on one.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct Springt(pub Option<f32>);

impl Springt {
    /// How far the avatar is lifted at `now`, and whether it is in the air
    /// (arms up).
    pub fn lift(&self, now: f32) -> Option<(f32, bool)> {
        let on = self.0?;
        let hop = trampoline_hop(now);
        let full = (on / HOP_RAMP).min(1.0);
        Some(((hop * HOP_HEIGHT - MAT_SAG) * full, hop > 0.5))
    }
}

/// How high the avatar bobs during a step, in pixels.
const BOB_HEIGHT: f32 = 2.0;
/// Height of the top of the head (with a hat) above the avatar's feet.
pub const HEAD_TOP: f32 = figuur::HAIR_TOP + 8.0;
/// Height of the name label's baseline above the avatar's feet.
pub const LABEL_HEIGHT: f32 = HEAD_TOP + 5.0;
/// How long a wave lasts, in seconds.
pub const WAVE_SECONDS: f32 = 2.0;
/// Where a sign next to the head starts: right of the head, at the
/// height of the eyes.
const EMOTE_AT: Vec2 = Vec2::new(17.0, figuur::HAIR_TOP - 6.0);

/// Rijdt op een paard, met de heupen zoveel pixels boven de vloer (de rug
/// van het paard). Gezet uit [`crate::dieren::RoomDieren`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpPaard(pub Option<i8>);

/// Hoe hoog de rijder boven het paard getekend wordt: over het paard en
/// zijn naam, onder de rij ervoor.
const OVER_PAARD: f32 = 0.08;

/// An avatar on screen, for the avatar with this id in the room.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarView {
    pub id: u32,
}

/// The avatar's name, for chat balloons.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct AvatarName(pub String);

/// How the avatar looks. Changing it redraws the figure.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look(pub Appearance);

/// The gestures the avatar is making, and for how long.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct Gesture {
    /// A lasting gesture: dancing or sitting.
    pub kind: Option<GestureKind>,
    /// Seconds since it started.
    pub time: f32,
    /// A brief gesture on top of it (waving, a face), until it is over.
    pub brief: Option<GestureKind>,
    /// Seconds since the brief gesture started.
    pub brief_time: f32,
    /// Asleep.
    pub asleep: bool,
}

/// How long a brief gesture lasts, in seconds.
pub fn brief_seconds(kind: GestureKind) -> f32 {
    match kind {
        GestureKind::Wave => WAVE_SECONDS,
        GestureKind::Jump => 1.2,
        GestureKind::Wink => 1.5,
        GestureKind::Clap | GestureKind::Point | GestureKind::Surprised => 2.0,
        GestureKind::Laugh | GestureKind::Angry => 2.5,
        GestureKind::Sad => 3.0,
        GestureKind::Throw => 1.0,
        GestureKind::Punch => 0.8,
        GestureKind::Dance | GestureKind::Sit | GestureKind::Sleep => 0.0,
    }
}

impl Gesture {
    /// Lasting `kind` from the start, asleep or not.
    pub fn starting(kind: Option<GestureKind>, asleep: bool) -> Self {
        Self {
            kind,
            asleep,
            ..Self::default()
        }
    }

    /// Takes in a gesture the server sent: `None` ends dancing or sitting,
    /// `Sleep` falls asleep (and stops dancing), anything else wakes up.
    pub fn apply(&mut self, kind: Option<GestureKind>) {
        match kind {
            Some(GestureKind::Sleep) => {
                self.asleep = true;
                self.brief = None;
                if self.kind == Some(GestureKind::Dance) {
                    self.kind = None;
                }
            }
            Some(k) if k.is_brief() => {
                self.asleep = false;
                self.brief = Some(k);
                self.brief_time = 0.0;
            }
            lasting => {
                self.asleep = false;
                if self.kind != lasting {
                    self.kind = lasting;
                    self.time = 0.0;
                }
            }
        }
    }

    /// Lets `dt` seconds pass; a brief gesture ends when its time is up.
    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        self.brief_time += dt;
        if let Some(brief) = self.brief
            && self.brief_time >= brief_seconds(brief)
        {
            self.brief = None;
        }
    }
}

/// What the avatar holds, taken from a fridge.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Holding(pub Option<Snack>);

/// The step the avatar is drawing: from one translation to the next.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct AvatarMotion {
    pub from: Vec3,
    pub to: Vec3,
    /// 0 at the start of a step, 1 when it has arrived.
    pub progress: f32,
    /// How long the step takes, in seconds.
    pub secs: f32,
    /// Carried by a rolpad: it glides, without walking or bobbing.
    pub glide: bool,
}

impl AvatarMotion {
    /// Standing still at `at`.
    pub fn idle(at: Vec3) -> Self {
        Self {
            from: at,
            to: at,
            progress: 1.0,
            secs: TICK_SECONDS,
            glide: false,
        }
    }

    /// Where the avatar is drawn now. While walking, it stays in the draw
    /// layer of whichever of the two tiles is in front.
    pub fn translation(&self) -> Vec3 {
        let t = self.progress.clamp(0.0, 1.0);
        let mut at = self.from.lerp(self.to, t);
        at.z = if t < 1.0 {
            self.from.z.max(self.to.z)
        } else {
            self.to.z
        };
        at
    }

    /// Begint een stap van de tegel `from_tile` naar `to_tile`, getekend
    /// op `to`, vanaf waar het nu getekend wordt. Een rolpad schuift in
    /// één tick; lopen duurt zo lang als de server erover doet.
    pub fn start(&mut self, to: Vec3, from_tile: TilePos, to_tile: TilePos, glide: bool) {
        *self = Self {
            from: self.translation(),
            to,
            progress: 0.0,
            secs: if glide {
                TICK_SECONDS
            } else {
                step_secs(from_tile, to_tile)
            },
            glide,
        };
    }

    /// Schuift de stap `dt` seconden verder.
    pub fn advance(&mut self, dt: f32) {
        if self.progress < 1.0 {
            self.progress = (self.progress + dt / self.secs.max(0.01)).min(1.0);
        }
    }

    /// Height of the bob above the floor.
    pub fn bob(&self) -> f32 {
        if self.glide {
            return 0.0;
        }
        let t = self.progress.clamp(0.0, 1.0);
        (t * PI).sin() * BOB_HEIGHT
    }
}

/// How the figure is posed for a gesture at a moment in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Extra height of the figure (negative is lower).
    pub lift: f32,
    /// The right arm up.
    pub wave: bool,
    /// Both arms up.
    pub arms_up: bool,
    /// Dancing steps from one foot to the other: -1, 0 or 1.
    pub step: i8,
    /// The right arm pointing forward.
    pub point: bool,
    /// Clapping: `Some(true)` with the hands together.
    pub clap: Option<bool>,
    /// A face instead of the one of the look.
    pub face: Option<Expression>,
    /// A sign next to the head, and how far it floats up.
    pub emote: Option<(Emote, f32)>,
}

impl Pose {
    pub const STANDING: Self = Self {
        lift: 0.0,
        wave: false,
        arms_up: false,
        step: 0,
        point: false,
        clap: None,
        face: None,
        emote: None,
    };

    /// The pose for a lasting gesture `kind` after `time` seconds.
    pub fn of(kind: Option<GestureKind>, time: f32) -> Self {
        match kind {
            Some(GestureKind::Dance) => {
                let beat = (time * 7.0).sin();
                Self {
                    lift: (beat.abs() * 3.0).round(),
                    arms_up: (time * 3.5).sin() > 0.0,
                    step: if beat > 0.0 { 1 } else { -1 },
                    emote: Some((Emote::Note, ((time * 3.5).sin() * 2.0).round())),
                    ..Self::STANDING
                }
            }
            // Where and how it sits is the seat's business: see
            // [`seat_posture`].
            Some(GestureKind::Sit) => Self::STANDING,
            Some(brief) => Self::STANDING.with_brief(brief, time),
            None => Self::STANDING,
        }
    }

    /// The pose for everything `gesture` holds at this moment.
    pub fn of_gesture(gesture: &Gesture) -> Self {
        let mut pose = Self::of(gesture.kind, gesture.time);
        if gesture.asleep {
            let rise = (gesture.time * 0.8) % 3.0;
            pose.arms_up = false;
            pose.face = Some(Expression::Sleepy);
            pose.emote = Some((Emote::Zzz(rise as u8), 0.0));
        }
        if let Some(brief) = gesture.brief {
            pose = pose.with_brief(brief, gesture.brief_time);
        }
        pose
    }

    /// This pose with brief gesture `kind`, `time` seconds into it, on top.
    pub fn with_brief(self, kind: GestureKind, time: f32) -> Self {
        // Arms and face come from the brief gesture; dancing feet go on.
        let base = Self {
            wave: false,
            arms_up: false,
            emote: None,
            ..self
        };
        // A gentle hop for the faces, quick at the start.
        let start_hop = if time < 0.25 { 2.0 } else { 0.0 };
        match kind {
            GestureKind::Wave => Self { wave: true, ..base },
            GestureKind::Jump => {
                // Two hops; arms up while in the air.
                let hop = (time / 0.6 * std::f32::consts::PI).sin().abs();
                Self {
                    lift: base.lift + (hop * 12.0).round(),
                    arms_up: hop > 0.4,
                    face: Some(Expression::Happy),
                    ..base
                }
            }
            GestureKind::Clap => Self {
                clap: Some((time * 9.0).sin() > 0.0),
                face: Some(Expression::Happy),
                ..base
            },
            GestureKind::Point => Self {
                point: true,
                ..base
            },
            GestureKind::Laugh => Self {
                lift: base.lift + ((time * 16.0).sin().abs() * 2.0).round(),
                face: Some(Expression::Happy),
                emote: Some((Emote::Haha, (time * 4.0).round().min(6.0))),
                ..base
            },
            GestureKind::Wink => Self {
                face: Some(Expression::Wink),
                ..base
            },
            GestureKind::Surprised => Self {
                lift: base.lift + start_hop,
                face: Some(Expression::Surprised),
                emote: Some((Emote::Bang, start_hop)),
                ..base
            },
            GestureKind::Sad => Self {
                face: Some(Expression::Sad),
                emote: Some((Emote::Drop, -(time * 3.0).round().min(6.0))),
                ..base
            },
            GestureKind::Angry => Self {
                step: if (time * 8.0).sin() > 0.0 { 1 } else { -1 },
                face: Some(Expression::Angry),
                emote: Some((Emote::Anger, ((time * 12.0).sin() * 1.0).round())),
                ..base
            },
            GestureKind::Throw => {
                // Bend the knees with the ball low, then jump and throw it
                // up with both arms.
                let up = (time - 0.3).max(0.0);
                let hop = (up / 0.6 * std::f32::consts::PI).sin().max(0.0);
                Self {
                    lift: base.lift + (hop * 10.0).round() - if time < 0.3 { 1.0 } else { 0.0 },
                    arms_up: (0.3..0.8).contains(&time),
                    face: Some(Expression::Happy),
                    ..base
                }
            }
            GestureKind::Punch => {
                // Two quick jabs with a step forward.
                let jab = (time * 5.0 * std::f32::consts::PI).sin() > 0.0 && time < 0.6;
                Self {
                    point: jab,
                    step: if jab { 1 } else { 0 },
                    face: Some(Expression::Angry),
                    ..base
                }
            }
            GestureKind::Dance | GestureKind::Sit | GestureKind::Sleep => self,
        }
    }
}

/// Which way the avatar looks: one of eight directions on screen, from
/// its last step.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facing(pub Direction);

impl Default for Facing {
    /// Facing the lower left, as the figure is drawn on the design board.
    fn default() -> Self {
        Self(Direction::SouthWest)
    }
}

impl Facing {
    /// The facing after a step on screen by `delta` (world units, `y` up):
    /// the nearest of the eight ways a step can go. A step along one grid
    /// axis goes twice as far across as up or down.
    pub fn after(self, delta: Vec2) -> Self {
        if delta.length_squared() < 0.25 {
            return self;
        }
        let ways = [
            (Direction::South, Vec2::new(0.0, -1.0)),
            (Direction::SouthWest, Vec2::new(-2.0, -1.0)),
            (Direction::West, Vec2::new(-1.0, 0.0)),
            (Direction::NorthWest, Vec2::new(-2.0, 1.0)),
            (Direction::North, Vec2::new(0.0, 1.0)),
            (Direction::NorthEast, Vec2::new(2.0, 1.0)),
            (Direction::East, Vec2::new(1.0, 0.0)),
            (Direction::SouthEast, Vec2::new(2.0, -1.0)),
        ];
        let along = delta.normalize();
        let best = ways
            .iter()
            .max_by(|a, b| {
                along
                    .dot(a.1.normalize())
                    .total_cmp(&along.dot(b.1.normalize()))
            })
            .map_or(self.0, |w| w.0);
        Self(best)
    }

    /// How the figure is drawn for this facing: the view, from behind,
    /// mirrored.
    pub fn drawn(self) -> (View, bool, bool) {
        match self.0 {
            Direction::SouthWest => (View::Diagonal, false, false),
            Direction::SouthEast => (View::Diagonal, false, true),
            Direction::NorthEast => (View::Diagonal, true, false),
            Direction::NorthWest => (View::Diagonal, true, true),
            Direction::South => (View::Front, false, false),
            Direction::North => (View::Front, true, false),
            Direction::West => (View::Side, false, false),
            Direction::East => (View::Side, false, true),
        }
    }
}

/// An avatar standing on the end of the springplank, drawn there instead
/// of on its tile: `at` is the world point of its feet.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct OnPlank {
    pub at: Vec3,
    pub facing: Facing,
}

/// An avatar in the air after a jump, from the plank to the water, doing
/// its moves one after the other.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Airborne {
    pub from: Vec3,
    pub to: Vec3,
    pub facing: Facing,
    pub moves: Vec<DiveMove>,
    /// Seconds in the air so far, and in all.
    pub time: f32,
    pub secs: f32,
}

/// How high the arc of a jump goes above the plank, in pixels.
const JUMP_HEIGHT: f32 = 46.0;
/// Height of the middle of the body, to turn a salto around.
const BODY_MIDDLE: f32 = 30.0;

/// How the figure is turned, stretched and posed at one moment of a jump.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirPose {
    /// Where the feet are, in world space.
    pub at: Vec3,
    /// Turn around the middle of the body, in radians.
    pub turn: f32,
    pub scale: Vec2,
    pub arms_up: bool,
}

impl Airborne {
    /// The pose `time` seconds into the jump.
    pub fn pose(&self) -> AirPose {
        let t = (self.time / self.secs.max(0.01)).clamp(0.0, 1.0);
        let mut at = self.from.lerp(self.to, t);
        at.y += (t * PI).sin() * JUMP_HEIGHT;
        // In front of everything it passes over.
        at.z = self.from.z.max(self.to.z);
        let n = self.moves.len().max(1) as f32;
        let i = ((t * n) as usize).min(self.moves.len().saturating_sub(1));
        let u = (t * n - i as f32).clamp(0.0, 1.0);
        let mut pose = AirPose {
            at,
            turn: 0.0,
            scale: Vec2::ONE,
            arms_up: false,
        };
        let back = if self.facing.drawn().2 { 1.0 } else { -1.0 };
        match self.moves.get(i) {
            Some(DiveMove::Salto) => pose.turn = back * u * std::f32::consts::TAU,
            Some(DiveMove::Schroef) => {
                pose.scale.x = (u * std::f32::consts::TAU).cos();
                pose.arms_up = true;
            }
            Some(DiveMove::Spreid) => {
                pose.arms_up = true;
                pose.scale.x = 1.0 + (u * PI).sin() * 0.25;
            }
            Some(DiveMove::Bommetje) | None => {
                let squash = (u * PI).sin() * 0.3;
                pose.scale = Vec2::new(1.0 + squash * 0.4, 1.0 - squash);
            }
        }
        pose
    }
}

/// The avatar's shadow on the floor; gone in the water and in the air.
#[derive(Component)]
struct Shadow;

/// How far a swimmer is drawn below its tile: the water lies
/// [`WATER_SINK`] lower, and only what is above the waterline shows.
pub const SWIM_DROP: f32 = figuur::WATERLINE + WATER_SINK - 2.0;

/// A standing frame for `facing`, as on the plank or in the air.
fn plain_frame(facing: Facing) -> Frame {
    let (view, back, mirror) = facing.drawn();
    Frame {
        view,
        back,
        mirror,
        ..Frame::default()
    }
}

/// The frame of a swimmer: arms taking turns, faster on the move.
pub fn swim_frame(facing: Facing, moving: bool, time: f32) -> Frame {
    let pace = if moving { 2.6 } else { 0.9 };
    Frame {
        step: if (time * pace).fract() < 0.5 { 1 } else { -1 },
        swim: true,
        ..plain_frame(facing)
    }
}

/// The tile an avatar stands on, or is walking to.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarTile(pub TilePos);

/// How the avatar holds its body: standing, or sitting or lying on the
/// spul it sits on, and how many rows that spul's front tile lies in
/// front of the avatar's own tile (see [`seat_depth`]).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Seated(pub Posture, pub u8);

/// How an avatar sits on the item `key` of `height` half steps, turned
/// `rot`, standing on the tile `offset` from the item's first tile, and
/// the way it then looks. The seat heights and backrests are measured on
/// the drawings in `spul.rs` and `spul_ds.rs`.
pub fn seat_posture(key: &str, height: Height, rot: u8, offset: (i8, i8)) -> (Posture, Direction) {
    let facing = Direction::from_rotation(rot);
    let bed = match key {
        "bed" => Some(Bed::Bed),
        "ligbed" => Some(Bed::Ligbed),
        "ligstoel" => Some(Bed::Ligstoel),
        "hangmat" => Some(Bed::Hangmat),
        "bad" => Some(Bed::Bad),
        _ => None,
    };
    if let Some(bed) = bed {
        let (dx, dy) = offset;
        // A hangmat and a bath are two tiles wide and one long: lying
        // across one is lying on a bed of one by two turned a quarter
        // further.
        let rot = match bed {
            Bed::Hangmat => (rot + 2) % 8,
            // The head at the end without the tap.
            Bed::Bad => (rot + 6) % 8,
            _ => rot,
        };
        return (Posture::Lie { bed, rot, dx, dy }, facing);
    }
    // The top of the seat and how far the backrest pushes the hips
    // forward (negative) or lets them back (positive), in pixels.
    let (surface, back) = match key {
        "stoel" => (19, 4),
        "bank" => (16, -3),
        "fauteuil" => (16, 1),
        "barkruk" => (30, 0),
        "wc" => (18, 2),
        "parkbank" => (16, 2),
        "zitzak" => (13, 3),
        "klapstoel" => (16, 3),
        "hometrainer" => (37, 2),
        _ => (16, 0),
    };
    let base = i32::from(height) * HALF_STEP;
    let clamp = |v: i32| v.clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8;
    (
        Posture::Sit {
            hip: clamp(surface - base),
            back,
            floor: clamp(-base),
        },
        facing,
    )
}

/// How much further to the front someone sitting or lying is drawn than
/// the tile they are on. Spul is drawn at the depth of its front tile, so
/// whoever sits on another of its tiles goes in that row too: over the
/// spul, under its near side ([`layer::NEAR_SPUL`]) and under the rows in
/// front of it.
pub fn seat_depth(seated: Seated) -> f32 {
    if seated.0 == Posture::Stand {
        return 0.0;
    }
    row_depth(i32::from(seated.1)) + layer::SITTER - layer::AVATAR
}

/// How many rows the front tile of an item at `pos`, `size` tiles big,
/// lies in front of `tile`.
fn rows_to_front(tile: TilePos, pos: TilePos, size: (i16, i16)) -> u8 {
    let front = (pos.x + size.0 - 1, pos.y + size.1 - 1);
    let rows = (front.0 - tile.x).max(0) + (front.1 - tile.y).max(0);
    u8::try_from(rows).unwrap_or(u8::MAX)
}

/// Sitting on the floor, or on something the client does not know.
const FLOOR_SIT: Posture = Posture::Sit {
    hip: 4,
    back: 0,
    floor: 0,
};

/// Pixels per half step of height.
const HALF_STEP: i32 = pixelplein_world::HALF_STEP_PIXELS as i32;

/// The part of the avatar that bobs and poses (everything but the shadow
/// and the label).
#[derive(Component)]
pub struct Figure;

/// The sign next to an avatar's head, hidden when there is none.
#[derive(Component, Debug, Default)]
pub struct EmoteView(Option<Emote>);

/// The name label above an avatar.
#[derive(Component)]
pub struct NameLabel;

/// Shared drawing resources. Missing in headless tests, where avatars are
/// then only positions with a label.
#[derive(Resource)]
struct AvatarAssets {
    white: Handle<ColorMaterial>,
    /// Every figure drawn so far, by look and frame.
    figures: HashMap<(Appearance, Frame), Handle<Mesh>>,
    /// Every sign drawn so far.
    emotes: HashMap<Emote, Handle<Mesh>>,
    shadow: Handle<ColorMaterial>,
    shadow_mesh: Handle<Mesh>,
}

/// Spawns and removes avatars, moves and poses them.
pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_systems(Startup, load_assets).add_systems(
            Update,
            (
                clear_on_new_room,
                // Gone before new: a hop (teleportplaat, springplank) is
                // a leave and a join in one go, and must end up drawn.
                remove_avatars,
                spawn_avatars,
                restyle,
                gestures,
                holdings,
                start_steps,
                ruiters,
                seat_avatars,
                use_by_standing,
                draw_figures,
                animate,
            )
                .chain()
                .in_set(room::RoomSystems::Views),
        );
    }
}

/// Where an avatar standing on `pos` at height `z` is drawn.
pub fn standing_translation(pos: TilePos, z: pixelplein_world::Height) -> Vec3 {
    tile_translation(pos, z, layer::AVATAR)
}

/// The body colour of `appearance`.
pub fn body_colour(appearance: &Appearance) -> Color {
    palette::BODY_COLOURS[usize::from(appearance.body) % palette::BODY_COLOURS.len()]
}

fn load_assets(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    commands.insert_resource(AvatarAssets {
        white: materials.add(ColorMaterial::from(Color::WHITE)),
        figures: HashMap::new(),
        emotes: HashMap::new(),
        shadow: materials.add(ColorMaterial {
            color: palette::SHADOW,
            alpha_mode: bevy::sprite_render::AlphaMode2d::Blend,
            ..default()
        }),
        shadow_mesh: meshes.add(Ellipse::new(14.0, 5.0)),
    });
}

/// A new plek starts without avatars; the new plek's own arrive as
/// [`AvatarAppeared`].
fn clear_on_new_room(
    mut commands: Commands,
    current: Res<CurrentRoom>,
    avatars: Query<Entity, With<AvatarView>>,
) {
    if current.is_changed() {
        for avatar in &avatars {
            commands.entity(avatar).despawn();
        }
    }
}

fn spawn_avatars(
    mut commands: Commands,
    mut appeared: MessageReader<AvatarAppeared>,
    current: Res<CurrentRoom>,
    assets: Option<Res<AvatarAssets>>,
    existing: Query<(Entity, &AvatarView)>,
) {
    for avatar in appeared.read() {
        // Seen twice (a reconnect, say): draw it once.
        for (entity, view) in &existing {
            if view.id == avatar.id {
                commands.entity(entity).despawn();
            }
        }
        let at = standing_translation(avatar.pos, avatar.z);
        let own = current.own == Some(avatar.id);
        let mut root = commands.spawn((
            AvatarView { id: avatar.id },
            AvatarName(avatar.name.clone()),
            Look(avatar.appearance),
            Gesture::starting(avatar.gesture, avatar.asleep),
            AvatarMotion::idle(at),
            Holding::default(),
            Facing(avatar.dir),
            AvatarTile(avatar.pos),
            Seated::default(),
            Springt::default(),
            InDouche::default(),
            OpPaard::default(),
            Transform::from_translation(at),
            Visibility::default(),
        ));
        root.with_children(|root| {
            root.spawn((
                NameLabel,
                Text2d::new(avatar.name.clone()),
                TextFont::from_font_size(12.0),
                TextColor(if own {
                    palette::ACCENT_DARK
                } else {
                    palette::INK
                }),
                bevy::sprite::Anchor::BOTTOM_CENTER,
                Transform::from_xyz(0.0, LABEL_HEIGHT, 0.06),
            ));
            root.spawn((
                Figure,
                FigureFrame(None),
                Transform::from_xyz(0.0, 0.0, 0.03),
                Visibility::default(),
            ));
            root.spawn((
                EmoteView::default(),
                Transform::from_xyz(EMOTE_AT.x, EMOTE_AT.y, 0.05),
                Visibility::Hidden,
            ));
            if let Some(assets) = &assets {
                root.spawn((
                    Shadow,
                    Mesh2d(assets.shadow_mesh.clone()),
                    MeshMaterial2d(assets.shadow.clone()),
                    Transform::from_xyz(0.0, 0.0, 0.01),
                ));
            }
        });
    }
}

fn remove_avatars(
    mut commands: Commands,
    mut gone: MessageReader<AvatarGone>,
    avatars: Query<(Entity, &AvatarView)>,
) {
    for AvatarGone(id) in gone.read() {
        for (entity, view) in &avatars {
            if view.id == *id {
                commands.entity(entity).despawn();
            }
        }
    }
}

fn restyle(
    mut restyled: MessageReader<AvatarRestyled>,
    mut avatars: Query<(&AvatarView, &mut Look)>,
) {
    for change in restyled.read() {
        for (view, mut look) in &mut avatars {
            if view.id == change.id {
                look.set_if_neq(Look(change.appearance));
            }
        }
    }
}

fn holdings(mut held: MessageReader<AvatarHeld>, mut avatars: Query<(&AvatarView, &mut Holding)>) {
    for change in held.read() {
        for (view, mut holding) in &mut avatars {
            if view.id == change.id {
                holding.set_if_neq(Holding(change.snack));
            }
        }
    }
}

fn gestures(
    mut gestured: MessageReader<AvatarGestured>,
    mut avatars: Query<(&AvatarView, &mut Gesture)>,
) {
    for change in gestured.read() {
        for (view, mut gesture) in &mut avatars {
            if view.id == change.id {
                gesture.apply(change.kind);
            }
        }
    }
}

/// The look and frame a figure shows now, so it is only redrawn when one
/// of them changes.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
struct FigureFrame(Option<(Appearance, Frame)>);

/// Redraws a figure when its look changes.
fn draw_figures(avatars: Query<&Children, Changed<Look>>, mut frames: Query<&mut FigureFrame>) {
    for children in &avatars {
        for &child in children {
            if let Ok(mut frame) = frames.get_mut(child) {
                frame.0 = None;
            }
        }
    }
}

fn start_steps(
    mut stepped: MessageReader<AvatarStepped>,
    mut avatars: Query<(&AvatarView, &mut AvatarMotion, &mut Facing, &mut AvatarTile)>,
) {
    for step in stepped.read() {
        for (view, mut motion, mut facing, mut tile) in &mut avatars {
            if view.id == step.id {
                let from_tile = std::mem::replace(&mut tile.0, step.to);
                let from = motion.translation();
                let to = standing_translation(step.to, step.z);
                if !step.rolled {
                    *facing = facing.after((to - from).truncate());
                }
                motion.start(to, from_tile, step.to, step.rolled);
            }
        }
    }
}

/// Seconden die een stap van `from` naar de buurtegel `to` duurt, net als
/// op de server: schuin is de weg langer, dus duurt de stap ook langer.
pub fn step_secs(from: TilePos, to: TilePos) -> f32 {
    f32::from(pixelplein_world::step_parts(from, to)) * TICK_SECONDS
        / f32::from(pixelplein_world::WALK_PARTS)
}

/// Wie op een paard zit, volgens de dieren in de plek.
fn ruiters(
    dieren: Option<Res<crate::dieren::RoomDieren>>,
    mut avatars: Query<(&AvatarView, &mut OpPaard)>,
) {
    for (view, mut paard) in &mut avatars {
        let hip = dieren.as_ref().and_then(|dieren| {
            dieren
                .0
                .values()
                .find(|d| d.rijder.is_some_and(|r| r.0 == view.id))
                .map(|d| crate::dier::rug_hoogte(d.look).round() as i8)
        });
        paard.set_if_neq(OpPaard(hip));
    }
}

type Zitters<'w, 's> = Query<
    'w,
    's,
    (
        &'static AvatarTile,
        &'static AvatarMotion,
        &'static Gesture,
        &'static mut Facing,
        &'static mut Seated,
        Option<&'static OpPaard>,
    ),
>;

/// Puts sitting avatars in the posture of what they sit on, facing the way
/// it faces; everyone else stands.
fn seat_avatars(spul: Option<Res<RoomSpul>>, mut avatars: Zitters) {
    for (tile, motion, gesture, mut facing, mut seated, paard) in &mut avatars {
        // Op een paard zit je op de rug, met de benen omlaag.
        if let Some(&OpPaard(Some(hip))) = paard {
            seated.set_if_neq(Seated(
                Posture::Sit {
                    hip,
                    back: 0,
                    floor: 0,
                },
                0,
            ));
            continue;
        }
        // On a chair on a rolpad it keeps sitting while it glides.
        let sitting =
            gesture.kind == Some(GestureKind::Sit) && (motion.progress >= 1.0 || motion.glide);
        let mut rows = 0;
        let posture = if !sitting {
            Posture::Stand
        } else {
            let seat = spul.as_ref().and_then(|spul| {
                let (id, item) = spul
                    .furniture
                    .top_at(tile.0, None)
                    .filter(|(_, item)| item.shape.sittable)?;
                let key = spul.defs.get(&id)?;
                let offset = (
                    i8::try_from(tile.0.x - item.pos.x).unwrap_or(0),
                    i8::try_from(tile.0.y - item.pos.y).unwrap_or(0),
                );
                rows = rows_to_front(tile.0, item.pos, item.shape.size(item.rot));
                Some(seat_posture(key, item.shape.height, item.rot, offset))
            });
            match seat {
                Some((posture, way)) => {
                    facing.set_if_neq(Facing(way));
                    posture
                }
                None => FLOOR_SIT,
            }
        };
        seated.set_if_neq(Seated(posture, rows));
    }
}

/// Spul that does something only while someone is on it or in it: avatars
/// that stand still on a trampoline jump, and the mat goes down and up
/// with them; in a shower the water runs, in a bath there is foam and the
/// tap runs. When nobody is on it, it does nothing. This is all on the
/// screen: the server only knows who stands where.
fn use_by_standing(
    time: Res<Time>,
    spul: Option<ResMut<RoomSpul>>,
    mut avatars: Query<(&AvatarTile, &AvatarMotion, &mut Springt, &mut InDouche)>,
) {
    let Some(mut spul) = spul else {
        return;
    };
    let dt = time.delta_secs();
    let mut used = BTreeSet::new();
    for (tile, motion, mut springt, mut douche) in &mut avatars {
        let on = (motion.progress >= 1.0)
            .then(|| erop_at(&spul, tile.0))
            .flatten();
        if let Some((id, _)) = on {
            used.insert(id);
        }
        match on {
            Some((_, Erop::Trampoline)) => {
                springt.0 = Some(springt.0.map_or(0.0, |t| t + dt));
            }
            _ if springt.0.is_some() => springt.0 = None,
            _ => {}
        }
        douche.set_if_neq(InDouche(matches!(on, Some((_, Erop::Douche)))));
    }
    let mat = trampoline_mat(trampoline_hop(time.elapsed_secs()));
    let changes: Vec<(u64, u8)> = spul
        .defs
        .iter()
        .filter_map(|(&id, key)| Erop::of(key).map(|kind| (id, kind)))
        .map(|(id, kind)| {
            let on = match kind {
                Erop::Trampoline => mat,
                Erop::Douche | Erop::Bad => 1,
            };
            (id, if used.contains(&id) { on } else { 0 })
        })
        .filter(|&(id, want)| spul.state(id) != want)
        .collect();
    for (id, state) in changes {
        spul.set_state(id, state);
    }
}

type Avatars<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut AvatarMotion,
        &'static mut Gesture,
        &'static mut Transform,
        &'static Facing,
        &'static Seated,
        &'static Look,
        &'static Holding,
        &'static Children,
        (
            &'static AvatarTile,
            Option<&'static OnPlank>,
            Option<&'static mut Airborne>,
            &'static Springt,
            &'static InDouche,
            Option<&'static OpPaard>,
        ),
    ),
    (Without<Figure>, Without<Shadow>),
>;
type Figures<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        &'static mut FigureFrame,
        Option<&'static Mesh2d>,
    ),
    (With<Figure>, Without<AvatarMotion>, Without<Shadow>),
>;
type Emotes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        &'static mut EmoteView,
        &'static mut Visibility,
    ),
    (Without<Figure>, Without<AvatarMotion>, Without<Shadow>),
>;

/// The frame of a figure facing `facing`, `progress` into a step, posed
/// as `pose`.
pub fn frame_for(
    facing: Facing,
    walking: bool,
    progress: f32,
    pose: &Pose,
    snack: Option<Snack>,
) -> Frame {
    frame_held(facing, walking, progress, pose, snack, Posture::Stand)
}

/// [`frame_for`], with the body held in `posture`.
pub fn frame_held(
    facing: Facing,
    walking: bool,
    progress: f32,
    pose: &Pose,
    snack: Option<Snack>,
    posture: Posture,
) -> Frame {
    let step = if walking {
        if progress < 0.5 { 1 } else { -1 }
    } else {
        pose.step
    };
    let (view, back, mirror) = facing.drawn();
    Frame {
        view,
        back,
        mirror,
        step,
        wave: pose.wave,
        arms_up: pose.arms_up,
        point: pose.point,
        clap: pose.clap,
        face: pose.face,
        snack,
        posture,
        swim: false,
    }
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<ResMut<AvatarAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut avatars: Avatars,
    (mut figures, mut emotes): (Figures, Emotes),
    (mut shadows, current): (Query<&mut Visibility, With<Shadow>>, Res<CurrentRoom>),
) {
    let dt = time.delta_secs();
    let mut assets = assets;
    let now = time.elapsed_secs();
    for (
        mut motion,
        mut gesture,
        mut transform,
        facing,
        seated,
        look,
        holding,
        children,
        (tile, plank, mut air, springt, douche, paard),
    ) in &mut avatars
    {
        motion.advance(dt);
        gesture.advance(dt);
        // Whole pixels only, so the pixel grid does not shimmer while
        // walking.
        let at = motion.translation();
        let over_seat = if paard.is_some_and(|p| p.0.is_some()) {
            OVER_PAARD
        } else if douche.0 {
            layer::SITTER - layer::AVATAR
        } else {
            seat_depth(*seated)
        };
        transform.translation = Vec3::new(at.x.round(), at.y.round(), at.z + over_seat);
        let mut pose = Pose::of_gesture(&gesture);
        let hop = springt.lift(now);
        if let Some((up, in_air)) = hop {
            pose.lift += up.round();
            pose.arms_up |= in_air;
            pose.face = pose.face.or(Some(Expression::Happy));
        }
        let walking = motion.progress < 1.0 && motion.from != motion.to && !motion.glide;
        let mut frame = frame_held(
            *facing,
            walking,
            motion.progress,
            &pose,
            holding.0,
            seated.0,
        );
        let swimming = look.0.swim
            && current
                .layout
                .as_ref()
                .is_some_and(|layout| layout.is_water(tile.0));
        let mut lift = motion.bob() + pose.lift;
        let mut turn = (0.0, Vec2::ONE);
        if let Some(air) = air.as_deref_mut() {
            air.time += dt;
            let p = air.pose();
            transform.translation = Vec3::new(p.at.x.round(), p.at.y.round(), p.at.z);
            frame = Frame {
                arms_up: p.arms_up,
                ..plain_frame(air.facing)
            };
            lift = 0.0;
            turn = (p.turn, p.scale);
        } else if let Some(plank) = plank {
            transform.translation = Vec3::new(plank.at.x.round(), plank.at.y.round(), plank.at.z);
            frame = plain_frame(plank.facing);
            lift = 0.0;
        } else if swimming {
            frame = swim_frame(*facing, walking, now);
            lift = -SWIM_DROP + motion.bob() * 0.5;
        }
        let grounded = air.is_none() && plank.is_none() && !swimming;
        for &child in children {
            if let Ok(mut shown) = shadows.get_mut(child) {
                shown.set_if_neq(if grounded {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                continue;
            }
            if let Ok((entity, mut at, mut shown, mut visible)) = emotes.get_mut(child) {
                let emote = pose.emote.map(|(e, _)| e);
                let rise = pose.emote.map_or(0.0, |(_, r)| r);
                at.translation.y = (EMOTE_AT.y + motion.bob() + pose.lift + rise).round();
                visible.set_if_neq(if emote.is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                if let (Some(emote), true) = (emote, shown.0 != emote)
                    && let (Some(assets), Some(meshes)) = (assets.as_mut(), meshes.as_mut())
                {
                    let handle = assets
                        .emotes
                        .entry(emote)
                        .or_insert_with(|| meshes.add(figuur::emote_shape(emote).build()))
                        .clone();
                    commands
                        .entity(entity)
                        .insert((Mesh2d(handle), MeshMaterial2d(assets.white.clone())));
                    shown.0 = Some(emote);
                }
                continue;
            }
            let Ok((entity, mut figure, mut shown, mesh)) = figures.get_mut(child) else {
                continue;
            };
            // A salto turns around the middle of the body, not the feet.
            let (angle, scale) = turn;
            let rotation = Quat::from_rotation_z(angle);
            let middle = Vec3::new(0.0, BODY_MIDDLE, 0.0);
            let shift = middle - rotation * middle;
            figure.rotation = rotation;
            figure.scale = scale.extend(1.0);
            figure.translation.x = shift.x.round();
            figure.translation.y = (lift + shift.y).round();
            let key = (look.0, frame);
            if shown.0 == Some(key) && mesh.is_some() {
                continue;
            }
            let (Some(assets), Some(meshes)) = (assets.as_mut(), meshes.as_mut()) else {
                continue;
            };
            let handle = assets
                .figures
                .entry(key)
                .or_insert_with(|| {
                    meshes.add(figuur::figure_shape(&Outfit::of(&look.0), frame).build())
                })
                .clone();
            commands
                .entity(entity)
                .insert((Mesh2d(handle), MeshMaterial2d(assets.white.clone())));
            shown.0 = Some(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_een_trampoline_spring_je_op_de_maat_van_de_mat() {
        assert_eq!(Springt(None).lift(0.3), None, "zonder trampoline niets");
        let on = Springt(Some(5.0));
        // Bij de landing zakt het poppetje met de ingedrukte mat mee.
        let (low, in_air) = on.lift(0.0).expect("springt");
        assert_eq!((low, in_air), (-MAT_SAG, false));
        assert_eq!(trampoline_mat(trampoline_hop(0.0)), 1);
        // Halverwege is het bovenin, armen omhoog, en is de mat terug.
        let (high, in_air) = on.lift(HOP_SECONDS / 2.0).expect("springt");
        assert!(high > 10.0 && in_air, "hoog in de lucht: {high}");
        assert_eq!(trampoline_mat(trampoline_hop(HOP_SECONDS / 2.0)), 2);
        // Wie er net op stapt, begint klein.
        let (first, _) = Springt(Some(0.1)).lift(HOP_SECONDS / 2.0).expect("springt");
        assert!(first < high, "eerst een klein sprongetje");
    }

    #[test]
    fn motion_glides_and_bobs() {
        let from = Vec3::new(0.0, 0.0, 10.0);
        let to = Vec3::new(32.0, -16.0, 12.0);
        let mut motion = AvatarMotion {
            from,
            to,
            progress: 0.0,
            secs: TICK_SECONDS,
            glide: false,
        };
        assert_eq!(motion.translation(), Vec3::new(0.0, 0.0, 12.0));
        assert_eq!(motion.bob(), 0.0);
        motion.progress = 0.5;
        assert_eq!(motion.translation(), Vec3::new(16.0, -8.0, 12.0));
        assert!((motion.bob() - BOB_HEIGHT).abs() < 1e-4);
        motion.progress = 1.0;
        assert_eq!(motion.translation(), to);
        assert!(motion.bob().abs() < 1e-4);
    }

    /// Tegels over de vloer per seconde voor één stap van `from` naar `to`,
    /// zoals [`start_steps`] en [`animate`] hem op het scherm tekenen.
    fn floor_speed(from: TilePos, to: TilePos) -> f32 {
        let mut motion = AvatarMotion::idle(standing_translation(from, 0));
        motion.start(standing_translation(to, 0), from, to, false);
        let dt = 1.0 / 60.0;
        let mut secs = 0.0;
        while motion.progress < 1.0 {
            motion.advance(dt);
            secs += dt;
        }
        let dx = f32::from(to.x - from.x);
        let dy = f32::from(to.y - from.y);
        dx.hypot(dy) / secs
    }

    #[test]
    fn diagonal_and_straight_steps_are_equally_fast_on_screen() {
        let o = TilePos::new(5, 5);
        let straight = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let diagonal = [(1, 1), (-1, -1), (1, -1), (-1, 1)];
        let reference = floor_speed(o, TilePos::new(6, 5));
        for (dx, dy) in straight.into_iter().chain(diagonal) {
            let speed = floor_speed(o, TilePos::new(5 + dx, 5 + dy));
            let ratio = speed / reference;
            assert!(
                (0.9..=1.1).contains(&ratio),
                "stap ({dx}, {dy}): {speed:.2} tegels per seconde, recht {reference:.2}"
            );
        }
    }

    #[test]
    fn figures_turn_to_where_they_walk() {
        let start = Facing::default();
        // A step along one grid axis: the four diagonal views.
        assert_eq!(
            start.after(Vec2::new(-32.0, -16.0)).drawn(),
            (View::Diagonal, false, false)
        );
        assert_eq!(
            start.after(Vec2::new(32.0, -16.0)).drawn(),
            (View::Diagonal, false, true)
        );
        assert_eq!(
            start.after(Vec2::new(32.0, 16.0)).drawn(),
            (View::Diagonal, true, false)
        );
        assert_eq!(
            start.after(Vec2::new(-32.0, 16.0)).drawn(),
            (View::Diagonal, true, true)
        );
        // A diagonal step on the grid goes straight along the screen.
        assert_eq!(start.after(Vec2::new(0.0, -32.0)), Facing(Direction::South));
        assert_eq!(start.after(Vec2::new(0.0, 32.0)), Facing(Direction::North));
        assert_eq!(start.after(Vec2::new(64.0, 0.0)), Facing(Direction::East));
        assert_eq!(start.after(Vec2::new(-64.0, 0.0)), Facing(Direction::West));
        assert_eq!(
            Facing(Direction::South).drawn(),
            (View::Front, false, false)
        );
        assert_eq!(Facing(Direction::North).drawn(), (View::Front, true, false));
        assert_eq!(Facing(Direction::West).drawn(), (View::Side, false, false));
        assert_eq!(Facing(Direction::East).drawn(), (View::Side, false, true));
        // Going up a step on the stairs still reads as the same way.
        assert_eq!(
            start.after(Vec2::new(32.0, -8.0)),
            Facing(Direction::SouthEast)
        );
        // Standing still keeps the facing.
        assert_eq!(
            Facing(Direction::East).after(Vec2::ZERO),
            Facing(Direction::East)
        );
    }

    #[test]
    fn every_way_has_its_own_frame() {
        let pose = Pose::STANDING;
        let frames: std::collections::HashSet<_> = [
            Direction::North,
            Direction::NorthEast,
            Direction::East,
            Direction::SouthEast,
            Direction::South,
            Direction::SouthWest,
            Direction::West,
            Direction::NorthWest,
        ]
        .into_iter()
        .map(|d| frame_for(Facing(d), false, 1.0, &pose, None))
        .collect();
        assert_eq!(frames.len(), 8);
    }

    #[test]
    fn walking_alternates_the_legs() {
        let pose = Pose::STANDING;
        let a = frame_for(Facing::default(), true, 0.2, &pose, None);
        let b = frame_for(Facing::default(), true, 0.7, &pose, None);
        assert_ne!(a.step, b.step);
        assert_eq!(
            frame_for(Facing::default(), false, 1.0, &pose, None).step,
            0
        );
    }

    #[test]
    fn palettes_cover_every_index() {
        assert_eq!(
            palette::BODY_COLOURS.len(),
            usize::from(pixelplein_protocol::BODY_COLOURS)
        );
        assert_eq!(
            palette::SKIN_TONES.len(),
            usize::from(pixelplein_protocol::SKIN_TONES)
        );
    }

    #[test]
    fn brief_gestures_go_over_lasting_ones() {
        let mut g = Gesture::starting(Some(GestureKind::Sit), false);
        g.apply(Some(GestureKind::Laugh));
        assert_eq!(g.kind, Some(GestureKind::Sit), "still sitting");
        let pose = Pose::of_gesture(&g);
        assert_eq!(pose.face, Some(Expression::Happy));
        g.advance(brief_seconds(GestureKind::Laugh) + 0.1);
        assert_eq!(g.brief, None);
        assert_eq!(Pose::of_gesture(&g).face, None);
        assert_eq!(g.kind, Some(GestureKind::Sit));

        // Falling asleep keeps sitting but stops dancing; anything wakes.
        g.apply(Some(GestureKind::Sleep));
        assert!(g.asleep && g.kind == Some(GestureKind::Sit));
        let pose = Pose::of_gesture(&g);
        assert_eq!(pose.face, Some(Expression::Sleepy));
        assert!(matches!(pose.emote, Some((Emote::Zzz(_), _))));
        g.apply(Some(GestureKind::Sit));
        assert!(!g.asleep);
        g.apply(Some(GestureKind::Dance));
        g.apply(Some(GestureKind::Sleep));
        assert_eq!(g.kind, None);
        g.apply(None);
        assert!(!g.asleep);
    }

    #[test]
    fn every_brief_gesture_shows_something() {
        for kind in GestureKind::ALL.into_iter().filter(|k| k.is_brief()) {
            assert!(brief_seconds(kind) > 0.5, "{kind:?}");
            let poses: Vec<Pose> = (0..10)
                .map(|i| Pose::STANDING.with_brief(kind, i as f32 * 0.1))
                .collect();
            assert!(
                poses.iter().any(|p| *p != Pose::STANDING),
                "{kind:?} looks like standing"
            );
        }
        let jump: Vec<f32> = (0..12)
            .map(|i| Pose::of(Some(GestureKind::Jump), i as f32 * 0.1).lift)
            .collect();
        assert!(jump.iter().any(|&l| l >= 10.0), "{jump:?}");
        assert!(
            (0..20).any(|i| Pose::of(Some(GestureKind::Clap), i as f32 * 0.05).clap == Some(true))
        );

        // Throwing: knees bent first, then up in the air with both arms.
        let throw = |t: f32| Pose::STANDING.with_brief(GestureKind::Throw, t);
        assert!(throw(0.1).lift < 0.0 && !throw(0.1).arms_up);
        assert!(
            throw(0.6).arms_up && throw(0.6).lift >= 8.0,
            "{:?}",
            throw(0.6)
        );
        assert_eq!(
            throw(1.0),
            Pose::STANDING.with_brief(GestureKind::Throw, 0.95)
        );
        // Punching: the arm shoots out and back, twice.
        let jabs: Vec<bool> = (0..16)
            .map(|i| {
                Pose::STANDING
                    .with_brief(GestureKind::Punch, i as f32 * 0.04)
                    .point
            })
            .collect();
        let outs = jabs.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(jabs[0]);
        assert_eq!(outs, 2, "{jabs:?}");
    }

    #[test]
    fn poses_for_gestures() {
        assert_eq!(Pose::of(None, 3.0), Pose::STANDING);
        assert!(Pose::of(Some(GestureKind::Wave), 0.3).wave);
        assert_eq!(Pose::of(Some(GestureKind::Sit), 1.0), Pose::STANDING);
        let steps: Vec<i8> = (0..20)
            .map(|i| Pose::of(Some(GestureKind::Dance), i as f32 * 0.1).step)
            .collect();
        assert!(steps.contains(&1) && steps.contains(&-1));
    }

    #[test]
    fn seats_set_the_height_and_the_way_to_look() {
        // A chair is one half step high; its seat is 3 pixels above that.
        let (posture, way) = seat_posture("stoel", 1, 0, (0, 0));
        assert_eq!(
            posture,
            Posture::Sit {
                hip: 3,
                back: 4,
                floor: -16
            }
        );
        assert_eq!(way, Direction::SouthWest);
        // A bar stool is two half steps: the feet hang far above the floor.
        let (Posture::Sit { hip, floor, .. }, way) = seat_posture("barkruk", 2, 6, (0, 0)) else {
            panic!("sits");
        };
        assert_eq!((hip, floor), (-2, -32));
        assert_eq!(way, Direction::SouthEast);
        // On a bed you lie down.
        assert_eq!(
            seat_posture("bed", 1, 2, (1, 0)).0,
            Posture::Lie {
                bed: Bed::Bed,
                rot: 2,
                dx: 1,
                dy: 0
            }
        );
    }

    #[test]
    fn sitting_and_lying_is_drawn_over_the_seat() {
        use crate::spul::{catalogue, item_translation};
        use pixelplein_world::Item;
        let sittable = catalogue().iter().filter(|def| def.sittable && !def.wall);
        for def in sittable {
            for rot in [0, 2, 4, 6] {
                let item = Item {
                    shape: def.shape(),
                    pos: TilePos::new(3, 3),
                    rot,
                    z: 0,
                };
                let spul = item_translation(&item).z;
                let near = spul - layer::ITEM + layer::NEAR_SPUL;
                let (w, l) = item.shape.size(rot);
                for dx in 0..w {
                    for dy in 0..l {
                        let tile = TilePos::new(3 + dx, 3 + dy);
                        let (posture, _) =
                            seat_posture(&def.key, def.height, rot, (dx as i8, dy as i8));
                        let rows = rows_to_front(tile, item.pos, (w, l));
                        let z = tile_translation(tile, 1, layer::AVATAR).z
                            + seat_depth(Seated(posture, rows));
                        let what = format!("{} rot {rot} on {tile:?}", def.key);
                        assert!(z > spul, "{what}: {z} under {spul}");
                        assert!(z < near, "{what}: {z} over {near}");
                        // Still under someone on the row in front of it.
                        let next =
                            tile_translation(TilePos::new(3 + w, 3 + l - 1), 0, layer::AVATAR);
                        assert!(z < next.z, "{what}");
                    }
                }
            }
        }
        assert_eq!(seat_depth(Seated(Posture::Stand, 3)), 0.0);
    }

    #[test]
    fn sitting_avatars_take_the_posture_of_their_seat() {
        use pixelplein_world::{Item, ItemShape};
        let mut app = App::new();
        let mut spul = RoomSpul::default();
        let shape = ItemShape {
            width: 1,
            length: 1,
            height: 1,
            sittable: true,
            walkable: false,
            stackable: false,
            wall: false,
            one_way: false,
        };
        spul.furniture.insert(
            7,
            Item {
                shape,
                pos: TilePos::new(2, 2),
                rot: 4,
                z: 0,
            },
        );
        spul.defs.insert(7, "stoel".to_owned());
        app.insert_resource(spul);
        app.add_systems(Update, seat_avatars);
        let sit = |tile: TilePos| {
            (
                AvatarTile(tile),
                AvatarMotion::idle(Vec3::ZERO),
                Gesture::starting(Some(GestureKind::Sit), false),
                Facing::default(),
                Seated::default(),
            )
        };
        let on_chair = app.world_mut().spawn(sit(TilePos::new(2, 2))).id();
        let on_floor = app.world_mut().spawn(sit(TilePos::new(0, 0))).id();
        let standing = app
            .world_mut()
            .spawn((
                AvatarTile(TilePos::new(2, 2)),
                AvatarMotion::idle(Vec3::ZERO),
                Gesture::default(),
                Facing::default(),
                Seated::default(),
            ))
            .id();
        app.update();
        let world = app.world();
        assert!(matches!(
            world.get::<Seated>(on_chair).map(|s| s.0),
            Some(Posture::Sit { hip: 3, .. })
        ));
        assert_eq!(
            world.get::<Facing>(on_chair),
            Some(&Facing(Direction::NorthEast))
        );
        assert_eq!(world.get::<Seated>(on_floor).map(|s| s.0), Some(FLOOR_SIT));
        assert_eq!(
            world.get::<Seated>(standing).map(|s| s.0),
            Some(Posture::Stand)
        );
    }
}
