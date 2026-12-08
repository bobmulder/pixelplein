//! The avatars: round "marble" figures (design 2.2) with an egg-shaped
//! body, a round head, two eyes, short arms and a name label. Skin, body
//! colour, pattern, hat and eyes come from each avatar's
//! [`Appearance`]. They appear on [`AvatarAppeared`], glide from tile to
//! tile in [`TICK_SECONDS`] on [`AvatarStepped`] and bob once per step;
//! gestures (wave, dance, sit) move the whole figure. There is no frame
//! animation. In the pixel style every round part is a "marble" (outline,
//! shaded crescent, glint) and figures move in whole pixels.

use std::f32::consts::PI;

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, Eyes, GestureKind, Hat, Pattern};
use pixelplein_world::TilePos;

use crate::iso::{layer, tile_translation};
use crate::palette;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarGone, AvatarRestyled, AvatarStepped, CurrentRoom,
    TICK_SECONDS,
};
use crate::shape::ShapeBuilder;

/// How high the avatar bobs during a step, in pixels.
const BOB_HEIGHT: f32 = 4.0;
/// How far the eyes move sideways to look where the avatar walks.
const LOOK_OFFSET: f32 = 3.0;
/// Height of the name label's baseline above the avatar's feet.
pub const LABEL_HEIGHT: f32 = 58.0;
/// Height of the top of the head (with a hat) above the avatar's feet.
pub const HEAD_TOP: f32 = 53.0;
/// How long a wave lasts, in seconds.
pub const WAVE_SECONDS: f32 = 2.0;
/// How much lower a sitting avatar is drawn.
const SIT_DROP: f32 = 8.0;

const BODY_CENTRE: Vec2 = Vec2::new(0.0, 17.0);
const BODY_RADII: Vec2 = Vec2::new(12.0, 15.0);
const HEAD_CENTRE: Vec2 = Vec2::new(0.0, 37.0);
const HEAD_RADIUS: f32 = 10.0;
const EYE_HEIGHT: f32 = 38.0;
const SHOULDER: Vec2 = Vec2::new(10.0, 21.0);
/// The cheeks.
const BLUSH: Color = Color::srgb(0.941, 0.541, 0.541);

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
    /// Tilt of the figure, in radians.
    pub tilt: f32,
    /// Vertical scale of the figure.
    pub squash: f32,
    /// Rotation of the left and right arm around the shoulder; 0 hangs
    /// straight down, positive turns away from the body.
    pub arms: [f32; 2],
}

impl Pose {
    pub const STANDING: Self = Self {
        lift: 0.0,
        tilt: 0.0,
        squash: 1.0,
        arms: [0.45, 0.45],
    };

    /// The pose for `kind` after `time` seconds.
    pub fn of(kind: Option<GestureKind>, time: f32) -> Self {
        match kind {
            None => Self::STANDING,
            Some(GestureKind::Wave) => Self {
                arms: [0.45, 2.5 + (time * 12.0).sin() * 0.35],
                ..Self::STANDING
            },
            Some(GestureKind::Dance) => {
                let beat = (time * 7.0).sin();
                Self {
                    lift: beat.abs() * 3.0,
                    tilt: beat * 0.18,
                    squash: 1.0,
                    arms: [1.3 + beat * 0.5, 1.3 - beat * 0.5],
                }
            }
            Some(GestureKind::Sit) => Self {
                lift: -SIT_DROP,
                tilt: 0.0,
                squash: 0.92,
                arms: [0.9, 0.9],
            },
        }
    }
}

/// The part of the avatar that bobs and poses (everything but the shadow
/// and the label).
#[derive(Component)]
pub struct Figure;

/// One arm; `side` is -1 for the left, 1 for the right.
#[derive(Component)]
struct Arm {
    side: f32,
}

/// The eyes, which look where the avatar walks.
#[derive(Component)]
struct EyePair;

/// The name label above an avatar.
#[derive(Component)]
pub struct NameLabel;

