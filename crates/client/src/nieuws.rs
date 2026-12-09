//! "Wat is nieuw": de knop met het cadeautje rechtsboven opent een venster
//! met wat er de laatste dagen in Pixelplein is uitgebracht, nieuwste dag
//! bovenaan. De tekst komt uit `docs/CHANGELOG.md`, die bij elke uitrol
//! vanzelf wordt aangevuld en in het spel wordt meegebouwd. Regels die
//! "Achter de schermen" zijn, staan hier niet: die veranderen niets aan het
//! spel.
//!
//! Staat er iets nieuws sinds je het venster de vorige keer opende, dan
//! staat er een getal op de knop.

use bevy::prelude::*;
use pixelplein_tekst::Tekst;

use crate::palette;
use crate::ui_hit::{ButtonClicked, Solid, UiHitPlugin};
use crate::uikit::{self, Accent, Bar, Look, PixelIcon, slot};

/// De changelog zoals hij was toen deze versie werd gebouwd.
const CHANGELOG: &str = include_str!("../../../docs/CHANGELOG.md");

/// Zoveel dagen staan er in het venster.
pub const DAGEN: usize = 7;

const VENSTER_BREEDTE: f32 = 440.0;

/// Eén dag uit de changelog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dag {
    /// Het kopje, zoals "Woensdag 9 december 2026".
    pub kop: String,
    /// De regels, met het nummer van de PR.
    pub regels: Vec<(u32, String)>,
}

/// De dagen uit `tekst` met wat spelers zien, nieuwste eerst; dagen
/// zonder zulke regels vallen weg.
pub fn lees(tekst: &str) -> Vec<Dag> {
    let mut dagen: Vec<Dag> = Vec::new();
    for regel in tekst.lines() {
        if let Some(kop) = regel.strip_prefix("## ") {
            dagen.push(Dag {
                kop: kop.trim().to_owned(),
                regels: Vec::new(),
            });
            continue;
        }
        let (Some(dag), Some(punt)) = (dagen.last_mut(), regel.strip_prefix("- ")) else {
            continue;
        };
        let Some((zin, nummer)) = punt.trim_end().rsplit_once(" (#") else {
            continue;
        };
        let Some(nummer) = nummer.strip_suffix(')').and_then(|n| n.parse().ok()) else {
            continue;
        };
        if zin.starts_with("Achter de schermen") {
            continue;
        }
        dag.regels.push((nummer, zin.to_owned()));
    }
    dagen.retain(|d| !d.regels.is_empty());
    dagen
}

/// Het venster en wat het weet.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct NieuwsUi {
    pub open: bool,
    /// Het venster ging deze frame open: sluit de andere.
    pub just_opened: bool,
    pub dagen: Vec<Dag>,
    /// Het hoogste PR-nummer dat je zag toen je het venster opende.
    pub gezien: u32,
}

impl Default for NieuwsUi {
    fn default() -> Self {
        Self::new(lees(CHANGELOG), crate::storage::load_nieuws_gezien())
    }
}

impl NieuwsUi {
    pub fn new(mut dagen: Vec<Dag>, gezien: u32) -> Self {
        dagen.truncate(DAGEN);
        Self {
            open: false,
            just_opened: false,
            dagen,
            gezien,
        }
    }

    /// Het hoogste PR-nummer in het venster.
    pub fn nieuwste(&self) -> u32 {
        self.regels().map(|(n, _)| *n).max().unwrap_or(0)
    }

    fn regels(&self) -> impl Iterator<Item = &(u32, String)> {
        self.dagen.iter().flat_map(|d| &d.regels)
    }

    /// Hoeveel regels je nog niet zag.
    pub fn ongezien(&self) -> usize {
        self.regels().filter(|(n, _)| *n > self.gezien).count()
    }

