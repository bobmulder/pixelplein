//! Een venster dat niet op het scherm past, scrolt als geheel; de titelbalk
//! blijft bovenaan staan, ook als de inhoud kleiner wordt (een andere tab).

use bevy::prelude::*;
use bevy::window::{ExitCondition, WindowResolution};
use pixelplein_client::uikit::{Accent, Look, UiKitPlugin};

fn app() -> App {
    let mut app = App::new();
    // Zonder renderer ontbreken een paar bronnen van systemen die hier niet
    // meedoen (tekst, plaatjes): die slaan dan over.
    app.set_error_handler(bevy::ecs::error::ignore);
    app.add_plugins(MinimalPlugins).add_plugins((
        bevy::window::WindowPlugin {
            primary_window: Some(Window {
                resolution: WindowResolution::new(400, 300),
                ..default()
            }),
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
            ..default()
        },
        AssetPlugin::default(),
        bevy::transform::TransformPlugin,
        bevy::camera::CameraPlugin,
        bevy::text::TextPlugin,
        bevy::input::InputPlugin,
        bevy::picking::DefaultPickingPlugins,
        bevy::ui::UiPlugin,
        UiKitPlugin,
    ));
    app.world_mut().spawn(Camera2d);
    app
}

#[test]
fn de_titelbalk_blijft_bovenaan_als_de_inhoud_krimpt() {
    let mut app = app();
    let venster = app
        .world_mut()
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            width: Val::Px(200.0),
            max_height: Val::Px(200.0),
            overflow: Overflow::scroll_y(),
            ..default()
        })
        .id();
    let balk = app
        .world_mut()
        .spawn((
            Look::TitleBar(Accent::Violet),
            Node {
                height: Val::Px(40.0),
                flex_shrink: 0.0,
                ..default()
            },
            ChildOf(venster),
        ))
        .id();
    let inhoud = app
        .world_mut()
        .spawn((
            Node {
                height: Val::Px(600.0),
                flex_shrink: 0.0,
                ..default()
            },
            ChildOf(venster),
        ))
        .id();
    app.update();
    app.update();

    let boven = |app: &mut App, e: Entity| {
        let node = app.world().get::<ComputedNode>(e).expect("gemeten");
        let at = app.world().get::<UiGlobalTransform>(e).expect("geplaatst");
        at.translation.y - node.size().y / 2.0
    };
    let venster_boven = boven(&mut app, venster);
    assert_eq!(boven(&mut app, balk), venster_boven);

    // Ver naar beneden gescrold: de balk blijft bovenaan.
    app.world_mut()
        .get_mut::<ScrollPosition>(venster)
        .expect("scrollt")
        .y = 350.0;
    app.update();
    app.update();
    assert_eq!(boven(&mut app, balk), venster_boven);

    // Een andere tab: de inhoud wordt kleiner dan het venster kan scrollen.
    app.world_mut()
        .get_mut::<Node>(inhoud)
        .expect("node")
        .height = Val::Px(250.0);
    app.update();
    app.update();
    assert_eq!(
        boven(&mut app, balk),
        venster_boven,
        "de titelbalk verspringt niet als de inhoud krimpt"
    );
}
