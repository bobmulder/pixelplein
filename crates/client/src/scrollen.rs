//! Scrollen in panelen, met het muiswiel en met een vinger.
//!
//! - Elke node met `overflow.y == Scroll` scrolt met het muiswiel als de
//!   muis erboven is ([`wiel`]), en met een vinger die erover sleept
//!   ([`slepen`]). Na het loslaten glijdt de lijst nog even door.
//! - Een paneel dat niet op het scherm past (een telefoon is laag), wordt
//!   zo hoog als er plek is en scrolt dan zelf ([`past_in_scherm`]). Wordt
//!   het venster groter, dan krijgt het paneel zijn eigen hoogte terug.
//!
//! Slepen begint pas na een paar pixels: een tik op een knop in een lijst
//! blijft een klik, en wie sleept, klikt niet. Op een node met
//! [`EigenSleep`] (het tekenvel, het whiteboard) betekent slepen iets
//! anders, dus daar scrolt het niet.

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::ui::{CalculatedClip, ComputedNode, ComputedStackIndex, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use crate::touch::{TouchPointer, physical_pointer};
use crate::ui_hit::{ClickButton, PointerOnUi, Solid};

/// Slepen over deze node scrolt niet: de node gebruikt het slepen zelf.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct EigenSleep;

/// Pixels per regel van het muiswiel.
const WIELREGEL: f32 = 40.0;
/// Zoveel logische pixels moet een vinger bewegen voor het slepen begint.
pub const DREMPEL: f32 = 8.0;
/// Ruimte tussen een ingekort paneel en de rand van het scherm, in
/// logische pixels.
pub const MARGE: f32 = 8.0;
/// Lager dan dit (logische pixels) wordt een paneel nooit.
const MIN_HOOGTE: f32 = 120.0;
/// Hoe snel het doorglijden afneemt: de snelheid per seconde maal
/// `e^-REMMING`.
const REMMING: f32 = 5.0;
/// Onder deze snelheid (logische pixels per seconde) stopt het glijden.
const STILSTAND: f32 = 30.0;

/// Scrollen in panelen. [`crate::ui_hit::UiHitPlugin`] voegt het toe.
pub struct ScrollenPlugin;

impl Plugin for ScrollenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Slepen>()
            .add_systems(
                PreUpdate,
                slepen
                    .after(crate::ui_hit::hit_test)
                    .after(bevy::input::InputSystems),
            )
            .add_systems(Update, wiel)
            .add_systems(
                PostUpdate,
                (past_in_scherm, titelbalk_blijft_staan)
                    .chain()
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

/// Hoeveel een scrollnode nog kan scrollen, in zijn eigen (logische)
/// pixels.
fn ruimte(node: &ComputedNode) -> f32 {
    ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0)
}

/// Schuift `positie` `dy` logische pixels op, binnen wat `node` toelaat.
fn schuif(positie: &mut ScrollPosition, node: &ComputedNode, dy: f32) {
    let nieuw = (positie.y + dy).clamp(0.0, ruimte(node));
    if positie.y != nieuw {
        positie.y = nieuw;
    }
}

type Lijsten<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Node,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        Option<&'static CalculatedClip>,
        &'static ComputedStackIndex,
        &'static mut ScrollPosition,
    ),
>;

/// De bovenste scrollnode onder `punt` (fysieke pixels) die nog kan
/// scrollen.
fn lijst_onder(lijsten: &Lijsten, punt: Vec2) -> Option<Entity> {
    lijsten
        .iter()
        .filter(|(_, node, computed, at, visible, clip, ..)| {
            node.overflow.y == OverflowAxis::Scroll
                && visible.get()
                && ruimte(computed) > 0.0
                && clip.is_none_or(|c| c.contains_point(punt))
                && computed.contains_point(**at, punt)
        })
        .max_by_key(|(.., stapel, _)| stapel.0)
        .map(|(entity, ..)| entity)
}

/// Het muiswiel scrolt de lijst onder de muis.
fn wiel(
    windows: Query<&Window, With<PrimaryWindow>>,
    scroll: Option<Res<AccumulatedMouseScroll>>,
    mut lijsten: Lijsten,
) {
    let Some(scroll) = scroll else {
        return;
    };
    let dy = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y * WIELREGEL,
        MouseScrollUnit::Pixel => scroll.delta.y,
    };
    if dy == 0.0 {
        return;
    }
    let Some(cursor) = windows
        .single()
        .ok()
        .and_then(Window::physical_cursor_position)
    else {
        return;
    };
    if let Some(lijst) = lijst_onder(&lijsten, cursor)
        && let Ok((_, _, node, .., mut positie)) = lijsten.get_mut(lijst)
    {
        schuif(&mut positie, node, -dy);
    }
}

