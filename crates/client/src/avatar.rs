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
use pixelplein_protocol::{Appearance, Direction, GestureKind, Snack};
use pixelplein_world::{Height, TilePos};

use crate::figuur::{self, Frame, Outfit, Posture, View};
use crate::iso::{layer, tile_translation};
use crate::palette;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarGone, AvatarHeld, AvatarRestyled, AvatarStepped,
    CurrentRoom, RoomSpul, TICK_SECONDS,
};

/// How high the avatar bobs during a step, in pixels.
const BOB_HEIGHT: f32 = 2.0;
/// Height of the top of the head (with a hat) above the avatar's feet.
pub const HEAD_TOP: f32 = figuur::HAIR_TOP + 8.0;
/// Height of the name label's baseline above the avatar's feet.
pub const LABEL_HEIGHT: f32 = HEAD_TOP + 5.0;
/// How long a wave lasts, in seconds.
pub const WAVE_SECONDS: f32 = 2.0;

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
            // Where and how it sits is the seat's business: see
            // [`seat_posture`].
            Some(GestureKind::Sit) => Self::STANDING,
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

/// The tile an avatar stands on, or is walking to.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarTile(pub TilePos);

/// How the avatar holds its body: standing, or sitting or lying on the
/// spul it sits on.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Seated(pub Posture);

/// How an avatar sits on the item `key` of `height` half steps, turned
/// `rot`, standing on the tile `offset` from the item's first tile, and
/// the way it then looks. The seat heights and backrests are measured on
/// the drawings in `spul.rs` and `spul_ds.rs`.
pub fn seat_posture(key: &str, height: Height, rot: u8, offset: (i8, i8)) -> (Posture, Direction) {
    let facing = Direction::from_rotation(rot);
    if key == "bed" {
        let (dx, dy) = offset;
        return (Posture::Lie { rot, dx, dy }, facing);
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
        "hangmat" => (17, 0),
        "klapstoel" => (16, 3),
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
                holdings,
                start_steps,
                seat_avatars,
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
            Holding::default(),
            Facing(avatar.dir),
            AvatarTile(avatar.pos),
            Seated::default(),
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
    mut avatars: Query<(&AvatarView, &mut AvatarMotion, &mut Facing, &mut AvatarTile)>,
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

/// Puts sitting avatars in the posture of what they sit on, facing the way
/// it faces; everyone else stands.
fn seat_avatars(
    spul: Option<Res<RoomSpul>>,
    mut avatars: Query<(
        &AvatarTile,
        &AvatarMotion,
        &Gesture,
        &mut Facing,
        &mut Seated,
    )>,
) {
    for (tile, motion, gesture, mut facing, mut seated) in &mut avatars {
        let sitting = gesture.kind == Some(GestureKind::Sit) && motion.progress >= 1.0;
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
        seated.set_if_neq(Seated(posture));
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
        snack,
        posture,
    }
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<ResMut<AvatarAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut avatars: Avatars,
    mut figures: Figures,
) {
    let dt = time.delta_secs();
    let advance = dt / TICK_SECONDS;
    let mut assets = assets;
    for (mut motion, mut gesture, mut transform, facing, seated, look, holding, children) in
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
        let frame = frame_held(
            *facing,
            walking,
            motion.progress,
            &pose,
            holding.0,
            seated.0,
        );
        for &child in children {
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
                rot: 2,
                dx: 1,
                dy: 0
            }
        );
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
                Gesture {
                    kind: Some(GestureKind::Sit),
                    time: 0.0,
                },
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
                Gesture {
                    kind: None,
                    time: 0.0,
                },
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
