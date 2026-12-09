//! Het venster Spaarpad: hoe ver je bent op het Spaarpad en, in het
//! seizoen, op het seizoenspad (zie [`pixelplein_protocol::spaarpad`]).
//!
//! Bovenin de balk met punten en de beloningen erlangs, daaronder elke
//! opdracht met zijn drie niveaus en hoe ver je bent. In de statusbalk
//! staat een knopje dat het venster opent: zolang de rondleiding loopt met
//! de volgende stap erop, daarna met je punten. Alleen online en alleen
//! met een account; de server stuurt de stand na het inloggen en na elke
//! stap.

use bevy::prelude::*;
use pixelplein_protocol::spaarpad::{NIVEAUS, Prijs, TellerStand, aantal};
use pixelplein_protocol::{ClientMsg, Pad, PadStand, ServerMsg};

use crate::icoon::{IconPlugin, ItemIcon};
use crate::markt::MarktUi;
use crate::net::{Incoming, Outgoing, ServerFlags};
use crate::room;
use crate::spul::catalogue;
use crate::ui_hit::{ButtonClicked, ClickButton, UiHitPlugin};
use crate::uikit::{self, Accent, Look, On, PixelIcon};
use pixelplein_tekst::{Tekst, tekst};

/// De stand op de open paden, zoals de server hem het laatst stuurde.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MijnPaden(pub Vec<PadStand>);

impl MijnPaden {
    /// De paden die we kennen, met hun tellers.
    pub fn paden(&self) -> Vec<(Pad, &[TellerStand])> {
        self.0
            .iter()
            .filter_map(|s| Some((Pad::from_key(&s.pad)?, s.tellers.as_slice())))
            .collect()
    }
}

/// Het venster.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct SpaarpadUi {
    pub open: bool,
    /// Welk pad: de index in [`MijnPaden::paden`].
    pub tab: usize,
}

/// Wat een knop van het venster doet.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub enum SpaarpadButton {
    /// Het knopje in de statusbalk.
    Toggle,
    Close,
    Tab(usize),
}

/// Meeste opdrachten op een pad.
const MAX_OPDRACHTEN: usize = 10;
/// Meeste beloningen op een pad.
const MAX_BELONINGEN: usize = 8;
/// Meeste paden tegelijk: het Spaarpad en een seizoenspad.
const MAX_PADEN: usize = 2;
/// Breedte van het venster.
const PANEL_WIDTH: f32 = 500.0;
/// Grootte van een plaatje van spul bij een beloning.
const ICON: u32 = 40;

/// De paden en het venster. Alleen online.
pub struct SpaarpadPlugin;

impl Plugin for SpaarpadPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        if !app.is_plugin_added::<IconPlugin>() {
            app.add_plugins(IconPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<MijnPaden>()
            .init_resource::<SpaarpadUi>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (spawn_pill, receive, press_buttons, close_for_markt)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_pill, show_panel, show_tabs).in_set(room::RoomSystems::Views),
            );
    }
}

// ── Wat er staat, los van Bevy (en zo te testen)

/// Eén regel van een opdracht in het venster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regel {
    /// Wat je moet doen voor het volgende niveau (of het laatste).
    pub tekst: String,
    /// Hoe ver je bent: `3/5`.
    pub stand: String,
    /// Gehaalde niveaus, van 0 tot [`NIVEAUS`].
    pub niveau: usize,
    /// De volgende stap van de rondleiding.
    pub volgende: bool,
}

/// De regels van `pad` bij deze tellers.
pub fn regels(pad: Pad, tellers: &[TellerStand]) -> Vec<Regel> {
    let volgende = (pad == Pad::Start)
        .then(|| pad.volgende_stap(tellers).map(|o| o.teller))
        .flatten();
    pad.opdrachten()
        .iter()
        .map(|o| {
            let n = aantal(tellers, o.teller);
            let niveau = o.niveau(n);
            let doel = o.niveaus[niveau.min(NIVEAUS - 1)];
            Regel {
                tekst: o.teller.tekst(doel),
                stand: tekst!(PadTeller, aantal = n.min(doel), doel),
                niveau,
                volgende: volgende == Some(o.teller),
            }
        })
        .collect()
}