    pub fn press(&mut self, knop: NieuwsKnop) {
        match knop {
            NieuwsKnop::Toggle => self.open = !self.open,
            NieuwsKnop::Sluit => self.open = false,
        }
        if self.open {
            self.just_opened = true;
            let nieuwste = self.nieuwste();
            if nieuwste > self.gezien {
                self.gezien = nieuwste;
                crate::storage::save_nieuws_gezien(nieuwste);
            }
        }
    }
}

/// De knoppen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum NieuwsKnop {
    Toggle,
    Sluit,
}

#[derive(Component)]
struct Venster;

#[derive(Component)]
struct Teller;

#[derive(Component)]
struct TellerTekst;

pub struct NieuwsPlugin;

impl Plugin for NieuwsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.init_resource::<NieuwsUi>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (press, close_for_other_panels, show).chain());
    }
}

fn spawn(mut commands: Commands, bars: Option<Res<uikit::Toolbars>>, ui: Res<NieuwsUi>) {
    let tool = uikit::spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Corner,
        slot::NIEUWS,
        PixelIcon::Cadeau,
        NieuwsKnop::Toggle,
    );
    // Alleen in beeld als de flag aan staat (standaard alleen voor beheerders).
    commands
        .entity(tool)
        .insert(crate::net::FlagKnop(pixelplein_protocol::Flag::WatIsNieuw));
    commands.entity(tool).with_children(|b| {
        b.spawn(uikit::text(
            Tekst::WatIsNieuw.tekst(),
            13.0,
            palette::PANEL_TEXT,
        ));
        b.spawn((
            Teller,
            Look::Badge,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: Val::Px(-8.0),
                right: Val::Px(-8.0),
                min_width: Val::Px(20.0),
                height: Val::Px(20.0),
                padding: UiRect::horizontal(Val::Px(4.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            children![(
                TellerTekst,
                uikit::bold("", 11.0, palette::INK),
                uikit::Label
            )],
        ));
    });

    // Midden bovenin, zoals de andere vensters.
    let midden = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .id();
    commands
        .spawn((
            Venster,
            Solid,
            Look::Panel,
            ChildOf(midden),
            Node {
                max_width: Val::Percent(96.0),
                ..uikit::window_node(VENSTER_BREEDTE)
            },
        ))
        .with_children(|venster| {
            uikit::spawn_window_bar(
                venster,
                Accent::Pink,
                PixelIcon::Cadeau,
                Tekst::WatIsNieuw.tekst(),
                (),
                NieuwsKnop::Sluit,
            );
            venster.spawn(uikit::text(
                Tekst::WatIsNieuwUitleg.tekst(),
                13.0,
                palette::PANEL_HINT,
            ));
            venster
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    max_height: Val::Px(420.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                })
                .with_children(|lijst| {
                    for dag in &ui.dagen {
                        lijst.spawn(uikit::section()).with_children(|blok| {
                            blok.spawn(uikit::field_label(dag.kop.clone()));
                            for (_, zin) in &dag.regels {
                                blok.spawn((
                                    uikit::text(format!("• {zin}"), 14.0, palette::PANEL_TEXT),
                                    Node {
                                        max_width: Val::Px(VENSTER_BREEDTE - 64.0),
                                        ..default()
                                    },
                                ));
                            }
                        });
                    }
                });
        });
}

fn press(
    mut clicked: MessageReader<ButtonClicked>,
    knoppen: Query<&NieuwsKnop>,
    mut ui: ResMut<NieuwsUi>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if let Ok(knop) = knoppen.get(*entity) {
            ui.press(*knop);
        }
    }
}

