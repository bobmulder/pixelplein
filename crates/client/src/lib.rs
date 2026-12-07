//! Pixelplein game client.
//!
//! In milestone M0 the client opens an empty window (or canvas in the
//! browser) in the Pixelplein background colour. Rendering, input and
//! networking follow in M4 and M5.

use bevy::prelude::*;

/// Warm cream background from the Pixelplein palette.
pub const BACKGROUND: Color = Color::srgb(0.98, 0.95, 0.89);

/// Title of the native window.
pub const WINDOW_TITLE: &str = "Pixelplein";

/// Sets up the background and a 2D camera. Kept separate from the window
/// plugins so it can run headless in tests.
pub struct PixelpleinPlugin;

impl Plugin for PixelpleinPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(BACKGROUND))
            .add_systems(Startup, spawn_camera);
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Builds the full client app with window and renderer.
pub fn app() -> App {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: WINDOW_TITLE.to_owned(),
            // In the browser: draw into <canvas id="pixelplein"> and follow its size.
            canvas: Some("#pixelplein".to_owned()),
            fit_canvas_to_parent: true,
            prevent_default_event_handling: true,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(PixelpleinPlugin);
    app
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spawns_one_camera_headless() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PixelpleinPlugin);
        app.update();

        let cameras = app
            .world_mut()
            .query::<&Camera2d>()
            .iter(app.world())
            .count();
        assert_eq!(cameras, 1);
        assert_eq!(app.world().resource::<ClearColor>().0, BACKGROUND);
    }
}