/// Wat een beloning geeft, kort: `50 Knopen` of de naam van het spul.
pub fn prijs_tekst(prijs: Prijs) -> String {
    match prijs {
        Prijs::Knopen(n) => tekst!(PadKnopenKort, n),
        Prijs::Spul(def) => catalogue()
            .get(def)
            .map_or(def, |d| d.name.as_str())
            .to_owned(),
    }
}

/// Hoeveel punten er nog nodig zijn voor de volgende beloning, of dat
/// alles gehaald is.
pub fn volgende_beloning(pad: Pad, punten: u32) -> String {
    match pad.beloningen().iter().find(|b| b.punten > punten) {
        Some(b) => tekst!(
            PadNogPunten,
            punten = b.punten - punten,
            wat = prijs_tekst(b.prijs)
        ),
        None => Tekst::PadAlles.tekst().to_owned(),
    }
}

/// De uitleg onder de naam van `pad`, op dag `today`.
pub fn uitleg(pad: Pad, today: i64) -> String {
    match pad.dagen() {
        None => Tekst::SpaarpadUitleg.tekst().to_owned(),
        Some((_, tot)) => match tot - today {
            ..=1 => Tekst::WinterpadLaatsteDag.tekst().to_owned(),
            dagen => tekst!(WinterpadUitleg, dagen),
        },
    }
}

/// Wat het knopje in de statusbalk zegt: de volgende stap zolang de
/// rondleiding loopt, daarna de punten van het eerste pad dat nog niet af
/// is. Niets zonder paden (gasten).
pub fn pil_tekst(paden: &[(Pad, &[TellerStand])]) -> Option<String> {
    let (start, tellers) = paden.iter().find(|(p, _)| *p == Pad::Start)?;
    if let Some(stap) = start.volgende_stap(tellers) {
        return Some(tekst!(PadVolgende, wat = stap.teller.tekst(1)));
    }
    let (pad, tellers) = paden
        .iter()
        .find(|(p, t)| p.punten(t) < p.max_punten())
        .copied()
        .unwrap_or((*start, *tellers));
    Some(tekst!(
        PadPil,
        naam = pad.naam(),
        punten = pad.punten(tellers),
        max = pad.max_punten()
    ))
}

/// Vandaag, in dagen sinds 1970-01-01 (UTC), zoals de server rekent.
fn vandaag() -> i64 {
    crate::buren::clock_now().0.div_euclid(24 * 60 * 60)
}

// ── Het venster

#[derive(Component)]
struct PadPanel;

#[derive(Component)]
struct PadPill;

#[derive(Component)]
struct PillText;

#[derive(Component)]
struct TabRow;

#[derive(Component)]
struct UitlegText;

#[derive(Component)]
struct PuntenText;

#[derive(Component)]
struct NogText;

#[derive(Component)]
struct BalkVulling;

#[derive(Component)]
struct BalkStip(usize);

#[derive(Component)]
struct BeloningTegel(usize);

#[derive(Component)]
struct BeloningSpul(usize);

#[derive(Component)]
struct BeloningKnoop(usize);

#[derive(Component)]
struct BeloningPrijs(usize);

#[derive(Component)]
struct BeloningPunten(usize);

#[derive(Component)]
struct OpdrachtRij(usize);

#[derive(Component)]
struct NiveauIcoon(usize, usize);

#[derive(Component)]
struct OpdrachtTekst(usize);

#[derive(Component)]
struct OpdrachtStand(usize);

/// Hoogte van de balk.
const BALK: f32 = 14.0;

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|centre| {
            centre
                .spawn((
                    PadPanel,
                    uikit::panel(Node {
                        display: Display::None,
                        width: Val::Px(PANEL_WIDTH),
                        max_width: Val::Percent(96.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        padding: UiRect::all(Val::Px(uikit::WINDOW_PADDING)),
                        ..default()
                    }),
                ))
                .with_children(|panel| {
                    uikit::spawn_title_bar(
                        panel,
                        Accent::Green,
                        Some(PixelIcon::Ster),
                        Tekst::Spaarpad.tekst(),
                        |right| {
                            right.spawn((SpaarpadButton::Close, uikit::close_button()));
                        },
                    );
                    panel
                        .spawn((TabRow, uikit::tab_row()))
                        .with_children(|tabs| {
                            let namen = [Pad::Start.naam(), Pad::December(0).naam()];
                            for (i, naam) in namen.into_iter().enumerate().take(MAX_PADEN) {
                                tabs.spawn((SpaarpadButton::Tab(i), uikit::tab(naam)));
                            }
                        });
                    panel.spawn((
                        UitlegText,
                        uikit::text("", 13.0, uikit::MUTED),
                        Node {
                            max_width: Val::Px(PANEL_WIDTH - 32.0),
                            ..default()
                        },
                    ));
                    spawn_balk(panel);
                    spawn_beloningen(panel);
                    spawn_opdrachten(panel);
                });
        });
}

