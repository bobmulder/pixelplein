//! The avatars (design 2.2, style "Grote koppen"): block figures with a
//! big head, drawn by [`crate::figuur`] from each avatar's [`Appearance`].
//! They appear on [`AvatarAppeared`], glide from tile to tile in
//! [`TICK_SECONDS`] on [`AvatarStepped`], turn to where they walk and
//! put one leg in front of the other on the way. Gestures change the
//! frame: a raised arm to wave, both arms up and a hop to dance, lower to
//! sit. Figures move in whole pixels, so the pixel grid stays still.

use std::collections::HashMap;
use std::f32::consts::PI;

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, DiveMove, GestureKind};
use pixelplein_world::TilePos;

use crate::figuur::{self, Frame, Outfit};
use crate::iso::{layer, tile_translation};
use crate::palette;
use crate::render::WATER_SINK;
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

/// The gesture the avatar is making, and for how long.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct Gesture {
    pub kind: Option<GestureKind>,
    /// Seconds since it started.
    pub time: f32,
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
}

impl Pose {
    pub const STANDING: Self = Self {
        lift: 0.0,
        wave: false,
        arms_up: false,
        step: 0,
    };

    /// The pose for `kind` after `time` seconds.
    pub fn of(kind: Option<GestureKind>, time: f32) -> Self {
        match kind {
            None => Self::STANDING,
            Some(GestureKind::Wave) => Self {
                wave: true,
                ..Self::STANDING
            },
            Some(GestureKind::Dance) => {
                let beat = (time * 7.0).sin();
                Self {
                    lift: (beat.abs() * 3.0).round(),
                    wave: false,
                    arms_up: (time * 3.5).sin() > 0.0,
                    step: if beat > 0.0 { 1 } else { -1 },
                }
            }
            Some(GestureKind::Sit) => Self {
                lift: -SIT_DROP,
                ..Self::STANDING
            },
        }
    }
}

/// Which way the avatar looks, from its last step.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Facing {
    /// Walking away from the viewer.
    pub back: bool,
    /// Walking to the right (front) or the left (back).
    pub mirror: bool,
}

impl Facing {
    /// The facing after a step on screen by `delta` (world units, `y` up),
    /// keeping what a step straight along one screen axis does not say.
    pub fn after(self, delta: Vec2) -> Self {
        let back = if delta.y.abs() < 0.5 {
            self.back
        } else {
            delta.y > 0.0
        };
        let mirror = if delta.x.abs() < 0.5 {
            self.mirror
        } else if back {
            delta.x < 0.0
        } else {
            delta.x > 0.0
        };
        Self { back, mirror }
    }
}

/// The tile an avatar stands on or walks to, to know when it swims.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnTile(pub TilePos);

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
        let back = if self.facing.mirror { 1.0 } else { -1.0 };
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

/// The part of the avatar that bobs and poses (everything but the shadow
/// and the label).
#[derive(Component)]
pub struct Figure;

/// The name label above an avatar.
#[derive(Component)]
pub struct NameLabel;

/// The avatar's shadow on the floor; gone in the water and in the air.
#[derive(Component)]
struct Shadow;

