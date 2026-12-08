//! Headless tests: a click on a screen position picks the right tile, and
//! the avatar then walks there along the world crate's A* route; while
//! building, a click puts spul down instead; online, a click on an avatar
//! opens its visitekaartje instead.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use pixelplein_client::avatar::AvatarView;
use pixelplein_client::build::{BuildPlugin, Building, Tool};
use pixelplein_client::input::{
    AvatarClicked, AvatarsClickable, HoveredTile, InputPlugin, TileClicked,
};
use pixelplein_client::iso::screen_to_world;
use pixelplein_client::offline::{LocalRoom, OfflinePlugin, PLAYER, TICK_SECONDS, player_tile};
use pixelplein_client::room::RoomSpul;
use pixelplein_client::spul::SpulPlugin;
use pixelplein_world::{TilePos, tile_to_screen};

const WINDOW: Vec2 = Vec2::new(800.0, 600.0);

/// Input and the offline room on minimal plugins: no window, no GPU. Time
/// advances half a tick per update.
fn headless_app(camera_at: Vec2, scale: f32) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 2.0,
        )))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins((OfflinePlugin, InputPlugin, SpulPlugin, BuildPlugin));

    let mut window = Window::default();
    window.resolution.set(WINDOW.x, WINDOW.y);
    app.world_mut().spawn((window, PrimaryWindow));
    app.world_mut().spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scale,
            ..OrthographicProjection::default_2d()
        }),
        GlobalTransform::from_translation(camera_at.extend(0.0)),
    ));
    app.update();
    app
}

/// The window position where the centre of `tile`'s top face is drawn.
fn cursor_over(app: &mut App, tile: TilePos, camera_at: Vec2, scale: f32) -> Vec2 {
    let z = app
        .world()
        .resource::<LocalRoom>()
        .room
        .layout()
        .height(tile)
        .expect("tile exists");
    let world = screen_to_world(tile_to_screen(tile, z));
    let from_centre = (world - camera_at) / scale;
    Vec2::new(
        WINDOW.x / 2.0 + from_centre.x,
        WINDOW.y / 2.0 - from_centre.y,
    )
}

fn move_cursor(app: &mut App, cursor: Vec2) {
    let mut windows = app
        .world_mut()
        .query_filtered::<&mut Window, With<PrimaryWindow>>();
    let mut window = windows.single_mut(app.world_mut()).expect("one window");
    window.set_cursor_position(Some(cursor));
}

/// Moves the cursor to `cursor`, presses, moves to `release_at` and lets go.
fn click(app: &mut App, cursor: Vec2, release_at: Vec2) {
    move_cursor(app, cursor);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    move_cursor(app, release_at);
    let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    buttons.clear();
    buttons.release(MouseButton::Left);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .clear();
}

fn goal(app: &App) -> Option<TilePos> {
    app.world()
        .resource::<LocalRoom>()
        .room
        .avatar(PLAYER)
        .and_then(|a| a.goal())
}

#[test]
fn click_on_screen_position_picks_the_tile() {
    let camera_at = Vec2::new(40.0, -120.0);
    for scale in [1.0, 1.7] {
        // A floor tile, a tile on the raised stage, and one next to the hole,
        // all free of spul.
        for tile in [TilePos::new(7, 6), TilePos::new(10, 1), TilePos::new(3, 6)] {
            let mut app = headless_app(camera_at, scale);
            let cursor = cursor_over(&mut app, tile, camera_at, scale);
            move_cursor(&mut app, cursor);
            app.update();
            assert_eq!(app.world().resource::<HoveredTile>().0, Some(tile));

            click(&mut app, cursor, cursor);
            assert_eq!(goal(&app), Some(tile), "scale {scale}, tile {tile}");
        }
    }
}

#[test]
fn click_off_the_floor_does_nothing() {
    let camera_at = Vec2::ZERO;
    let mut app = headless_app(camera_at, 1.0);
    // The hole in the floor at (4, 5): one tile right-down of (3, 5).
    let hole = cursor_over(&mut app, TilePos::new(3, 5), camera_at, 1.0) + Vec2::new(32.0, 16.0);
    click(&mut app, hole, hole);
    // Far outside the room.
    click(&mut app, Vec2::new(2.0, 2.0), Vec2::new(2.0, 2.0));
    assert_eq!(goal(&app), None);
    assert_eq!(app.world().resource::<HoveredTile>().0, None);
}