/// Shared drawing resources. Missing in headless tests, where avatars are
/// then only positions with a label.
#[derive(Resource)]
struct AvatarAssets {
    white: Handle<ColorMaterial>,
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

fn skin_colour(appearance: &Appearance) -> Color {
    palette::SKIN_TONES[usize::from(appearance.skin) % palette::SKIN_TONES.len()]
}

/// Body, pattern, head and hat in one mesh.
pub fn figure_shape(appearance: &Appearance) -> ShapeBuilder {
    let body = body_colour(appearance);
    let skin = skin_colour(appearance);
    let mut shape = ShapeBuilder::new();
    shape.marble(BODY_CENTRE, BODY_RADII.x, BODY_RADII.y, body);
    let shade = palette::lighter(body, 0.5);
    match appearance.pattern {
        Pattern::Plain => {}
        Pattern::Stripes => {
            for dy in [-7.0, 1.0] {
                // Half the body's width at this height, inside the outline.
                let half = BODY_RADII.x * (1.0 - (dy / BODY_RADII.y) * (dy / BODY_RADII.y)).sqrt();
                let at = BODY_CENTRE + Vec2::new(0.0, dy);
                shape.quad(
                    at + Vec2::new(-half + 1.0, 0.0),
                    at + Vec2::new(half - 2.0, 0.0),
                    at + Vec2::new(half - 2.0, 2.0),
                    at + Vec2::new(-half + 1.0, 2.0),
                    shade,
                );
            }
        }
        Pattern::Dots => {
            for (x, y) in [
                (-5.0, 4.0),
                (4.0, 7.0),
                (-2.0, -3.0),
                (6.0, -4.0),
                (-6.0, -8.0),
            ] {
                let at = BODY_CENTRE + Vec2::new(x, y);
                shape.quad(
                    at,
                    at + Vec2::X * 2.0,
                    at + Vec2::splat(2.0),
                    at + Vec2::Y * 2.0,
                    shade,
                );
            }
        }
    }
    shape.marble(HEAD_CENTRE, HEAD_RADIUS, HEAD_RADIUS, skin);
    // Two blushing cheeks, 2 by 1 pixels.
    for x in [-7.0, 5.0] {
        let at = HEAD_CENTRE + Vec2::new(x, -4.0);
        shape.quad(
            at,
            at + Vec2::X * 2.0,
            at + Vec2::new(2.0, 1.0),
            at + Vec2::Y,
            BLUSH,
        );
    }
    hat_shape(&mut shape, appearance.hat, body);
    shape
}

fn hat_shape(shape: &mut ShapeBuilder, hat: Hat, body: Color) {
    let top = HEAD_CENTRE.y + HEAD_RADIUS;
    match hat {
        Hat::None => {}
        Hat::Cap => {
            let colour = palette::darker(body, 0.35);
            let base = HEAD_CENTRE + Vec2::new(0.0, 3.0);
            shape.ellipse_part(base, 11.6, 9.5, 0.0, PI, palette::outline(colour));
            shape.ellipse(
                base + Vec2::new(7.0, 0.5),
                8.5,
                3.2,
                palette::outline(colour),
            );
            shape.ellipse_part(base, 10.6, 8.5, 0.0, PI, colour);
            // The peak sticks out to the front right.
            shape.ellipse(
                base + Vec2::new(7.0, 0.5),
                7.5,
                2.2,
                palette::darker(colour, 0.2),
            );
        }
        Hat::Beanie => {
            let colour = palette::lighter(body, 0.35);
            let base = HEAD_CENTRE + Vec2::new(0.0, 2.0);
            shape.ellipse_part(base, 11.8, 11.0, 0.0, PI, palette::outline(colour));
            shape.ellipse(
                Vec2::new(0.0, base.y + 11.0),
                4.2,
                4.2,
                palette::outline(palette::ACCENT),
            );
            shape.ellipse_part(base, 10.8, 10.0, 0.0, PI, colour);
            shape.quad(
                base + Vec2::new(-11.2, -1.5),
                base + Vec2::new(11.2, -1.5),
                base + Vec2::new(11.2, 2.0),
                base + Vec2::new(-11.2, 2.0),
                palette::darker(colour, 0.15),
            );
            shape.ellipse(Vec2::new(0.0, base.y + 11.0), 3.2, 3.2, palette::ACCENT);
        }
        Hat::Crown => {
            let base = top - 3.0;
            let rim = palette::outline(palette::GOLD);
            shape.quad(
                Vec2::new(-8.0, base - 1.0),
                Vec2::new(8.0, base - 1.0),
                Vec2::new(8.0, base + 4.5),
                Vec2::new(-8.0, base + 4.5),
                rim,
            );
            for x in [-7.0, -2.0, 3.0] {
                shape.polygon(
                    &[
                        Vec2::new(x - 1.0, base + 3.5),
                        Vec2::new(x + 5.0, base + 3.5),
                        Vec2::new(x + 2.0, base + 10.0),
                    ],
                    rim,
                );
            }
            shape.quad(
                Vec2::new(-7.0, base),
                Vec2::new(7.0, base),
                Vec2::new(7.0, base + 3.5),
                Vec2::new(-7.0, base + 3.5),
                palette::GOLD,
            );
            for x in [-7.0, -2.0, 3.0] {
                shape.polygon(
                    &[
                        Vec2::new(x, base + 3.5),
                        Vec2::new(x + 4.0, base + 3.5),
                        Vec2::new(x + 2.0, base + 8.5),
                    ],
                    palette::GOLD,
                );
            }
            shape.ellipse(
                Vec2::new(0.0, base + 1.8),
                1.2,
                1.2,
                palette::BODY_COLOURS[6],
            );
        }
        Hat::Headphones => {
            let dark = palette::INK;
            shape.arc_band(
                HEAD_CENTRE,
                Vec2::splat(HEAD_RADIUS + 0.5),
                Vec2::splat(HEAD_RADIUS + 2.5),
                0.15,
                PI - 0.15,
                dark,
            );
            for side in [-1.0, 1.0] {
                let at = HEAD_CENTRE + Vec2::new(side * (HEAD_RADIUS + 0.5), -1.0);
                let cup = palette::darker(body, 0.3);
                shape.ellipse(at, 4.2, 5.6, palette::outline(cup));
                shape.ellipse(at, 3.2, 4.6, cup);
            }
        }
    }
}

/// Both eyes in one mesh, centred on the face.
pub fn eyes_shape(eyes: Eyes) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    for side in [-1.0, 1.0] {
        let at = Vec2::new(side * 3.5, 0.0);
        match eyes {
            Eyes::Dots => {
                // 2 by 3 pixels of ink with one white glint pixel on top.
                let corner = at + Vec2::new(-1.0, -1.5);
                shape.quad(
                    corner,
                    corner + Vec2::X * 2.0,
                    corner + Vec2::new(2.0, 3.0),
                    corner + Vec2::Y * 3.0,
                    palette::INK,
                );
                let glint = corner + Vec2::new(0.0, 2.0);
                shape.quad(
                    glint,
                    glint + Vec2::X,
                    glint + Vec2::ONE,
                    glint + Vec2::Y,
                    Color::WHITE,
                );
            }
            Eyes::Round => {
                shape.ellipse(at, 2.8, 2.8, Color::WHITE);
                shape.ellipse(at + Vec2::new(0.4, -0.3), 1.5, 1.5, palette::INK);
            }
            Eyes::Sleepy => {
                shape.quad(
                    at + Vec2::new(-2.2, -0.6),
                    at + Vec2::new(2.2, -0.6),
                    at + Vec2::new(2.2, 0.6),
                    at + Vec2::new(-2.2, 0.6),
                    palette::INK,
                );
            }
            Eyes::Happy => {
                // An upside-down V: two short slanted strokes.
                for dir in [-1.0, 1.0] {
                    let outer = at + Vec2::new(dir * 2.2, -1.0);
                    let peak = at + Vec2::new(0.0, 1.2);
                    let w = Vec2::new(0.0, 0.9);
                    shape.quad(
                        outer - w,
                        peak - w,
                        peak + w * 0.2,
                        outer + w * 0.2,
                        palette::INK,
                    );
                }
            }
        }
    }
    shape
}

