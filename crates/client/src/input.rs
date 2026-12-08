//! Pointer input: which tile is under the cursor, and clicks on tiles.
//!
//! A press and release of the left button that stays within
//! [`CLICK_SLOP`] pixels is a click; a longer drag pans the camera instead
//! (see [`crate::camera`]). While building, clicks go to
//! [`crate::build`] instead of walking.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pixelplein_world::TilePos;

use crate::iso::world_to_screen;
use crate::room::{self, CurrentRoom};
use crate::ui_hit::PointerOnUi;

/// How far, in logical pixels, the pointer may move between press and
/// release for it to still count as a click.
pub const CLICK_SLOP: f32 = 6.0;

/// The tile under the cursor, if any.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoveredTile(pub Option<TilePos>);

/// The player clicked on a floor tile.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileClicked(pub TilePos);

/// The player clicked on a floor tile while building
/// ([`crate::build::Building::open`]): not to walk there.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildClicked(pub TilePos);

/// Where the left button went down, while it is held.
#[derive(Resource, Default)]
pub struct PressStart(pub Option<Vec2>);

/// Hover and click handling on the room's tiles.
pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.init_resource::<HoveredTile>()
            .init_resource::<PressStart>()
            .add_message::<TileClicked>()
            .add_message::<BuildClicked>()
            .add_systems(
                PreUpdate,
                (hover_tile, click_tile)
                    .chain()
                    .after(crate::ui_hit::hit_test),
            );
    }
}

/// The world point under `cursor` (logical pixels from the top left of a
/// window of `window_size`), for a 2D camera at `camera` with orthographic
/// `scale` and the default window-size scaling.
pub fn cursor_to_world(cursor: Vec2, window_size: Vec2, camera: Vec2, scale: f32) -> Vec2 {
    let from_centre = Vec2::new(
        cursor.x - window_size.x / 2.0,
        window_size.y / 2.0 - cursor.y,
    );
    camera + from_centre * scale
}

/// The cursor in world space, if it is over the window.
fn cursor_world(window: &Window, camera: (&GlobalTransform, &Projection)) -> Option<Vec2> {
    let cursor = window.cursor_position()?;
    let (transform, projection) = camera;
    let scale = match projection {
        Projection::Orthographic(ortho) => ortho.scale,
        _ => 1.0,
    };
    Some(cursor_to_world(
        cursor,
        window.size(),
        transform.translation().truncate(),
        scale,
    ))
}

fn hover_tile(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&GlobalTransform, &Projection), With<Camera2d>>,
    current: Res<CurrentRoom>,
    mut hovered: ResMut<HoveredTile>,
) {
    let tile = windows
        .single()
        .ok()
        .zip(cameras.single().ok())
        .and_then(|(window, camera)| cursor_world(window, camera))
        .and_then(|world| current.layout.as_ref()?.pick(world_to_screen(world)));
    hovered.set_if_neq(HoveredTile(tile));
}

#[allow(clippy::too_many_arguments)]
fn click_tile(
    ui: Option<Res<PointerOnUi>>,
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    hovered: Res<HoveredTile>,
    mut press: ResMut<PressStart>,
    building: Option<Res<crate::build::Building>>,
    mut clicks: MessageWriter<TileClicked>,
    mut build_clicks: MessageWriter<BuildClicked>,
) {
    let cursor = windows.single().ok().and_then(Window::cursor_position);
    if buttons.just_pressed(MouseButton::Left) {
        press.0 = cursor;
    }
    if buttons.just_released(MouseButton::Left) {
        let start = press.0.take();
        let is_click = match (start, cursor) {
            (Some(a), Some(b)) => a.distance(b) <= CLICK_SLOP,
            _ => false,
        };
        // A click on a button or panel is not meant for the floor.
        let on_ui = ui.is_some_and(|ui| ui.any);
        if is_click
            && !on_ui
            && let Some(tile) = hovered.0
        {
            if building.is_some_and(|b| b.open) {
                build_clicks.write(BuildClicked(tile));
            } else {
                clicks.write(TileClicked(tile));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_in_the_middle_is_the_camera() {
        let size = Vec2::new(800.0, 600.0);
        let cam = Vec2::new(10.0, -20.0);
        assert_eq!(cursor_to_world(size / 2.0, size, cam, 1.0), cam);
        // Right and down on screen is +x and -y in the world, scaled.
        assert_eq!(
            cursor_to_world(Vec2::new(500.0, 400.0), size, cam, 2.0),
            Vec2::new(210.0, -220.0)
        );
    }
}