/// Eén venster in het midden tegelijk: gaat dit open, dan gaan de andere
/// dicht, en andersom.
#[allow(clippy::type_complexity)]
fn close_for_other_panels(
    mut ui: ResMut<NieuwsUi>,
    mut others: ParamSet<(
        Option<ResMut<crate::markt::MarktUi>>,
        Option<ResMut<crate::plekken::Plekken>>,
        Option<ResMut<crate::account::AccountForm>>,
        Option<ResMut<crate::buren::BurenUi>>,
        Option<ResMut<crate::moderatie::ModUi>>,
        Option<ResMut<crate::gastenboek::GastenboekUi>>,
    )>,
) {
    if ui.just_opened {
        ui.just_opened = false;
        if let Some(mut m) = others.p0().filter(|m| m.open) {
            m.open = false;
        }
        if let Some(mut p) = others.p1().filter(|p| p.map_open || p.settings_open) {
            p.map_open = false;
            p.settings_open = false;
        }
        if let Some(mut a) = others.p2().filter(|a| a.open) {
            a.open = false;
        }
        if let Some(mut b) = others.p3().filter(|b| b.open) {
            b.open = false;
        }
        if let Some(mut m) = others.p4().filter(|m| m.open) {
            m.open = false;
        }
        if let Some(mut g) = others.p5().filter(|g| g.open) {
            g.open = false;
        }
        return;
    }
    if !ui.open {
        return;
    }
    let opened = others.p0().is_some_and(|m| m.is_changed() && m.open)
        || others
            .p1()
            .is_some_and(|p| p.is_changed() && (p.map_open || p.settings_open))
        || others.p2().is_some_and(|a| a.is_changed() && a.open)
        || others.p3().is_some_and(|b| b.is_changed() && b.open)
        || others.p4().is_some_and(|m| m.is_changed() && m.open)
        || others.p5().is_some_and(|g| g.is_changed() && g.open);
    if opened {
        ui.open = false;
    }
}

#[allow(clippy::type_complexity)]
fn show(
    ui: Res<NieuwsUi>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<Venster>>,
        Query<&mut Node, With<Teller>>,
    )>,
    mut teller: Query<&mut Text, With<TellerTekst>>,
) {
    if !ui.is_changed() {
        return;
    }
    let toon = |aan: bool| if aan { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = toon(ui.open);
    }
    let ongezien = ui.ongezien();
    for mut node in &mut nodes.p1() {
        node.display = toon(ongezien > 0);
    }
    let getal = if ongezien > 9 {
        "9+".to_owned()
    } else {
        ongezien.to_string()
    };
    for mut text in &mut teller {
        if text.0 != getal {
            text.0.clone_from(&getal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOORBEELD: &str = "# Wat is er nieuw\n\nUitleg.\n\n\
        ## Woensdag 9 december 2026\n\n\
        - Gastenboek voor plekken (#100)\n\
        - Achter de schermen: back-ups (#90)\n\n\
        ## Dinsdag 8 december 2026\n\n\
        - Achter de schermen: testserver (#23)\n\n\
        ## Maandag 7 december 2026\n\n\
        - Samen in een plek (met vrienden) (#7)\n";

    #[test]
    fn leest_dagen_zonder_achter_de_schermen() {
        let dagen = lees(VOORBEELD);
        assert_eq!(dagen.len(), 2);
        assert_eq!(dagen[0].kop, "Woensdag 9 december 2026");
        assert_eq!(
            dagen[0].regels,
            vec![(100, "Gastenboek voor plekken".into())]
        );
        assert_eq!(
            dagen[1].regels,
            vec![(7, "Samen in een plek (met vrienden)".into())]
        );
    }

    #[test]
    fn de_echte_changelog_heeft_regels() {
        let dagen = lees(CHANGELOG);
        assert!(!dagen.is_empty());
        assert!(dagen.iter().all(|d| !d.regels.is_empty()));
    }

    #[test]
    fn openen_telt_als_gezien() {
        let mut ui = NieuwsUi::new(lees(VOORBEELD), 7);
        assert_eq!(ui.nieuwste(), 100);
        assert_eq!(ui.ongezien(), 1);
        ui.press(NieuwsKnop::Toggle);
        assert!(ui.open && ui.just_opened);
        assert_eq!(ui.ongezien(), 0);
        ui.press(NieuwsKnop::Sluit);
        assert!(!ui.open);
    }
}