/// One arm, hanging down from the shoulder (the origin).
pub fn arm_shape(skin: Color) -> ShapeBuilder {
    let mut shape = ShapeBuilder::new();
    shape.ellipse(Vec2::new(0.0, -5.0), 4.3, 7.0, palette::outline(skin));
    shape.ellipse(Vec2::new(0.0, -5.0), 3.3, 6.0, skin);
    shape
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
            root.spawn((Figure, Transform::default(), Visibility::default()));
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
                *gesture = Gesture {
                    kind: change.kind,
                    time: 0.0,
                };
            }
        }
    }
}

/// (Re)builds the figure of every avatar whose look is new or changed.
fn draw_figures(
    mut commands: Commands,
    assets: Option<Res<AvatarAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    avatars: Query<(&Look, &Children), Changed<Look>>,
    figures: Query<Entity, With<Figure>>,
) {
    let (Some(assets), Some(meshes)) = (assets, meshes.as_mut()) else {
        return;
    };
    for (look, children) in &avatars {
        let Some(figure) = children.iter().find(|&c| figures.contains(c)) else {
            continue;
        };
        let appearance = look.0;
        let skin = skin_colour(&appearance);
        let body = meshes.add(figure_shape(&appearance).build());
        let eyes = meshes.add(eyes_shape(appearance.eyes).build());
        let arm = meshes.add(arm_shape(skin).build());
        let white = assets.white.clone();
        commands
            .entity(figure)
            .despawn_children()
            .with_children(|parts| {
                for side in [-1.0, 1.0] {
                    parts.spawn((
                        Arm { side },
                        Mesh2d(arm.clone()),
                        MeshMaterial2d(white.clone()),
                        Transform::from_xyz(side * SHOULDER.x, SHOULDER.y, 0.02),
                    ));
                }
                parts.spawn((
                    Mesh2d(body),
                    MeshMaterial2d(white.clone()),
                    Transform::from_xyz(0.0, 0.0, 0.03),
                ));
                parts.spawn((
                    EyePair,
                    Mesh2d(eyes),
                    MeshMaterial2d(white),
                    Transform::from_xyz(0.0, EYE_HEIGHT, 0.05),
                ));
            });
    }
}

