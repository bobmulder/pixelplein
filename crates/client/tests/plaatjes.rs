//! The Markt, the rugzak and the ruil panel show pictures of spul: the
//! panels run together without clashing and fill in the right pictures.

use bevy::prelude::*;
use pixelplein_client::build::BuildPlugin;
use pixelplein_client::icoon::ItemIcon;
use pixelplein_client::input::HoveredTile;
use pixelplein_client::markt::{MarktPlugin, MarktUi};
use pixelplein_client::room::MyRugzak;
use pixelplein_client::ruil::{RuilPlugin, RuilUi};
use pixelplein_protocol::{ItemId, RugzakItem, RuilView, UserId};

fn item(id: u64, def: &str) -> RugzakItem {
    RugzakItem {
        id: ItemId(id),
        def: def.to_owned(),
    }
}

fn shown(app: &mut App) -> Vec<String> {
    let mut defs: Vec<String> = app
        .world_mut()
        .query::<&ItemIcon>()
        .iter(app.world())
        .filter_map(|icon| icon.def.clone())
        .collect();
    defs.sort();
    defs
}

#[test]
fn panels_show_pictures_of_their_spul() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<HoveredTile>()
        .add_plugins((MarktPlugin, BuildPlugin, RuilPlugin));
    app.update();

    // The rugzak has a picture of every kind of spul from the start.
    let before = shown(&mut app);
    assert!(before.iter().any(|d| d == "stoel"));

    // The first Markt page: Zitten.
    app.world_mut().resource_mut::<MarktUi>().open = true;
    app.update();
    let with_markt = shown(&mut app);
    let markt_bed = with_markt.iter().filter(|d| *d == "bed").count();
    assert_eq!(markt_bed, 2, "the rugzak and the Markt both show a bed");

    // A ruil: what the other gives gets pictures too.
    app.world_mut().resource_mut::<MyRugzak>().0 = vec![item(1, "plant")];
    app.world_mut().resource_mut::<RuilUi>().view = Some(RuilView {
        with: UserId(2),
        name: "Noor".into(),
        mine: vec![item(1, "plant")],
        theirs: vec![item(9, "lamp"), item(8, "lamp")],
        i_agree: false,
        they_agree: false,
        i_confirm: false,
        they_confirm: false,
    });
    app.update();
    let with_ruil = shown(&mut app);
    let lamps = with_ruil.iter().filter(|d| *d == "lamp").count();
    let plants = with_ruil.iter().filter(|d| *d == "plant").count();
    assert_eq!(lamps, 2, "the rugzak and the other side show a lamp");
    assert_eq!(plants, 2, "the rugzak and your side show a plant");
}