/// Eén vinger die over een lijst sleept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sleep {
    /// Waar de vinger vorig frame was, in logische pixels.
    vorige: Vec2,
    /// Hoe ver de vinger al bewoog voor het slepen begon.
    afstand: f32,
    /// Het slepen is begonnen: de lijst volgt de vinger en er is geen klik.
    pub actief: bool,
}

impl Sleep {
    pub fn new(begin: Vec2) -> Self {
        Self {
            vorige: begin,
            afstand: 0.0,
            actief: false,
        }
    }

    /// De vinger is nu op `nu`: hoeveel logische pixels de lijst omhoog
    /// moet, zodra het slepen begonnen is.
    pub fn beweeg(&mut self, nu: Vec2) -> Option<f32> {
        let stap = nu - self.vorige;
        self.vorige = nu;
        if !self.actief {
            self.afstand += stap.length();
            if self.afstand < DREMPEL {
                return None;
            }
            self.actief = true;
        }
        Some(-stap.y)
    }
}

/// Het slepen of doorglijden dat nu bezig is.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct Slepen {
    /// De lijst die gesleept of doorgegleden wordt.
    lijst: Option<Entity>,
    sleep: Option<Sleep>,
    /// Logische pixels per seconde, omhoog positief.
    snelheid: f32,
}

/// Een vinger die over een lijst sleept, scrolt die lijst.
#[allow(clippy::too_many_arguments)]
fn slepen(
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touch: Option<Res<TouchPointer>>,
    time: Option<Res<Time>>,
    eigen: Query<(), With<EigenSleep>>,
    ui: Option<ResMut<PointerOnUi>>,
    mut toestand: ResMut<Slepen>,
    mut lijsten: Lijsten,
) {
    let (Some(buttons), Ok(window)) = (buttons, windows.single()) else {
        return;
    };
    let dt = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    let vinger = touch.as_deref().and_then(|t| t.0);
    let toestand = &mut *toestand;

    if buttons.just_pressed(MouseButton::Left) {
        // Een nieuwe aanraking stopt het doorglijden.
        *toestand = Slepen::default();
        let op_eigen = ui
            .as_deref()
            .and_then(|u| u.pressed)
            .is_some_and(|e| eigen.contains(e));
        if let Some(at) = vinger
            && !op_eigen
            && let Some(punt) = physical_pointer(window, touch.as_deref())
        {
            toestand.lijst = lijst_onder(&lijsten, punt);
            if toestand.lijst.is_some() {
                toestand.sleep = Some(Sleep::new(at));
            }
        }
    }

    let Some(lijst) = toestand.lijst else {
        return;
    };
    let Ok((_, _, node, .., mut positie)) = lijsten.get_mut(lijst) else {
        *toestand = Slepen::default();
        return;
    };

    if let Some(sleep) = &mut toestand.sleep {
        if buttons.pressed(MouseButton::Left)
            && let Some(at) = vinger
        {
            let was_actief = sleep.actief;
            if let Some(dy) = sleep.beweeg(at * naar_ui(window, node)) {
                if !was_actief && let Some(mut ui) = ui {
                    // Wie sleept, klikt niet.
                    ui.pressed = None;
                }
                schuif(&mut positie, node, dy);
                if dt > 0.0 {
                    // Een beetje uitgemiddeld, tegen haperende frames.
                    toestand.snelheid = 0.5 * toestand.snelheid + 0.5 * dy / dt;
                }
            }
            return;
        }
        // Losgelaten: alleen na echt slepen glijdt de lijst door.
        if !sleep.actief {
            *toestand = Slepen::default();
            return;
        }
        toestand.sleep = None;
    }

    // Doorglijden.
    toestand.snelheid *= (-REMMING * dt).exp();
    if toestand.snelheid.abs() < STILSTAND {
        *toestand = Slepen::default();
        return;
    }
    schuif(&mut positie, node, toestand.snelheid * dt);
}

/// Van logische vensterpixels naar pixels van de UI (die met de UiScale
/// kleiner kan zijn).
fn naar_ui(window: &Window, node: &ComputedNode) -> f32 {
    let factor = window.scale_factor() * node.inverse_scale_factor();
    if factor > 0.0 { factor } else { 1.0 }
}