/// Shared drawing resources. Missing in headless tests, where avatars are
/// then only positions with a label.
#[derive(Resource)]
struct AvatarAssets {
    white: Handle<ColorMaterial>,
    /// Every figure drawn so far, by look and frame.
    figures: HashMap<(Appearance, Frame), Handle<Mesh>>,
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
            Gesture {
                kind: avatar.gesture,
                time: 0.0,
            },
            AvatarMotion::idle(at),
            OnTile(avatar.pos),
            Facing::default(),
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

fn gestures(
    mut gestured: MessageReader<AvatarGestured>,
    mut avatars: Query<(&AvatarView, &mut Gesture)>,
) {
    for change in gestured.read() {
        for (view, mut gesture) in &mut avatars {
            if view.id == change.id {
                *gesture = Gesture {
                    kind: change.kind,
                    time: 0.0,
                };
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
    mut avatars: Query<(&AvatarView, &mut AvatarMotion, &mut Facing, &mut OnTile)>,
) {
    for step in stepped.read() {
        for (view, mut motion, mut facing, mut tile) in &mut avatars {
            if view.id == step.id {
                tile.0 = step.to;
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
        (
            &'static OnTile,
            Option<&'static OnPlank>,
            Option<&'static mut Airborne>,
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

/// The frame of a figure facing `facing`, `progress` into a step, posed
/// as `pose`.
pub fn frame_for(facing: Facing, walking: bool, progress: f32, pose: &Pose) -> Frame {
    let step = if walking {
        if progress < 0.5 { 1 } else { -1 }
    } else {
        pose.step
    };
    Frame {
        back: facing.back,
        mirror: facing.mirror,
        step,
        wave: pose.wave,
        arms_up: pose.arms_up,
        swim: false,
    }
}

/// How far a swimmer is drawn below its tile: the water lies
/// [`WATER_SINK`] lower, and only what is above the waterline shows.
pub const SWIM_DROP: f32 = figuur::WATERLINE + WATER_SINK - 2.0;

/// The frame of a swimmer: arms taking turns, faster on the move.
pub fn swim_frame(facing: Facing, moving: bool, time: f32) -> Frame {
    let pace = if moving { 2.6 } else { 0.9 };
    Frame {
        back: facing.back,
        mirror: facing.mirror,
        step: if (time * pace).fract() < 0.5 { 1 } else { -1 },
        wave: false,
        arms_up: false,
        swim: true,
    }
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<ResMut<AvatarAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut avatars: Avatars,
    mut figures: Figures,
    (mut shadows, current): (Query<&mut Visibility, With<Shadow>>, Res<CurrentRoom>),
) {
    let dt = time.delta_secs();
    let advance = dt / TICK_SECONDS;
    let mut assets = assets;
    let now = time.elapsed_secs();
    for (mut motion, mut gesture, mut transform, facing, look, children, (tile, plank, air)) in
        &mut avatars
    {
        if motion.progress < 1.0 {
            motion.progress = (motion.progress + advance).min(1.0);
        }
        gesture.time += dt;
        if gesture.kind == Some(GestureKind::Wave) && gesture.time >= WAVE_SECONDS {
            gesture.kind = None;
        }
        // Whole pixels only, so the pixel grid does not shimmer while
        // walking.
        let at = motion.translation();
        transform.translation = Vec3::new(at.x.round(), at.y.round(), at.z);
        let pose = Pose::of(gesture.kind, gesture.time);
        let walking = motion.progress < 1.0 && motion.from != motion.to;
        let swimming = look.0.swim
            && current
                .layout
                .as_ref()
                .is_some_and(|layout| layout.is_water(tile.0));
        let mut frame = frame_for(*facing, walking, motion.progress, &pose);
        let mut lift = motion.bob() + pose.lift;
        let mut air = air;
        let mut turn = (0.0, Vec2::ONE);
        if let Some(air) = air.as_deref_mut() {
            air.time += dt;
            let p = air.pose();
            transform.translation = Vec3::new(p.at.x.round(), p.at.y.round(), p.at.z);
            frame = Frame {
                back: air.facing.back,
                mirror: air.facing.mirror,
                arms_up: p.arms_up,
                ..Frame::default()
            };
            lift = 0.0;
            turn = (p.turn, p.scale);
        } else if let Some(plank) = plank {
            transform.translation = Vec3::new(plank.at.x.round(), plank.at.y.round(), plank.at.z);
            frame = Frame {
                back: plank.facing.back,
                mirror: plank.facing.mirror,
                ..Frame::default()
            };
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
        // Down and to the left on screen: the front view as drawn.
        assert_eq!(
            start.after(Vec2::new(-32.0, -16.0)),
            Facing {
                back: false,
                mirror: false
            }
        );
        assert_eq!(
            start.after(Vec2::new(32.0, -16.0)),
            Facing {
                back: false,
                mirror: true
            }
        );
        assert_eq!(
            start.after(Vec2::new(32.0, 16.0)),
            Facing {
                back: true,
                mirror: false
            }
        );
        assert_eq!(
            start.after(Vec2::new(-32.0, 16.0)),
            Facing {
                back: true,
                mirror: true
            }
        );
        // A step straight up keeps looking the same way sideways.
        let right = start.after(Vec2::new(32.0, -16.0));
        assert!(right.after(Vec2::new(0.0, 32.0)).back);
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
