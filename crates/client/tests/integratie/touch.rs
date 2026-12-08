//! Headless tests: on a touch screen a tap walks like a click, and a pinch
//! zooms without walking.

use std::time::Duration;

use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use pixelplein_client::input::InputPlugin;
use pixelplein_client::iso::screen_to_world;
use pixelplein_client::offline::{LocalRoom, OfflinePlugin, PLAYER, TICK_SECONDS};
use pixelplein_client::spul::SpulPlugin;
use pixelplein_client::touch::TouchPlugin;
use pixelplein_world::{TilePos, tile_to_screen};

const WINDOW: Vec2 = Vec2::new(390.0, 700.0);

fn headless_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(bevy::input::InputPlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 2.0,
        )))
        .add_plugins((OfflinePlugin, InputPlugin, TouchPlugin, SpulPlugin));
    let mut window = Window::default();
    window.resolution.set(WINDOW.x, WINDOW.y);
    let window = app.world_mut().spawn((window, PrimaryWindow)).id();
    app.world_mut().spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection::default_2d()),
        Transform::default(),
        GlobalTransform::default(),
    ));
    app.update();
    (app, window)
}

/// Where `tile` is on screen for a camera at the origin with scale 1.
fn screen_pos(app: &App, tile: TilePos) -> Vec2 {
    let z = app
        .world()
        .resource::<LocalRoom>()
        .room
        .layout()
        .height(tile)
        .expect("tile exists");
    let world = screen_to_world(tile_to_screen(tile, z));
    Vec2::new(WINDOW.x / 2.0 + world.x, WINDOW.y / 2.0 - world.y)
}

fn finger(app: &mut App, window: Entity, id: u64, phase: TouchPhase, position: Vec2) {
    app.world_mut().write_message(TouchInput {
        phase,
        position,
        window,
        force: None,
        id,
    });
}

fn goal(app: &App) -> Option<TilePos> {
    app.world()
        .resource::<LocalRoom>()
        .room
        .avatar(PLAYER)
        .and_then(|a| a.goal())
}

fn scale(app: &mut App) -> f32 {
    let mut q = app.world_mut().query::<&Projection>();
    match q.single(app.world()).expect("one camera") {
        Projection::Orthographic(o) => o.scale,
        _ => 1.0,
    }
}

#[test]
fn a_tap_walks_to_the_tile() {
    let (mut app, window) = headless_app();
    let tile = TilePos::new(2, 4);
    let at = screen_pos(&app, tile);
    finger(&mut app, window, 1, TouchPhase::Started, at);
    app.update();
    finger(&mut app, window, 1, TouchPhase::Ended, at);
    app.update();
    assert_eq!(goal(&app), Some(tile));
}

#[test]
fn a_quick_tap_within_one_frame_walks_too() {
    let (mut app, window) = headless_app();
    let tile = TilePos::new(2, 4);
    let at = screen_pos(&app, tile);
    finger(&mut app, window, 7, TouchPhase::Started, at);
    finger(&mut app, window, 7, TouchPhase::Ended, at);
    app.update();
    assert_eq!(goal(&app), Some(tile));
}

#[test]
fn a_pinch_zooms_and_does_not_walk() {
    let (mut app, window) = headless_app();
    let a = screen_pos(&app, TilePos::new(2, 4));
    let b = a + Vec2::new(100.0, 0.0);
    finger(&mut app, window, 1, TouchPhase::Started, a);
    app.update();
    finger(&mut app, window, 2, TouchPhase::Started, b);
    app.update();
    // Fingers together to half the distance: zoom out to twice the scale.
    finger(
        &mut app,
        window,
        2,
        TouchPhase::Moved,
        a + Vec2::new(50.0, 0.0),
    );
    app.update();
    assert!((scale(&mut app) - 2.0).abs() < 1e-4);
    finger(
        &mut app,
        window,
        2,
        TouchPhase::Ended,
        a + Vec2::new(50.0, 0.0),
    );
    app.update();
    finger(&mut app, window, 1, TouchPhase::Ended, a);
    app.update();
    assert_eq!(goal(&app), None, "a pinch is not a tap");
}

#[test]
fn a_tap_the_page_passed_on_walks_too() {
    // While a form is open, the page's text field catches taps and passes
    // them on.
    let (mut app, window) = headless_app();
    let tile = TilePos::new(2, 4);
    let at = screen_pos(&app, tile);
    let mut id = pixelplein_client::toetsenbord::FIRST_TAP_ID;
    for message in pixelplein_client::toetsenbord::tap_messages(&[at], window, &mut id) {
        app.world_mut().write_message(message);
    }
    app.update();
    assert_eq!(goal(&app), Some(tile));
}
