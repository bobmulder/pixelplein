//! Het venster Wat je verdiende: waar je Knopen vandaan komen, per bron
//! (vandaag en in totaal), wat je op de Markt uitgaf, en de laatste regels
//! van het logboek van je Knopen. Alleen online en met een account.
//!
//! Een klik op je Knopen in de statusbalk opent het, of de knop in de
//! Markt. Bij elke keer openen vraagt het venster het overzicht opnieuw
//! aan de server, en zolang het open staat ook na elke verandering van je
//! saldo, zodat de cijfers kloppen met wat je net verdiende.

use bevy::prelude::*;
use pixelplein_protocol::verdiensten::{Bron, Mutatie, RECENT, Verdienste};
use pixelplein_protocol::{ClientMsg, ServerMsg};

use crate::markt::MarktUi;
use crate::net::{Incoming, Outgoing, Session};
use crate::room::{self, MyKnopen};
use crate::spul::catalogue;
use crate::ui_hit::{ButtonClicked, ClickButton, UiHitPlugin};
use crate::uikit::{self, Accent, PixelIcon};
use pixelplein_tekst::{Tekst, tekst};

/// Wat de server laatst stuurde.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Overzicht {
    pub bronnen: Vec<Verdienste>,
    pub uitgegeven: u32,
    pub recent: Vec<Mutatie>,
}

/// Het venster.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct VerdienstenUi {
    pub open: bool,
    /// Het overzicht, zodra de server het stuurde.
    pub overzicht: Option<Overzicht>,
}

/// Wat een knop van het venster doet.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdienstenKnop {
    /// Openen of dichtdoen: je Knopen in de statusbalk, en de knop in de
    /// Markt.
    Open,
    Sluit,
}

#[derive(Component)]
struct Venster;

/// "Even geduld..." tot het overzicht er is.
#[derive(Component)]
struct Laden;

/// Wat er staat zodra het overzicht er is.
#[derive(Component)]
struct Inhoud;

#[derive(Component)]
struct BronVandaag(usize);

#[derive(Component)]
struct BronTotaal(usize);

#[derive(Component)]
struct Uitgegeven;

/// Regel `n` van het logboek.
#[derive(Component)]
struct Regel(usize);

#[derive(Component)]
struct RegelDelta(usize);

#[derive(Component)]
struct RegelWat(usize);

#[derive(Component)]
struct RegelWanneer(usize);

/// Breedte van het venster.
const BREEDTE: f32 = 440.0;
/// Breedte van de kolommen Vandaag en Totaal.
const KOLOM: f32 = 86.0;

pub struct VerdienstenPlugin;

impl Plugin for VerdienstenPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<VerdienstenUi>()
            .add_systems(Startup, spawn_venster)
            .add_systems(Update, knopen_knop.before(room::RoomSystems::Sources))
            .add_systems(
                Update,
                (ontvang, druk, ververs, sluit_voor_andere)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(Update, toon.in_set(room::RoomSystems::Views));
    }
}

/// Wat een regel van het logboek zegt: "+5", "-30".
pub fn delta_tekst(delta: i32) -> String {
    if delta > 0 {
        format!("+{delta}")
    } else {
        delta.to_string()
    }
}

/// Waar een regel van het logboek over gaat: de bron, of het spul dat je
/// kocht.
pub fn regel_wat(mutatie: &Mutatie) -> String {
    if let Some(def) = mutatie.gekocht() {
        let name = catalogue().get(def).map_or(def, |d| d.name.as_str());
        return tekst!(SpulGekocht, name);
    }
    Bron::van_reden(&mutatie.reden)
        .unwrap_or(Bron::Overig)
        .tekst()
        .to_owned()
}

/// Wat er onder Vandaag staat: met de grens erbij als die er is.
pub fn vandaag_tekst(v: &Verdienste) -> String {
    match v.bron.max_per_dag() {
        Some(max) => tekst!(VandaagVanMax, n = v.vandaag, max),
        None => v.vandaag.to_string(),
    }
}

fn is_member(session: Option<&Session>) -> bool {
    session.and_then(|s| s.user.as_ref()).is_some()
}

/// Je Knopen in de statusbalk worden de knop van dit venster.
fn knopen_knop(mut commands: Commands, pillen: Query<Entity, Added<crate::hud::KnopenPill>>) {
    for entity in &pillen {
        commands.entity(entity).insert((
            VerdienstenKnop::Open,
            ClickButton,
            uikit::Tip(Tekst::WatJeVerdiende.tekst().to_owned()),
        ));
    }
}

