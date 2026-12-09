//! Het hele spel start: elk systeem van de client (ook een dat pas later
//! draait, achter een `run_if`) mag zijn queries hebben zonder botsing.
//! Een botsing (Bevy-fout B0001) laat het spel in de browser crashen
//! zodra dat systeem voor het eerst zou draaien.

use bevy::ecs::schedule::Schedules;
use bevy::prelude::*;
use pixelplein_client::net::NetConfig;
use pixelplein_client::{Mode, PixelpleinPlugin};

fn hele_spel(mode: Mode) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(bevy::asset::AssetPlugin::default())
        .add_plugins(bevy::input::InputPlugin)
        .add_plugins(bevy::window::WindowPlugin::default())
        .add_plugins(PixelpleinPlugin { mode });
    app.finish();
    app.cleanup();
    app
}

/// Zet elk systeem van elk schema klaar, of het nu draait of niet.
fn alle_systemen_klaarzetten(app: &mut App) {
    let world = app.world_mut();
    let labels: Vec<_> = world
        .resource::<Schedules>()
        .iter()
        .map(|(_, schedule)| schedule.label())
        .collect();
    for label in labels {
        world.schedule_scope(label, |world, schedule| {
            schedule.initialize(world).expect("schema klaarzetten");
        });
    }
}

#[test]
fn elk_systeem_van_de_client_kan_starten() {
    let online = Mode::Online(NetConfig {
        url: "ws://127.0.0.1:1/ws".into(),
        token: None,
    });
    for mode in [Mode::Offline, online] {
        let mut app = hele_spel(mode);
        alle_systemen_klaarzetten(&mut app);
    }
}
