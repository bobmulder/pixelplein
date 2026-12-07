//! The 2D camera: starts centred on the room, pans when dragged with the
//! left mouse button and zooms with the scroll wheel.

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pixelplein_world::{RoomLayout, tile_to_screen};

use crate::input::{CLICK_SLOP, PressStart};
use crate::iso::screen_to_world;
use crate::room::{self, CurrentRoom};

/// Closest zoom (smaller scale is larger on screen).
pub const MIN_SCALE: f32 = 0.5;
/// Farthest zoom.
pub const MAX_SCALE: f32 = 2.5;
/// Scale change per scroll-wheel line.
const ZOOM_STEP: f32 = 1.1;
/// Pixels that make up one scroll-wheel line on touchpads.
const PIXELS_PER_LINE: f32 = 40.0;

/// Camera set-up, panning and zooming.
pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.init_resource::<Dragging>()
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (centre_on_room.in_set(room::RoomSystems::Views), pan, zoom),
            );
    }
}

/// Whether the current left-button press has become a drag.
#[derive(Resource, Default)]
struct Dragging {
    active: bool,
    last: Option<Vec2>,
}

/// Centre of the room's floor in world space.
pub fn room_centre(layout: &RoomLayout) -> Vec2 {
    let mut bounds: Option<Rect> = None;
    for (pos, z) in layout.tiles() {
        let p = screen_to_world(tile_to_screen(pos, z));
        bounds = Some(match bounds {
            Some(rect) => rect.union_point(p),
            None => Rect::from_center_size(p, Vec2::ZERO),
        });
    }
    bounds.map_or(Vec2::ZERO, |rect| rect.center())
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Centres the camera on a plek when it appears.
fn centre_on_room(current: Res<CurrentRoom>, mut cameras: Query<&mut Transform, With<Camera2d>>) {
    if !current.is_changed() {
        return;
    }
    let Some(layout) = &current.layout else {
        return;
    };
    // A little above the floor's centre, so the walls fit as well.
    let centre = room_centre(layout) + Vec2::new(0.0, 24.0);
    for mut transform in &mut cameras {
        transform.translation = centre.extend(transform.translation.z);
    }
}

fn pan(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    press: Res<PressStart>,
    mut dragging: ResMut<Dragging>,
    mut cameras: Query<(&mut Transform, &Projection), With<Camera2d>>,
) {
    let cursor = windows.single().ok().and_then(Window::cursor_position);
    if !buttons.pressed(MouseButton::Left) {
        *dragging = Dragging::default();
        return;
    }
    let (Some(cursor), Some(start)) = (cursor, press.0) else {
        return;
    };
    if !dragging.active && cursor.distance(start) > CLICK_SLOP {
        dragging.active = true;
        dragging.last = Some(start);
    }
    if !dragging.active {
        return;
    }
    let delta = cursor - dragging.last.unwrap_or(cursor);
    dragging.last = Some(cursor);
    for (mut transform, projection) in &mut cameras {
        let scale = match projection {
            Projection::Orthographic(ortho) => ortho.scale,
            _ => 1.0,
        };
        // Drag the room along with the pointer.
        transform.translation.x -= delta.x * scale;
        transform.translation.y += delta.y * scale;
    }
}

fn zoom(
    scroll: Res<AccumulatedMouseScroll>,
    mut projections: Query<&mut Projection, With<Camera2d>>,
) {
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
    };
    if lines == 0.0 {
        return;
    }
    for mut projection in &mut projections {
        if let Projection::Orthographic(ortho) = projection.as_mut() {
            ortho.scale = (ortho.scale * ZOOM_STEP.powf(-lines)).clamp(MIN_SCALE, MAX_SCALE);
        }
    }
}