fn spawn_venster(mut commands: Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|midden| {
            midden
                .spawn((
                    Venster,
                    uikit::panel(Node {
                        max_width: Val::Percent(96.0),
                        ..uikit::window_node(BREEDTE)
                    }),
                ))
                .with_children(|venster| {
                    uikit::spawn_window_bar(
                        venster,
                        Accent::Green,
                        PixelIcon::Knoop,
                        Tekst::WatJeVerdiende.tekst(),
                        (),
                        VerdienstenKnop::Sluit,
                    );
                    venster.spawn(uikit::text(
                        Tekst::WatJeVerdiendeUitleg.tekst(),
                        13.0,
                        uikit::MUTED,
                    ));
                    venster.spawn((
                        Laden,
                        uikit::text(Tekst::EvenGeduld.tekst(), 14.0, uikit::MUTED),
                    ));
                    venster
                        .spawn((
                            Inhoud,
                            Node {
                                display: Display::None,
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(10.0),
                                ..default()
                            },
                        ))
                        .with_children(spawn_inhoud);
                });
        });
}

fn rij() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        ..default()
    }
}

fn kolom() -> Node {
    Node {
        width: Val::Px(KOLOM),
        flex_shrink: 0.0,
        justify_content: JustifyContent::FlexEnd,
        ..default()
    }
}

fn spawn_inhoud(inhoud: &mut ChildSpawnerCommands) {
    inhoud.spawn(uikit::section()).with_children(|blok| {
        blok.spawn(rij()).with_children(|kop| {
            kop.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                children![uikit::field_label("")],
            ));
            kop.spawn((
                kolom(),
                children![uikit::field_label(Tekst::Vandaag.tekst())],
            ));
            kop.spawn((
                kolom(),
                children![uikit::field_label(Tekst::Totaal.tekst())],
            ));
        });
        for (i, bron) in Bron::ALL.into_iter().enumerate() {
            blok.spawn(rij()).with_children(|r| {
                r.spawn(Node {
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|naam| {
                    naam.spawn(uikit::icon_node(PixelIcon::Knoop, 1.5));
                    naam.spawn(uikit::bold(bron.tekst(), 14.0, uikit::INK));
                });
                r.spawn(kolom()).with_children(|k| {
                    k.spawn((BronVandaag(i), uikit::text("", 14.0, uikit::INK)));
                });
                r.spawn(kolom()).with_children(|k| {
                    k.spawn((BronTotaal(i), uikit::bold("", 14.0, uikit::INK)));
                });
            });
        }
    });
    inhoud.spawn((Uitgegeven, uikit::text("", 13.0, uikit::MUTED)));
    inhoud.spawn(uikit::section()).with_children(|blok| {
        blok.spawn(uikit::field_label(Tekst::LaatsteKnopen.tekst()));
        for i in 0..RECENT {
            blok.spawn((Regel(i), rij())).with_children(|r| {
                r.spawn((
                    Node {
                        width: Val::Px(48.0),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    children![(RegelDelta(i), uikit::bold("", 13.0, uikit::INK))],
                ));
                r.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        ..default()
                    },
                    children![(RegelWat(i), uikit::text("", 13.0, uikit::INK))],
                ));
                r.spawn((RegelWanneer(i), uikit::text("", 12.0, uikit::MUTED)));
            });
        }
    });
}

fn vraag(outgoing: &mut MessageWriter<Outgoing>) {
    outgoing.write(Outgoing(ClientMsg::ListVerdiensten));
}

fn ontvang(mut incoming: MessageReader<Incoming>, mut ui: ResMut<VerdienstenUi>) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Verdiensten {
                bronnen,
                uitgegeven,
                recent,
            } => {
                ui.overzicht = Some(Overzicht {
                    bronnen: bronnen.clone(),
                    uitgegeven: *uitgegeven,
                    recent: recent.clone(),
                });
            }
            // Een nieuwe verbinding, misschien met een ander account.
            ServerMsg::Welcome { .. } => {
                ui.open = false;
                ui.overzicht = None;
            }
            _ => {}
        }
    }
}

fn druk(
    mut clicked: MessageReader<ButtonClicked>,
    knoppen: Query<&VerdienstenKnop>,
    mut ui: ResMut<VerdienstenUi>,
    markt: Option<ResMut<MarktUi>>,
    session: Option<Res<Session>>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let mut markt = markt;
    for ButtonClicked(entity) in clicked.read() {
        let Ok(knop) = knoppen.get(*entity) else {
            continue;
        };
        match knop {
            VerdienstenKnop::Open => {
                ui.open = !ui.open && is_member(session.as_deref());
                if ui.open {
                    vraag(&mut outgoing);
                    // De Markt staat op dezelfde plek.
                    if let Some(markt) = markt.as_mut()
                        && markt.open
                    {
                        markt.open = false;
                    }
                }
            }
            VerdienstenKnop::Sluit => ui.open = false,
        }
    }
}

/// Zolang het venster open staat, komt na elke verandering van het saldo
/// een nieuw overzicht.
fn ververs(knopen: Res<MyKnopen>, ui: Res<VerdienstenUi>, mut outgoing: MessageWriter<Outgoing>) {
    if ui.open && knopen.is_changed() && !knopen.is_added() {
        vraag(&mut outgoing);
    }
}