#[test]
fn a_drag_is_not_a_click() {
    let camera_at = Vec2::ZERO;
    let mut app = headless_app(camera_at, 1.0);
    let start = cursor_over(&mut app, TilePos::new(5, 4), camera_at, 1.0);
    click(&mut app, start, start + Vec2::new(40.0, 0.0));
    assert_eq!(goal(&app), None);
}

#[test]
fn avatar_walks_the_route_to_the_clicked_tile() {
    let camera_at = Vec2::ZERO;
    let mut app = headless_app(camera_at, 1.0);
    let target = TilePos::new(10, 2);
    let cursor = cursor_over(&mut app, target, camera_at, 1.0);
    click(&mut app, cursor, cursor);
    assert_eq!(goal(&app), Some(target));

    // The first step is taken at once. Every update is half a tick; the
    // walk takes at most a few dozen steps.
    let mut seen = vec![Some(TilePos::new(0, 4))];
    for _ in 0..100 {
        app.update();
        let pos = player_tile(app.world().resource::<LocalRoom>());
        if seen.last() != Some(&pos) {
            seen.push(pos);
        }
    }
    let path: Vec<TilePos> = seen.into_iter().flatten().collect();
    assert_eq!(path.first(), Some(&TilePos::new(0, 4)));
    assert_eq!(path.last(), Some(&target));
    assert!(path.windows(2).all(|w| w[0].is_adjacent(w[1])));
    assert_eq!(goal(&app), None, "arrived and stopped");
}

#[test]
fn clicks_reach_the_room_as_messages() {
    let mut app = headless_app(Vec2::ZERO, 1.0);
    app.world_mut()
        .write_message(TileClicked(TilePos::new(2, 2)));
    app.update();
    assert_eq!(goal(&app), Some(TilePos::new(2, 2)));
}

#[test]
fn while_building_a_click_places_spul_instead_of_walking() {
    let camera_at = Vec2::new(40.0, -120.0);
    let mut app = headless_app(camera_at, 1.0);
    let before = app.world().resource::<RoomSpul>().furniture.len();
    *app.world_mut().resource_mut::<Building>() = Building {
        open: true,
        tool: Tool::Place {
            def: "kruk".to_owned(),
            rot: 0,
        },
        ..Building::default()
    };
    let tile = TilePos::new(7, 6);
    let cursor = cursor_over(&mut app, tile, camera_at, 1.0);
    click(&mut app, cursor, cursor);
    app.update();
    assert_eq!(goal(&app), None, "no walking while building");
    let spul = app.world().resource::<RoomSpul>();
    assert_eq!(spul.furniture.len(), before + 1);
    assert!(spul.furniture.top_at(tile, None).is_some());
}

#[test]
fn a_click_on_an_avatar_does_not_walk() {
    let camera_at = Vec2::ZERO;
    let mut app = headless_app(camera_at, 1.0);
    let tile = TilePos::new(7, 6);
    let z = app
        .world()
        .resource::<LocalRoom>()
        .room
        .layout()
        .height(tile)
        .expect("tile exists");
    app.world_mut().spawn((
        AvatarView { id: 42 },
        Transform::from_translation(pixelplein_client::avatar::standing_translation(tile, z)),
    ));
    let cursor = cursor_over(&mut app, tile, camera_at, 1.0);

    // Offline nobody has a card: the click walks there as always.
    click(&mut app, cursor, cursor);
    assert_eq!(goal(&app), Some(tile));
    let clicked = |app: &App| {
        app.world()
            .resource::<Messages<AvatarClicked>>()
            .iter_current_update_messages()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    };
    assert!(clicked(&app).is_empty());

    // With cards, a click on the head (above the tile) opens the card.
    app.insert_resource(AvatarsClickable);
    let elsewhere = TilePos::new(10, 2);
    app.world_mut().write_message(TileClicked(elsewhere));
    app.update();
    assert_eq!(goal(&app), Some(elsewhere));
    let head = cursor - Vec2::new(0.0, 30.0);
    click(&mut app, head, head);
    assert_eq!(clicked(&app), vec![42]);
    assert_eq!(
        goal(&app),
        Some(elsewhere),
        "still on the way, not to the avatar"
    );
}