/// Hoe hoog een paneel van `boven` tot `onder` mag zijn op een scherm dat
/// `hoogte` hoog is (alles in dezelfde pixels), of `None` als het past.
///
/// Steekt het onder uit, dan blijft de bovenkant staan en loopt het tot
/// `bodem` (de bovenkant van de werkbalk, of de onderrand); steekt het
/// boven uit (het groeit vanuit een hoek onderaan), dan blijft de
/// onderkant staan; steekt het aan beide kanten uit, dan wordt het zo
/// hoog als er plek is. Er blijft `marge` vrij tot de rand.
pub fn beschikbare_hoogte(
    boven: f32,
    onder: f32,
    hoogte: f32,
    bodem: f32,
    marge: f32,
    minimum: f32,
) -> Option<f32> {
    // Afrondingen van de layout tellen niet als uitsteken.
    const SPEELRUIMTE: f32 = 1.0;
    let boven_uit = boven < -SPEELRUIMTE;
    let onder_uit = onder > hoogte + SPEELRUIMTE;
    let beschikbaar = match (boven_uit, onder_uit) {
        (false, false) => return None,
        (false, true) => bodem - marge - boven,
        (true, false) => onder - marge,
        (true, true) => bodem - 2.0 * marge,
    };
    Some(beschikbaar.max(minimum))
}

/// Een paneel dat ingekort is om op het scherm te passen: wat het eerst
/// had, om het terug te zetten.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Ingekort {
    max_height: Val,
    overflow: Overflow,
}

/// Een kind van een [`Ingekort`] paneel: hoeveel het eerst mocht krimpen.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
struct KrimpWas(f32);

type Panelen<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
    (With<Solid>, Without<ClickButton>),
>;

/// Kort panelen in die niet op het scherm passen, met de layout van het
/// vorige frame, en zet ze terug als het venster van grootte verandert.
#[allow(clippy::too_many_arguments)]
fn past_in_scherm(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut vorig_venster: Local<UVec2>,
    balken: Option<Res<crate::uikit::Toolbars>>,
    balk: Query<(&ComputedNode, &UiGlobalTransform)>,
    panelen: Panelen,
    ouders: Query<&ChildOf>,
    kinderen: Query<&Children>,
    ingekort: Query<(Entity, &Ingekort)>,
    mut nodes: Query<(&mut Node, Option<&KrimpWas>)>,
    mut posities: Query<&mut ScrollPosition>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let venster = window.physical_size();

    // Een ander venster: alles terug, het volgende frame opnieuw meten.
    if venster != *vorig_venster {
        *vorig_venster = venster;
        for (paneel, was) in &ingekort {
            if let Ok((mut node, _)) = nodes.get_mut(paneel) {
                node.max_height = was.max_height;
                node.overflow = was.overflow;
            }
            if let Ok(mut positie) = posities.get_mut(paneel) {
                positie.y = 0.0;
            }
            commands.entity(paneel).remove::<Ingekort>();
            for kind in kinderen.get(paneel).into_iter().flatten() {
                if let Ok((mut node, Some(krimp))) = nodes.get_mut(*kind) {
                    node.flex_shrink = krimp.0;
                    commands.entity(*kind).remove::<KrimpWas>();
                }
            }
        }
        return;
    }

    let hoogte = venster.y as f32;
    // De bovenkant van de werkbalk onderaan: een paneel daarboven blijft
    // erboven, zodat de knoppen te zien en te bedienen blijven.
    let werkbalk = balken
        .and_then(|b| balk.get(b.bottom).ok())
        .filter(|(node, _)| node.size().y > 0.0)
        .map(|(node, at)| at.translation.y - node.size().y / 2.0);
    let te_groot: Vec<(Entity, f32)> = panelen
        .iter()
        .filter(|(_, node, _, visible)| visible.get() && node.size().y > 0.0)
        .filter_map(|(entity, node, at, _)| {
            let midden = at.translation.y;
            let half = node.size().y / 2.0;
            let boven = midden - half;
            let bodem = werkbalk.filter(|w| boven < *w).unwrap_or(hoogte);
            // Van logische naar fysieke pixels.
            let schaal = 1.0 / node.inverse_scale_factor();
            beschikbare_hoogte(
                boven,
                midden + half,
                hoogte,
                bodem,
                MARGE * schaal,
                MIN_HOOGTE * schaal,
            )
            .map(|h| (entity, h * node.inverse_scale_factor()))
        })
        .collect();

    for &(paneel, max) in &te_groot {
        // Alleen het buitenste paneel, en niet iets dat al in een lijst of
        // een afgeknipt vak zit.
        let binnen = ouders.iter_ancestors(paneel).any(|ouder| {
            te_groot.iter().any(|(e, _)| *e == ouder)
                || nodes
                    .get(ouder)
                    .is_ok_and(|(node, _)| node.overflow.y != OverflowAxis::Visible)
        });
        if binnen {
            continue;
        }
        let Ok((mut node, _)) = nodes.get_mut(paneel) else {
            continue;
        };
        if !ingekort.contains(paneel) {
            commands.entity(paneel).insert(Ingekort {
                max_height: node.max_height,
                overflow: node.overflow,
            });
        }
        node.max_height = Val::Px(max);
        node.overflow.y = OverflowAxis::Scroll;
        let kolom = matches!(
            node.flex_direction,
            FlexDirection::Column | FlexDirection::ColumnReverse
        );
        if !kolom {
            continue;
        }
        // Wat erin staat, krimpt niet mee: het paneel scrolt.
        for kind in kinderen.get(paneel).into_iter().flatten() {
            if let Ok((mut node, krimp)) = nodes.get_mut(*kind)
                && krimp.is_none()
            {
                commands.entity(*kind).insert(KrimpWas(node.flex_shrink));
                node.flex_shrink = 0.0;
            }
        }
    }
}

