//! Vensters verslepen aan hun titelbalk, zoals in de kit staat.
//!
//! Wie de linkerknop (of een vinger) indrukt op een [`DragBar`] en niet op
//! een knop daarin, sleept het venster eromheen mee: de eerste voorouder
//! met [`Look::Panel`]. Het venster schuift met een [`UiTransform`], dus de
//! plek uit de layout blijft gelijk en alles erin (knoppen, velden) schuift
//! gewoon mee. Het venster blijft binnen het scherm, ook als het scherm
//! kleiner wordt, en onthoudt waar het stond zolang het spel open is (ook
//! als het dicht en weer open gaat). Op een compact scherm (telefoon) staan
//! de vensters vast op hun eigen plek.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use crate::uikit::Look;

/// Een titelbalk waaraan je het venster eromheen versleept.
#[derive(Component, Default, Debug, Clone, Copy)]
pub struct DragBar;

/// Hoe ver een venster versleept is, in fysieke pixels.
#[derive(Component, Default, Debug, Clone, Copy, PartialEq)]
pub struct Versleept(pub Vec2);

/// Het venster dat nu gesleept wordt.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct Slepen {
    pub venster: Option<Entity>,
    /// Waar de aanwijzer was toen het slepen begon.
    pub start: Vec2,
    /// Hoe ver het venster toen al versleept was.
    pub van: Vec2,
}

pub struct SlepenPlugin;

impl Plugin for SlepenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Slepen>()
            .add_systems(Update, (begin_en_sleep, binnen_scherm).chain());
    }
}

/// Het venster waar `bar` bij hoort: de eerste voorouder die een
/// [`Look::Panel`] is.
fn venster_van(bar: Entity, parents: &Query<&ChildOf>, looks: &Query<&Look>) -> Option<Entity> {
    parents
        .iter_ancestors(bar)
        .find(|e| matches!(looks.get(*e), Ok(Look::Panel)))
}

#[allow(clippy::too_many_arguments)]
fn begin_en_sleep(
    mut commands: Commands,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touch: Option<Res<crate::touch::TouchPointer>>,
    pointer: Option<Res<crate::ui_hit::PointerOnUi>>,
    compact: Option<Res<crate::mobiel::Compact>>,
    bars: Query<
        (
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
        ),
        With<DragBar>,
    >,
    parents: Query<&ChildOf>,
    looks: Query<&Look>,
    mut moved: Query<&mut Versleept>,
    mut state: ResMut<Slepen>,
) {
    let Some(buttons) = buttons else {
        return;
    };
    if compact.is_some_and(|c| c.0) {
        state.venster = None;
        return;
    }
    let cursor = windows
        .single()
        .ok()
        .and_then(|w| crate::touch::physical_pointer(w, touch.as_deref()));
    let Some(cursor) = cursor else {
        return;
    };
    if buttons.just_pressed(MouseButton::Left) {
        state.venster = None;
        // Op een knop in de balk (het kruisje): klikken, niet slepen.
        if pointer.is_some_and(|p| p.button.is_some()) {
            return;
        }
        let hit = bars.iter().find(|(_, node, transform, visible)| {
            visible.get() && node.size() != Vec2::ZERO && node.contains_point(**transform, cursor)
        });
        if let Some((bar, ..)) = hit
            && let Some(venster) = venster_van(bar, &parents, &looks)
        {
            let van = moved.get(venster).map(|m| m.0).unwrap_or_default();
            if moved.get(venster).is_err() {
                commands.entity(venster).insert(Versleept::default());
            }
            *state = Slepen {
                venster: Some(venster),
                start: cursor,
                van,
            };
        }
        return;
    }
    if !buttons.pressed(MouseButton::Left) {
        state.venster = None;
        return;
    }
    if let Some(venster) = state.venster
        && let Ok(mut m) = moved.get_mut(venster)
    {
        let nieuw = state.van + (cursor - state.start);
        if m.0 != nieuw {
            m.0 = nieuw;
        }
    }
}

/// Houdt elk versleept venster binnen het scherm en zet de verschuiving
/// in zijn [`UiTransform`]. Op een compact scherm gaat alles terug.
fn binnen_scherm(
    windows: Query<&Window, With<PrimaryWindow>>,
    compact: Option<Res<crate::mobiel::Compact>>,
    mut vensters: Query<(
        &mut Versleept,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&mut UiTransform>,
        Entity,
    )>,
    mut commands: Commands,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let scherm = window.physical_size().as_vec2();
    let compact = compact.is_some_and(|c| c.0);
    for (mut m, node, transform, ui, entity) in &mut vensters {
        let size = node.size();
        let inv = node.inverse_scale_factor();
        // Wat er nu in de transform staat, in fysieke pixels.
        let toegepast = match &ui {
            Some(t) => match (t.translation.x, t.translation.y) {
                (Val::Px(x), Val::Px(y)) if inv > 0.0 => Vec2::new(x, y) / inv,
                _ => Vec2::ZERO,
            },
            None => Vec2::ZERO,
        };
        let mut doel = if compact { Vec2::ZERO } else { m.0 };
        // Een verborgen venster heeft geen maat: dan niets nakijken.
        if size != Vec2::ZERO && !compact {
            let midden = transform.translation - toegepast;
            let half = size / 2.0;
            for i in 0..2 {
                let laag = half[i] - midden[i];
                let hoog = scherm[i] - half[i] - midden[i];
                // Past het venster niet, dan blijft de linker- of bovenkant
                // in beeld.
                doel[i] = if laag > hoog {
                    laag
                } else {
                    doel[i].clamp(laag, hoog)
                };
            }
        }
        if m.0 != doel {
            m.0 = doel;
        }
        if inv <= 0.0 {
            continue;
        }
        let logisch = doel * inv;
        let translation = Val2::px(logisch.x, logisch.y);
        match ui {
            Some(mut t) => {
                if t.translation != translation {
                    t.translation = translation;
                }
            }
            None => {
                commands
                    .entity(entity)
                    .insert(UiTransform::from_translation(translation));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn venster_is_de_eerste_panel_erboven() {
        let mut world = World::new();
        let panel = world.spawn(Look::Panel).id();
        let part = world.spawn((ChildOf(panel), Look::Section)).id();
        let bar = world.spawn((ChildOf(part), DragBar)).id();
        let mut state: bevy::ecs::system::SystemState<(Query<&ChildOf>, Query<&Look>)> =
            bevy::ecs::system::SystemState::new(&mut world);
        let Ok((parents, looks)) = state.get(&world) else {
            panic!("geen query");
        };
        assert_eq!(venster_van(bar, &parents, &looks), Some(panel));
    }
}
