//! The avatars (design 2.2, style "Grote koppen"): block figures with a
//! big head, drawn by [`crate::figuur`] from each avatar's [`Appearance`].
//! They appear on [`AvatarAppeared`], glide from tile to tile in
//! [`TICK_SECONDS`] on [`AvatarStepped`], turn to where they walk and
//! put one leg in front of the other on the way. Gestures change the
//! frame: a raised arm to wave, both arms up and a hop to dance, lower to
//! sit, a jump, clapping hands, a pointing arm, and a face for a moment
//! (laughing, a wink, surprised, sad, angry). A sleeper shuts its eyes and
//! z's rise next to its head. Figures move in whole pixels, so the pixel
//! grid stays still.

use std::collections::HashMap;
use std::f32::consts::PI;

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, Direction, GestureKind};
use pixelplein_world::TilePos;

use crate::figuur::{self, Emote, Expression, Frame, Outfit, View};
use crate::iso::{layer, tile_translation};
use crate::palette;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarGone, AvatarRestyled, AvatarStepped, CurrentRoom,
    TICK_SECONDS,
};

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
/// How much lower a sitting avatar is drawn.
const SIT_DROP: f32 = 8.0;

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

/// The step the avatar is drawing: from one translation to the next.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct AvatarMotion {
    pub from: Vec3,
    pub to: Vec3,
    /// 0 at the start of a step, 1 when it has arrived.
    pub progress: f32,
}

impl AvatarMotion {
    /// Standing still at `at`.
    pub fn idle(at: Vec3) -> Self {
        Self {
            from: at,
            to: at,
            progress: 1.0,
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

    /// Height of the bob above the floor.
    pub fn bob(&self) -> f32 {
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
            Some(GestureKind::Sit) => Self {
                lift: -SIT_DROP,
                ..Self::STANDING
            },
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
                spawn_avatars,
                remove_avatars,
                restyle,
                gestures,
                start_steps,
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
            Facing(avatar.dir),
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
    mut avatars: Query<(&AvatarView, &mut AvatarMotion, &mut Facing)>,
) {
    for step in stepped.read() {
        for (view, mut motion, mut facing) in &mut avatars {
            if view.id == step.id {
                let from = motion.translation();
                let to = standing_translation(step.to, step.z);
                *facing = facing.after((to - from).truncate());
                *motion = AvatarMotion {
                    from,
                    to,
                    progress: 0.0,
                };
            }
        }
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
        &'static Look,
        &'static Children,
    ),
    Without<Figure>,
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
    (With<Figure>, Without<AvatarMotion>),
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
    (Without<Figure>, Without<AvatarMotion>),
>;

/// The frame of a figure facing `facing`, `progress` into a step, posed
/// as `pose`.
pub fn frame_for(facing: Facing, walking: bool, progress: f32, pose: &Pose) -> Frame {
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
    }
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<ResMut<AvatarAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut avatars: Avatars,
    mut figures: Figures,
    mut emotes: Emotes,
) {
    let dt = time.delta_secs();
    let advance = dt / TICK_SECONDS;
    let mut assets = assets;
    for (mut motion, mut gesture, mut transform, facing, look, children) in &mut avatars {
        if motion.progress < 1.0 {
            motion.progress = (motion.progress + advance).min(1.0);
        }
        gesture.advance(dt);
        // Whole pixels only, so the pixel grid does not shimmer while
        // walking.
        let at = motion.translation();
        transform.translation = Vec3::new(at.x.round(), at.y.round(), at.z);
        let pose = Pose::of_gesture(&gesture);
        let walking = motion.progress < 1.0 && motion.from != motion.to;
        let frame = frame_for(*facing, walking, motion.progress, &pose);
        for &child in children {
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
            figure.translation.y = (motion.bob() + pose.lift).round();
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
    fn motion_glides_and_bobs() {
        let from = Vec3::new(0.0, 0.0, 10.0);
        let to = Vec3::new(32.0, -16.0, 12.0);
        let mut motion = AvatarMotion {
            from,
            to,
            progress: 0.0,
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
        .map(|d| frame_for(Facing(d), false, 1.0, &pose))
        .collect();
        assert_eq!(frames.len(), 8);
    }

    #[test]
    fn walking_alternates_the_legs() {
        let pose = Pose::STANDING;
        let a = frame_for(Facing::default(), true, 0.2, &pose);
        let b = frame_for(Facing::default(), true, 0.7, &pose);
        assert_ne!(a.step, b.step);
        assert_eq!(frame_for(Facing::default(), false, 1.0, &pose).step, 0);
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
        assert!(pose.lift < 0.0);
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
    }

    #[test]
    fn poses_for_gestures() {
        assert_eq!(Pose::of(None, 3.0), Pose::STANDING);
        assert!(Pose::of(Some(GestureKind::Wave), 0.3).wave);
        assert!(Pose::of(Some(GestureKind::Sit), 1.0).lift < 0.0);
        let steps: Vec<i8> = (0..20)
            .map(|i| Pose::of(Some(GestureKind::Dance), i as f32 * 0.1).step)
            .collect();
        assert!(steps.contains(&1) && steps.contains(&-1));
    }
}