/// Scrolt een venster dat niet op het scherm past, dan blijft zijn
/// titelbalk bovenaan staan: hij schuift precies zo ver terug als het
/// venster scrolt, en ligt boven wat eronder doorschuift. Zo blijft het
/// kruisje altijd te bereiken.
fn titelbalk_blijft_staan(
    mut commands: Commands,
    mut balken: Query<(
        Entity,
        &crate::uikit::Look,
        &ChildOf,
        &mut Node,
        Option<&mut ZIndex>,
    )>,
    posities: Query<&ScrollPosition>,
) {
    for (balk, look, ouder, mut node, z) in &mut balken {
        if !matches!(look, crate::uikit::Look::TitleBar(_)) {
            continue;
        }
        let terug = posities.get(ouder.parent()).map_or(0.0, |p| p.y.max(0.0));
        let top = Val::Px(terug);
        if node.top != top {
            node.top = top;
        }
        match z {
            Some(mut z) if z.0 != 1 => z.0 = 1,
            Some(_) => {}
            None => {
                commands.entity(balk).insert(ZIndex(1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn een_paneel_dat_past_blijft_zoals_het_is() {
        assert_eq!(
            beschikbare_hoogte(84.0, 600.0, 700.0, 700.0, 8.0, 120.0),
            None
        );
        // Precies tot de rand is ook passen.
        assert_eq!(
            beschikbare_hoogte(0.0, 700.0, 700.0, 700.0, 8.0, 120.0),
            None
        );
        assert_eq!(
            beschikbare_hoogte(0.0, 700.5, 700.0, 700.0, 8.0, 120.0),
            None
        );
    }

    #[test]
    fn onder_uitsteken_houdt_de_bovenkant() {
        assert_eq!(
            beschikbare_hoogte(84.0, 1000.0, 700.0, 700.0, 8.0, 120.0),
            Some(608.0)
        );
    }

    #[test]
    fn onder_uitsteken_stopt_boven_de_werkbalk() {
        assert_eq!(
            beschikbare_hoogte(84.0, 1000.0, 700.0, 620.0, 8.0, 120.0),
            Some(528.0)
        );
    }

    #[test]
    fn boven_uitsteken_houdt_de_onderkant() {
        // Groeit vanuit een hoek onderaan.
        assert_eq!(
            beschikbare_hoogte(-200.0, 640.0, 700.0, 700.0, 8.0, 120.0),
            Some(632.0)
        );
    }

    #[test]
    fn aan_beide_kanten_uitsteken_wordt_schermhoog() {
        assert_eq!(
            beschikbare_hoogte(-50.0, 800.0, 700.0, 700.0, 8.0, 120.0),
            Some(684.0)
        );
    }

    #[test]
    fn nooit_lager_dan_het_minimum() {
        assert_eq!(
            beschikbare_hoogte(650.0, 900.0, 700.0, 700.0, 8.0, 120.0),
            Some(120.0)
        );
    }

    #[test]
    fn een_tik_is_geen_slepen() {
        let mut sleep = Sleep::new(Vec2::new(100.0, 100.0));
        assert_eq!(sleep.beweeg(Vec2::new(102.0, 103.0)), None);
        assert_eq!(sleep.beweeg(Vec2::new(101.0, 105.0)), None);
        assert!(!sleep.actief);
    }

    #[test]
    fn slepen_begint_na_de_drempel_en_volgt_de_vinger() {
        let mut sleep = Sleep::new(Vec2::new(100.0, 300.0));
        assert_eq!(sleep.beweeg(Vec2::new(100.0, 295.0)), None);
        // Over de drempel: alleen de stap van dit frame, geen sprong.
        assert_eq!(sleep.beweeg(Vec2::new(100.0, 290.0)), Some(5.0));
        assert!(sleep.actief);
        // Vinger omhoog: de lijst schuift verder naar beneden in de inhoud.
        assert_eq!(sleep.beweeg(Vec2::new(100.0, 270.0)), Some(20.0));
        // Terug omlaag.
        assert_eq!(sleep.beweeg(Vec2::new(100.0, 280.0)), Some(-10.0));
    }
}
