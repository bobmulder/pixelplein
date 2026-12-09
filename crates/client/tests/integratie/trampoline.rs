//! Op een trampoline spring je vanzelf: wie erop stilstaat, gaat op en neer
//! en de mat veert mee; staat er niemand op, dan ligt de mat stil.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use pixelplein_client::avatar::{AvatarPlugin, AvatarView, Springt};
use pixelplein_client::input::TileClicked;
use pixelplein_client::offline::{LocalRoom, OfflinePlugin, PLAYER, player_tile};
use pixelplein_client::room::RoomSpul;
use pixelplein_client::spul::SpulPlugin;
use pixelplein_world::TilePos;

/// The offline plek with a trampoline on tiles (1, 2) to (2, 3), with
/// time going on a tenth of a second per update.
fn app_with_trampoline() -> (App, u64) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins((OfflinePlugin, SpulPlugin, AvatarPlugin));
    app.update();
    let item = app
        .world_mut()
        .resource_mut::<LocalRoom>()
        .place("trampoline", TilePos::new(1, 2), 0)
        .expect("de trampoline past");
    let spul = app.world().resource::<LocalRoom>().spul();
    *app.world_mut().resource_mut::<RoomSpul>() = spul;
    app.update();
    (app, item.id.0)
}

fn walk_to(app: &mut App, tile: TilePos) {
    app.world_mut().write_message(TileClicked(tile));
    for _ in 0..100 {
        app.update();
        if player_tile(app.world().resource::<LocalRoom>()) == Some(tile) {
            break;
        }
    }
    // Uitlopen tot de stap op het scherm klaar is.
    for _ in 0..10 {
        app.update();
    }
}

fn springt(app: &mut App) -> Springt {
    let mut avatars = app.world_mut().query::<(&AvatarView, &Springt)>();
    avatars
        .iter(app.world())
        .find(|(view, _)| view.id == PLAYER)
        .map(|(_, s)| *s)
        .expect("de speler staat er")
}

#[test]
fn op_de_trampoline_spring_je_vanzelf_en_de_mat_veert_mee() {
    let (mut app, mat) = app_with_trampoline();
    assert_eq!(app.world().resource::<RoomSpul>().state(mat), 0);

    walk_to(&mut app, TilePos::new(2, 3));
    assert!(springt(&mut app).0.is_some(), "op de trampoline spring je");
    let mut seen = Vec::new();
    for _ in 0..20 {
        app.update();
        seen.push(app.world().resource::<RoomSpul>().state(mat));
    }
    assert!(seen.contains(&1), "de mat gaat omlaag: {seen:?}");
    assert!(seen.contains(&2), "en veert terug: {seen:?}");
    assert!(!seen.contains(&0), "zolang je springt, ligt hij niet stil");

    walk_to(&mut app, TilePos::new(5, 3));
    assert_eq!(springt(&mut app).0, None, "ernaast spring je niet");
    assert_eq!(
        app.world().resource::<RoomSpul>().state(mat),
        0,
        "zonder iemand erop ligt de mat stil"
    );
}