fn spawn_balk(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|rij| {
            rij.spawn((PuntenText, uikit::bold("", 14.0, uikit::INK)));
            rij.spawn((NogText, uikit::text("", 12.0, uikit::MUTED)));
        });
    // De balk zelf, met een stip waar elke beloning ligt.
    panel
        .spawn((
            Node {
                height: Val::Px(BALK),
                margin: UiRect::vertical(Val::Px(4.0)),
                border_radius: BorderRadius::all(Val::Px(BALK / 2.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.898, 0.863, 0.796)),
        ))
        .with_children(|balk| {
            balk.spawn((
                BalkVulling,
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    border_radius: BorderRadius::all(Val::Px(BALK / 2.0)),
                    ..default()
                },
                BackgroundColor(uikit::GREEN),
            ));
            for i in 0..MAX_BELONINGEN {
                balk.spawn((
                    BalkStip(i),
                    Node {
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        top: Val::Px(-3.0),
                        width: Val::Px(BALK + 6.0),
                        height: Val::Px(BALK + 6.0),
                        margin: UiRect::left(Val::Px(-(BALK + 6.0) / 2.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(Val::Px(BALK)),
                        ..default()
                    },
                    BackgroundColor(uikit::WHITE),
                    BorderColor::all(uikit::INK),
                ));
            }
        });
}

fn spawn_beloningen(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|rij| {
            for i in 0..MAX_BELONINGEN {
                rij.spawn((
                    BeloningTegel(i),
                    Look::Tile,
                    Node {
                        width: Val::Px(54.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(2.0),
                        padding: UiRect::all(Val::Px(3.0)),
                        ..default()
                    },
                ))
                .with_children(|tegel| {
                    tegel
                        .spawn(Node {
                            width: Val::Px(ICON as f32),
                            height: Val::Px(ICON as f32),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|plek| {
                            plek.spawn((
                                BeloningSpul(i),
                                ItemIcon::new(None, ICON),
                                Node {
                                    width: Val::Px(ICON as f32),
                                    height: Val::Px(ICON as f32),
                                    ..default()
                                },
                            ));
                            plek.spawn((BeloningKnoop(i), uikit::icon_node(PixelIcon::Knoop, 2.0)));
                        });
                    tegel.spawn((
                        BeloningPrijs(i),
                        uikit::bold("", 10.0, uikit::INK),
                        TextLayout::no_wrap(),
                    ));
                    tegel.spawn((
                        BeloningPunten(i),
                        uikit::text("", 10.0, uikit::MUTED),
                        TextLayout::no_wrap(),
                    ));
                });
            }
        });
}

fn spawn_opdrachten(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            Look::Section,
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(10.0)),
                ..default()
            },
        ))
        .with_children(|blok| {
            for i in 0..MAX_OPDRACHTEN {
                blok.spawn((
                    OpdrachtRij(i),
                    Node {
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .with_children(|rij| {
                    rij.spawn(Node {
                        column_gap: Val::Px(1.0),
                        ..default()
                    })
                    .with_children(|pips| {
                        for n in 0..NIVEAUS {
                            pips.spawn((
                                NiveauIcoon(i, n),
                                uikit::icon_node(PixelIcon::Knoop, 1.0),
                            ));
                        }
                    });
                    rij.spawn((
                        OpdrachtTekst(i),
                        uikit::text("", 13.0, uikit::INK),
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ));
                    rij.spawn((OpdrachtStand(i), uikit::bold("", 13.0, uikit::MUTED)));
                });
            }
        });
}

/// Het knopje in de statusbalk, achter de Knopen.
fn spawn_pill(mut commands: Commands, rows: Query<Entity, Added<crate::hud::StatusRow>>) {
    for row in &rows {
        commands.entity(row).with_children(|row| {
            row.spawn((
                PadPill,
                SpaarpadButton::Toggle,
                ClickButton,
                Look::Saldo,
                uikit::Tip(Tekst::Spaarpad.tekst().to_owned()),
                Node {
                    display: Display::None,
                    height: Val::Px(36.0),
                    padding: UiRect::new(Val::Px(6.0), Val::Px(14.0), Val::ZERO, Val::ZERO),
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|pill| {
                pill.spawn(uikit::icon_node(PixelIcon::Ster, 2.0));
                pill.spawn((PillText, uikit::bold("", 14.0, uikit::INK)));
            });
        });
    }
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut paden: ResMut<MijnPaden>,
    mut ui: ResMut<SpaarpadUi>,
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Spaarpad { paden: lijst } => {
                paden.set_if_neq(MijnPaden(lijst.clone()));
            }
            // Een nieuwe verbinding: wat er was, kan van een ander account
            // zijn. Voor een account komt de stand meteen weer.
            ServerMsg::Welcome { .. } => {
                paden.set_if_neq(MijnPaden::default());
                ui.open = false;
            }
            _ => {}
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&SpaarpadButton>,
    mut ui: ResMut<SpaarpadUi>,
    paden: Res<MijnPaden>,
    mut markt: Option<ResMut<MarktUi>>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        match *action {
            SpaarpadButton::Toggle => {
                ui.open = !ui.open;
                if ui.open {
                    // Het seizoenspad eerst, als dat er is: dat loopt af.
                    ui.tab = paden
                        .paden()
                        .iter()
                        .position(|(p, _)| p.seizoen())
                        .unwrap_or(0);
                    if let Some(markt) = markt.as_deref_mut() {
                        markt.open = false;
                    }
                    // Een nieuwe dag of maand kan een pad openen of sluiten.
                    outgoing.write(Outgoing(ClientMsg::ListSpaarpad));
                }
            }
            SpaarpadButton::Close => ui.open = false,
            SpaarpadButton::Tab(i) => ui.tab = i,
        }
    }
}

/// De Markt staat op dezelfde plek op het scherm.
fn close_for_markt(markt: Option<Res<MarktUi>>, mut ui: ResMut<SpaarpadUi>) {
    if let Some(markt) = markt
        && markt.is_changed()
        && markt.open
        && ui.open
    {
        ui.open = false;
    }
}

fn show_pill(
    paden: Res<MijnPaden>,
    ui: Res<SpaarpadUi>,
    flags: Option<Res<ServerFlags>>,
    mut pills: Query<(&mut Node, &mut On), With<PadPill>>,
    mut texts: Query<&mut Text, With<PillText>>,
) {
    let flags_changed = flags.as_ref().is_some_and(|f| f.is_changed());
    if !paden.is_changed() && !ui.is_changed() && !flags_changed {
        return;
    }
    let aan = flags.is_none_or(|f| f.aan(pixelplein_protocol::Flag::Spaarpad));
    let tekst = pil_tekst(&paden.paden()).filter(|_| aan);
    for (mut node, mut on) in &mut pills {
        let display = if tekst.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        on.set_if_neq(On(ui.open));
    }
    for mut text in &mut texts {
        let nieuw = tekst.clone().unwrap_or_default();
        if text.0 != nieuw {
            text.0 = nieuw;
        }
    }
}

fn show_tabs(
    paden: Res<MijnPaden>,
    ui: Res<SpaarpadUi>,
    mut tabs: Query<(&SpaarpadButton, &mut On, &mut Node)>,
    mut rows: Query<&mut Node, (With<TabRow>, Without<SpaarpadButton>)>,
) {
    if !paden.is_changed() && !ui.is_changed() {
        return;
    }
    let n = paden.paden().len();
    for (action, mut on, mut node) in &mut tabs {
        if let SpaarpadButton::Tab(i) = action {
            on.set_if_neq(On(*i == ui.tab.min(n.saturating_sub(1))));
            node.display = if *i < n { Display::Flex } else { Display::None };
        }
    }
    for mut node in &mut rows {
        node.display = if n > 1 { Display::Flex } else { Display::None };
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show_panel(
    paden: Res<MijnPaden>,
    ui: Res<SpaarpadUi>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<PadPanel>>,
        Query<&mut Node, With<BalkVulling>>,
        Query<(&mut Node, &BalkStip, &mut BackgroundColor)>,
        Query<(&mut Node, &BeloningTegel, &mut uikit::Off)>,
        Query<(&mut Node, &OpdrachtRij)>,
        Query<(&mut Node, &BeloningKnoop)>,
        Query<(&mut Node, &BeloningSpul)>,
    )>,
    mut spul: Query<(&mut ItemIcon, &BeloningSpul)>,
    mut pips: Query<(&mut PixelIcon, &NiveauIcoon)>,
    mut texts: ParamSet<(
        Query<&mut Text, With<UitlegText>>,
        Query<&mut Text, With<PuntenText>>,
        Query<&mut Text, With<NogText>>,
        Query<(&mut Text, &BeloningPrijs)>,
        Query<(&mut Text, &BeloningPunten)>,
        Query<(&mut Text, &mut TextColor, &OpdrachtTekst)>,
        Query<(&mut Text, &OpdrachtStand)>,
    )>,
) {
    if !paden.is_changed() && !ui.is_changed() {
        return;
    }
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    let lijst = paden.paden();
    let gekozen = lijst
        .get(ui.tab.min(lijst.len().saturating_sub(1)))
        .copied();
    for mut node in &mut nodes.p0() {
        node.display = show(ui.open && gekozen.is_some());
    }
    let Some((pad, tellers)) = gekozen else {
        return;
    };
    let punten = pad.punten(tellers);
    let max = pad.max_punten().max(1);
    let deel = |p: u32| p as f32 / max as f32 * 100.0;
    for mut node in &mut nodes.p1() {
        node.width = Val::Percent(deel(punten.min(max)));
    }
    let beloningen = pad.beloningen();
    for (mut node, BalkStip(i), mut kleur) in &mut nodes.p2() {
        let b = beloningen.get(*i);
        node.display = show(b.is_some());
        if let Some(b) = b {
            node.left = Val::Percent(deel(b.punten));
            let gehaald = b.punten <= punten;
            kleur.set_if_neq(BackgroundColor(if gehaald {
                uikit::YELLOW
            } else {
                uikit::WHITE
            }));
        }
    }
    for (mut node, BeloningTegel(i), mut off) in &mut nodes.p3() {
        let b = beloningen.get(*i);
        node.display = show(b.is_some());
        off.set_if_neq(uikit::Off(b.is_some_and(|b| b.punten > punten)));
    }
    for (mut node, OpdrachtRij(i)) in &mut nodes.p4() {
        node.display = show(*i < pad.opdrachten().len());
    }
    let is_spul = |i: usize| matches!(beloningen.get(i).map(|b| b.prijs), Some(Prijs::Spul(_)));
    for (mut node, BeloningKnoop(i)) in &mut nodes.p5() {
        node.display = show(!is_spul(*i));
    }
    for (mut node, BeloningSpul(i)) in &mut nodes.p6() {
        node.display = show(is_spul(*i));
    }
    for (mut icon, BeloningSpul(i)) in &mut spul {
        let def = match beloningen.get(*i).map(|b| b.prijs) {
            Some(Prijs::Spul(def)) => Some(def.to_owned()),
            _ => None,
        };
        if icon.def != def {
            icon.def = def;
        }
    }
    let regels = regels(pad, tellers);
    for (mut icon, NiveauIcoon(i, n)) in &mut pips {
        let gehaald = regels.get(*i).is_some_and(|r| r.niveau > *n);
        icon.set_if_neq(if gehaald {
            PixelIcon::Ster
        } else {
            PixelIcon::Knoop
        });
    }
    for mut text in &mut texts.p0() {
        text.0 = uitleg(pad, vandaag());
    }
    for mut text in &mut texts.p1() {
        text.0 = tekst!(PadPunten, punten, max = pad.max_punten());
    }
    for mut text in &mut texts.p2() {
        text.0 = volgende_beloning(pad, punten);
    }
    for (mut text, BeloningPrijs(i)) in &mut texts.p3() {
        text.0 = beloningen
            .get(*i)
            // Spul toont zijn plaatje; een naam past niet op de tegel en
            // staat al boven de balk als het de volgende is.
            .map(|b| match b.prijs {
                Prijs::Knopen(n) => n.to_string(),
                Prijs::Spul(_) => String::new(),
            })
            .unwrap_or_default();
    }
    for (mut text, BeloningPunten(i)) in &mut texts.p4() {
        text.0 = beloningen
            .get(*i)
            .map(|b| b.punten.to_string())
            .unwrap_or_default();
    }
    for (mut text, mut kleur, OpdrachtTekst(i)) in &mut texts.p5() {
        let Some(r) = regels.get(*i) else {
            text.0.clear();
            continue;
        };
        text.0.clone_from(&r.tekst);
        let colour = if r.volgende {
            uikit::TERRA
        } else if r.niveau == NIVEAUS {
            uikit::MUTED
        } else {
            uikit::INK
        };
        kleur.set_if_neq(TextColor(colour));
    }
    for (mut text, OpdrachtStand(i)) in &mut texts.p6() {
        text.0 = regels.get(*i).map(|r| r.stand.clone()).unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::Teller;
    use pixelplein_protocol::spaarpad::dag;

    fn stand(teller: Teller, aantal: u32) -> TellerStand {
        TellerStand { teller, aantal }
    }

    #[test]
    fn regels_zeggen_wat_er_nog_moet() {
        let tellers = [stand(Teller::Praat, 12), stand(Teller::Zwaai, 20)];
        let r = regels(Pad::Start, &tellers);
        assert_eq!(r.len(), Pad::Start.opdrachten().len());
        assert_eq!(r[0].tekst, "Zeg 50 keer iets tegen iemand");
        assert_eq!(r[0].stand, "12/50");
        assert_eq!(r[0].niveau, 2);
        assert_eq!(r[1].niveau, 3, "zwaaien is af");
        assert_eq!(r[1].stand, "20/20");
        // De rondleiding wijst naar de eerste opdracht zonder niveau.
        assert!(r[2].volgende, "{r:?}");
        assert_eq!(r[2].tekst, "Koop iets op de Markt");
        assert_eq!(r.iter().filter(|r| r.volgende).count(), 1);
        // Een seizoenspad is geen rondleiding.
        assert!(regels(Pad::December(2026), &[]).iter().all(|r| !r.volgende));
    }

    #[test]
    fn het_knopje_wijst_de_weg_en_daarna_de_punten() {
        assert_eq!(pil_tekst(&[]), None, "gasten hebben geen pad");
        let leeg: &[TellerStand] = &[];
        assert_eq!(
            pil_tekst(&[(Pad::Start, leeg)]).as_deref(),
            Some("Volgende: Zeg iets tegen iemand")
        );
        let eerste: Vec<TellerStand> = Pad::Start
            .opdrachten()
            .iter()
            .map(|o| stand(o.teller, 1))
            .collect();
        assert_eq!(
            pil_tekst(&[(Pad::Start, &eerste), (Pad::December(2026), leeg)]).as_deref(),
            Some("Spaarpad 100/600")
        );
        let alles: Vec<TellerStand> = Pad::Start
            .opdrachten()
            .iter()
            .map(|o| stand(o.teller, o.max()))
            .collect();
        assert_eq!(
            pil_tekst(&[(Pad::Start, &alles), (Pad::December(2026), leeg)]).as_deref(),
            Some("Winterpad 0/360")
        );
    }

    #[test]
    fn beloningen_en_uitleg() {
        assert_eq!(
            volgende_beloning(Pad::Start, 0),
            "Nog 30 punten tot: 50 Knopen"
        );
        assert_eq!(
            volgende_beloning(Pad::Start, 60),
            "Nog 20 punten tot: Plant"
        );
        assert_eq!(
            volgende_beloning(Pad::Start, 600),
            "Alles gehaald! Mooi gedaan."
        );
        let winter = Pad::December(2026);
        assert!(uitleg(winter, dag(2026, 12, 9)).contains("Nog 23 dagen"));
        assert!(uitleg(winter, dag(2026, 12, 31)).contains("laatste dag"));
    }
}