fn start_steps(
    mut stepped: MessageReader<AvatarStepped>,
    mut avatars: Query<(&AvatarView, &mut AvatarMotion)>,
) {
    for step in stepped.read() {
        for (view, mut motion) in &mut avatars {
            if view.id == step.id {
                let from = motion.translation();
                *motion = AvatarMotion {
                    from,
                    to: standing_translation(step.to, step.z),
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
        &'static Children,
    ),
    Without<Figure>,
>;
type Figures<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static Children),
    (
        With<Figure>,
        Without<AvatarMotion>,
        Without<Arm>,
        Without<EyePair>,
    ),
>;
type Parts<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, Option<&'static Arm>, Has<EyePair>),
    (Without<Figure>, Without<AvatarMotion>),
>;

fn animate(time: Res<Time>, mut avatars: Avatars, mut figures: Figures, mut parts: Parts) {
    let dt = time.delta_secs();
    let advance = dt / TICK_SECONDS;
    for (mut motion, mut gesture, mut transform, children) in &mut avatars {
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
        let dx = motion.to.x - motion.from.x;
        let look = if dx.abs() < 0.5 { 0.0 } else { dx.signum() };
        let pose = Pose::of(gesture.kind, gesture.time);
        for &child in children {
            let Ok((mut figure, figure_parts)) = figures.get_mut(child) else {
                continue;
            };
            figure.translation.y = (motion.bob() + pose.lift).round();
            figure.rotation = Quat::from_rotation_z(pose.tilt);
            figure.scale.y = pose.squash;
            for &part in figure_parts {
                let Ok((mut part_transform, arm, is_eyes)) = parts.get_mut(part) else {
                    continue;
                };
                if let Some(arm) = arm {
                    let angle = if arm.side < 0.0 {
                        pose.arms[0]
                    } else {
                        pose.arms[1]
                    };
                    part_transform.rotation = Quat::from_rotation_z(arm.side * angle);
                } else if is_eyes {
                    part_transform.translation.x = look * LOOK_OFFSET;
                }
            }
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
    fn every_look_draws() {
        let plain = figure_shape(&Appearance::default()).triangle_count();
        assert!(plain > 0);
        for hat in Hat::ALL {
            for pattern in Pattern::ALL {
                let look = Appearance {
                    hat,
                    pattern,
                    ..Appearance::default()
                };
                let count = figure_shape(&look).triangle_count();
                let plainer = hat == Hat::None && pattern == Pattern::Plain;
                assert_eq!(count == plain, plainer, "{hat:?} {pattern:?}");
            }
        }
        for eyes in Eyes::ALL {
            assert!(eyes_shape(eyes).triangle_count() >= 2, "{eyes:?}");
        }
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
        // Waving lifts the right arm above the shoulder.
        assert!(Pose::of(Some(GestureKind::Wave), 0.3).arms[1] > PI / 2.0);
        assert_eq!(Pose::of(Some(GestureKind::Wave), 0.3).arms[0], 0.45);
        // Sitting is lower, dancing sways.
        assert!(Pose::of(Some(GestureKind::Sit), 1.0).lift < 0.0);
        let sway: Vec<f32> = (0..20)
            .map(|i| Pose::of(Some(GestureKind::Dance), i as f32 * 0.1).tilt)
            .collect();
        assert!(sway.iter().any(|t| *t > 0.1) && sway.iter().any(|t| *t < -0.1));
    }
}
