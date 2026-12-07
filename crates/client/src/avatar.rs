//! The avatars: round "marble" figures (design 2.2) with an egg-shaped
//! body, a round head, two dot eyes, short arms and a name label. They
//! appear on [`AvatarAppeared`], glide from tile to tile in
//! [`TICK_SECONDS`] on [`AvatarStepped`] and bob once per step; there is no
//! frame animation.

use bevy::prelude::*;
use pixelplein_world::TilePos;

use crate::iso::{layer, tile_translation};
use crate::palette;
use crate::room::{self, AvatarAppeared, AvatarGone, AvatarStepped, CurrentRoom, TICK_SECONDS};

/// How high the avatar bobs during a step, in pixels.
const BOB_HEIGHT: f32 = 4.0;
/// How far the eyes move sideways to look where the avatar walks.
const LOOK_OFFSET: f32 = 3.0;
/// Height of the name label's baseline above the avatar's feet.
pub const LABEL_HEIGHT: f32 = 52.0;
/// Height of the top of the head above the avatar's feet.
pub const HEAD_TOP: f32 = 47.0;

/// An avatar on screen, for the avatar with this id in the room.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvatarView {
    pub id: u32,
}

/// The avatar's name, for chat balloons.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct AvatarName(pub String);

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
        (t * std::f32::consts::PI).sin() * BOB_HEIGHT
    }
}

/// The part of the avatar that bobs (everything but the shadow).
#[derive(Component)]
struct Figure;

/// One of the two eyes, with its resting x position.
#[derive(Component)]
struct Eye {
    rest_x: f32,
}

/// The name label above an avatar.
#[derive(Component)]
pub struct NameLabel;

/// Meshes and materials shared by all avatars.
#[derive(Resource)]
struct AvatarLook {
    bodies: Vec<Handle<ColorMaterial>>,
    skin: Handle<ColorMaterial>,
    ink: Handle<ColorMaterial>,
    shadow: Handle<ColorMaterial>,
    body_mesh: Handle<Mesh>,
    head_mesh: Handle<Mesh>,
    eye_mesh: Handle<Mesh>,
    arm_mesh: Handle<Mesh>,
    shadow_mesh: Handle<Mesh>,
}

/// Spawns and removes avatars and moves them on [`AvatarStepped`].
pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_systems(Startup, load_look).add_systems(
            Update,
            (
                clear_on_new_room,
                spawn_avatars,
                remove_avatars,
                start_steps,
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

fn load_look(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
) {
    // Headless tests run without assets: avatars are then positions only.
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    commands.insert_resource(AvatarLook {
        bodies: palette::AVATAR_BODIES
            .iter()
            .map(|&color| materials.add(color))
            .collect(),
        skin: materials.add(palette::AVATAR_SKIN),
        ink: materials.add(palette::INK),
        shadow: materials.add(ColorMaterial {
            color: palette::SHADOW,
            alpha_mode: bevy::sprite_render::AlphaMode2d::Blend,
            ..default()
        }),
        body_mesh: meshes.add(Ellipse::new(12.0, 15.0)),
        head_mesh: meshes.add(Circle::new(10.0)),
        eye_mesh: meshes.add(Ellipse::new(1.6, 2.4)),
        arm_mesh: meshes.add(Ellipse::new(3.5, 6.0)),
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
    look: Option<Res<AvatarLook>>,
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
        let mut root = commands.spawn((
            AvatarView { id: avatar.id },
            AvatarName(avatar.name.clone()),
            AvatarMotion::idle(at),
            Transform::from_translation(at),
            Visibility::default(),
        ));
        let own = current.own == Some(avatar.id);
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
        });
        // Without the shared look (in headless tests) the avatar is only a
        // position and a label.
        let Some(look) = &look else {
            continue;
        };
        let body = look.bodies[avatar.id as usize % look.bodies.len()].clone();
        root.with_children(|root| {
            root.spawn((
                Mesh2d(look.shadow_mesh.clone()),
                MeshMaterial2d(look.shadow.clone()),
                Transform::from_xyz(0.0, 0.0, 0.01),
            ));
            root.spawn((Figure, Transform::default(), Visibility::default()))
                .with_children(|figure| {
                    for side in [-1.0, 1.0] {
                        figure.spawn((
                            Mesh2d(look.arm_mesh.clone()),
                            MeshMaterial2d(look.skin.clone()),
                            Transform::from_xyz(side * 11.5, 14.0, 0.02)
                                .with_rotation(Quat::from_rotation_z(side * 0.45)),
                        ));
                    }
                    figure.spawn((
                        Mesh2d(look.body_mesh.clone()),
                        MeshMaterial2d(body),
                        Transform::from_xyz(0.0, 17.0, 0.03),
                    ));
                    figure.spawn((
                        Mesh2d(look.head_mesh.clone()),
                        MeshMaterial2d(look.skin.clone()),
                        Transform::from_xyz(0.0, 37.0, 0.04),
                    ));
                    for side in [-1.0, 1.0] {
                        let rest_x = side * 3.5;
                        figure.spawn((
                            Eye { rest_x },
                            Mesh2d(look.eye_mesh.clone()),
                            MeshMaterial2d(look.ink.clone()),
                            Transform::from_xyz(rest_x, 38.0, 0.05),
                        ));
                    }
                });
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
        &'static mut Transform,
        &'static Children,
    ),
    Without<Figure>,
>;
type Figures<'w, 's> =
    Query<'w, 's, (&'static mut Transform, &'static Children), (With<Figure>, Without<Eye>)>;
type Eyes<'w, 's> =
    Query<'w, 's, (&'static Eye, &'static mut Transform), (Without<Figure>, Without<AvatarMotion>)>;

fn animate(time: Res<Time>, mut avatars: Avatars, mut figures: Figures, mut eyes: Eyes) {
    let advance = time.delta_secs() / TICK_SECONDS;
    for (mut motion, mut transform, children) in &mut avatars {
        if motion.progress < 1.0 {
            motion.progress = (motion.progress + advance).min(1.0);
        }
        transform.translation = motion.translation();
        let dx = motion.to.x - motion.from.x;
        let look = if dx.abs() < 0.5 { 0.0 } else { dx.signum() };
        for &child in children {
            let Ok((mut figure, parts)) = figures.get_mut(child) else {
                continue;
            };
            figure.translation.y = motion.bob();
            for &part in parts {
                if let Ok((eye, mut eye_transform)) = eyes.get_mut(part) {
                    eye_transform.translation.x = eye.rest_x + look * LOOK_OFFSET;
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
}