/// De Markt, de Plattegrond en Plek aanpassen staan op dezelfde plek.
fn sluit_voor_andere(
    markt: Option<Res<MarktUi>>,
    plekken: Option<Res<crate::plekken::Plekken>>,
    mut ui: ResMut<VerdienstenUi>,
) {
    if !ui.open {
        return;
    }
    let markt_open = markt.is_some_and(|m| m.is_changed() && m.open);
    let plek_open = plekken.is_some_and(|p| p.is_changed() && (p.map_open || p.settings_open));
    if markt_open || plek_open {
        ui.open = false;
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn toon(
    ui: Res<VerdienstenUi>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<Venster>>,
        Query<&mut Node, With<Laden>>,
        Query<&mut Node, With<Inhoud>>,
        Query<(&mut Node, &Regel)>,
    )>,
    mut texts: ParamSet<(
        Query<(&mut Text, &BronVandaag)>,
        Query<(&mut Text, &BronTotaal)>,
        Query<&mut Text, With<Uitgegeven>>,
        Query<(&mut Text, &mut TextColor, &RegelDelta)>,
        Query<(&mut Text, &RegelWat)>,
        Query<(&mut Text, &RegelWanneer)>,
    )>,
    mut knoppen: Query<(&VerdienstenKnop, &mut uikit::On)>,
) {
    if !ui.is_changed() {
        return;
    }
    let toon = |aan: bool| if aan { Display::Flex } else { Display::None };
    for (knop, mut on) in &mut knoppen {
        if *knop == VerdienstenKnop::Open {
            on.set_if_neq(uikit::On(ui.open));
        }
    }
    for mut node in &mut nodes.p0() {
        node.display = toon(ui.open);
    }
    let overzicht = ui.overzicht.as_ref();
    for mut node in &mut nodes.p1() {
        node.display = toon(overzicht.is_none());
    }
    for mut node in &mut nodes.p2() {
        node.display = toon(overzicht.is_some());
    }
    let Some(o) = overzicht else {
        return;
    };
    for (mut node, Regel(i)) in &mut nodes.p3() {
        node.display = toon(*i < o.recent.len());
    }
    let bron = |i: usize| {
        Bron::ALL
            .get(i)
            .and_then(|b| o.bronnen.iter().find(|v| v.bron == *b))
    };
    for (mut text, BronVandaag(i)) in &mut texts.p0() {
        text.0 = bron(*i).map(vandaag_tekst).unwrap_or_default();
    }
    for (mut text, BronTotaal(i)) in &mut texts.p1() {
        text.0 = bron(*i).map(|v| v.totaal.to_string()).unwrap_or_default();
    }
    for mut text in &mut texts.p2() {
        text.0 = tekst!(UitgegevenOpMarkt, k = o.uitgegeven);
    }
    for (mut text, mut kleur, RegelDelta(i)) in &mut texts.p3() {
        let Some(m) = o.recent.get(*i) else { continue };
        text.0 = delta_tekst(m.delta);
        kleur.set_if_neq(TextColor(if m.delta >= 0 {
            uikit::colour::GREEN.dark
        } else {
            uikit::INK
        }));
    }
    for (mut text, RegelWat(i)) in &mut texts.p4() {
        text.0 = o.recent.get(*i).map(regel_wat).unwrap_or_default();
    }
    let (nu, offset) = crate::buren::clock_now();
    for (mut text, RegelWanneer(i)) in &mut texts.p5() {
        text.0 = o
            .recent
            .get(*i)
            .map(|m| crate::buren::when(m.wanneer, nu, offset))
            .unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mutatie(delta: i32, reden: &str) -> Mutatie {
        Mutatie {
            delta,
            reden: reden.into(),
            wanneer: 0,
        }
    }

    #[test]
    fn regels_zeggen_wat_er_bij_kwam_of_af_ging() {
        assert_eq!(delta_tekst(5), "+5");
        assert_eq!(delta_tekst(-30), "-30");
        assert_eq!(
            regel_wat(&mutatie(5, "aanwezig")),
            Tekst::BronAanwezig.tekst()
        );
        assert_eq!(
            regel_wat(&mutatie(15, "dagopdracht:zwaai")),
            Tekst::Dagopdrachten.tekst()
        );
        let stoel = catalogue().get("stoel").expect("een stoel").name.clone();
        assert_eq!(
            regel_wat(&mutatie(-10, "markt:stoel")),
            tekst!(SpulGekocht, name = stoel)
        );
        assert_eq!(
            regel_wat(&mutatie(200, "welkom")),
            Tekst::BronOverig.tekst()
        );
    }

    #[test]
    fn vandaag_noemt_de_grens_als_die_er_is() {
        let aanwezig = Verdienste {
            bron: Bron::Aanwezig,
            vandaag: 10,
            totaal: 300,
        };
        let max = Bron::Aanwezig.max_per_dag().expect("een grens");
        assert_eq!(vandaag_tekst(&aanwezig), format!("10 van {max}"));
        let pluimen = Verdienste {
            bron: Bron::Pluimen,
            vandaag: 2,
            totaal: 9,
        };
        assert_eq!(vandaag_tekst(&pluimen), "2");
    }
}
