//! Pixelplein game client.
//!
//! Since milestone M4 the client draws a plek in 2:1 isometry and lets the
//! player walk around it by clicking tiles. It runs in offline mode: a
//! local [`pixelplein_world::Room`] stands in for the server (design 3.7).
//! Networking follows in M5.
//!
//! | Plugin | Task |
//! |---|---|
//! | [`render::IsoRenderPlugin`] | Floor, walls, door and hover marker as meshes. |
//! | [`avatar::AvatarPlugin`] | The avatar, gliding from tile to tile. |
//! | [`camera::CameraPlugin`] | Drag to pan, scroll to zoom. |
//! | [`input::InputPlugin`] | Cursor to tile, clicks on tiles. |
//! | [`offline::OfflinePlugin`] | The local room: route on click, tick every 500 ms. |

use bevy::prelude::*;

pub mod avatar;
pub mod camera;
pub mod input;
pub mod iso;
pub mod offline;
pub mod palette;
pub mod render;
pub mod shape;

pub use palette::BACKGROUND;

/// Title of the native window.
pub const WINDOW_TITLE: &str = "Pixelplein";

/// Everything that makes up the game, without window or renderer set-up,
/// so tests can run it headless next to their own plugins.
pub struct PixelpleinPlugin;

impl Plugin for PixelpleinPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(BACKGROUND)).add_plugins((
            offline::OfflinePlugin,
            input::InputPlugin,
            camera::CameraPlugin,
            render::IsoRenderPlugin,
            avatar::AvatarPlugin,
        ));
    }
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
