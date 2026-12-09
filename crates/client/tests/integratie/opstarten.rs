//! Het hele spel start op zonder botsende systemen: Bevy controleert bij de
//! eerste update of twee queries in één systeem hetzelfde onderdeel
//! veranderen (fout B0001), en in de browser wordt zo'n panic een kale
//! "unreachable" op het laadscherm.

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::winit::WinitPlugin;
use pixelplein_client::{Mode, PixelpleinPlugin};

fn start(mode: Mode) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .build()
            .disable::<WinitPlugin>()
            .set(WindowPlugin {
                primary_window: None,
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            }),
    )
    .add_plugins(PixelpleinPlugin { mode });
    for _ in 0..3 {
        app.update();
    }
}

#[test]
fn online_start_op() {
    start(Mode::from_query("", "ws://127.0.0.1:9/ws"));
}

#[test]
fn offline_start_op() {
    start(Mode::Offline);
}
