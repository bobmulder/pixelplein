//! The status line at the top of the screen: the connection, the plek and
//! how many are there. Next to it, for an account, how many Knopen you
//! have; for a few seconds after a change it also shows what came in or
//! went out ("+5", "-10").

use bevy::prelude::*;

use crate::avatar::AvatarView;
use crate::palette;
use crate::room::{self, CurrentRoom, MyKnopen, StatusLine};
use pixelplein_tekst::{Tekst, tekst};

/// Shows [`StatusLine`] with the plek's name and the number of avatars.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.init_resource::<KnopenChange>()
            .add_systems(Startup, spawn_status)
            .add_systems(Update, (show_status, track_knopen, show_knopen).chain());
    }
}

#[derive(Component)]
struct StatusText;

/// The row at the top with the status line and the Knopen. It grows when
/// its line wraps, and what sits under it moves along (see
/// [`crate::geluid`]).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StatusRow;

#[derive(Component)]
struct KnopenPill;

#[derive(Component)]
struct KnopenText;

/// Seconds a change of the balance stays in view.
const CHANGE_SECONDS: f32 = 4.0;

/// The last balance seen and its latest change, for the "+5" next to it.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
struct KnopenChange {
    last: Option<u32>,
    delta: i64,
    /// Time (in seconds since start) until which the change shows.
    until: f32,
}

/// The text of the Knopen pill: the balance, and a recent change if any.
pub fn knopen_text(knopen: u32, delta: i64) -> String {
    let balance = if knopen == 1 {
        Tekst::EenKnoop.tekst().to_owned()
    } else {
        tekst!(SaldoKnopen, knopen)
    };
    match delta {
        0 => balance,
        d if d > 0 => format!("{balance}  +{d}"),
        d => format!("{balance}  {d}"),
    }
}

/// The text of the status line.
pub fn status_text(status: &str, room: &str, present: usize) -> String {
    let mut parts = Vec::new();
    if !status.is_empty() {
        parts.push(status.to_owned());
    }
    if !room.is_empty() {
        parts.push(room.to_owned());
        parts.push(match present {
            1 => Tekst::EenAanwezig.tekst().to_owned(),
            n => tekst!(Aanwezig, n),
        });
    }
    parts.join("  |  ")
}

fn pill() -> Node {
    Node {
        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
        border_radius: BorderRadius::all(Val::Px(12.0)),
        ..default()
    }
}

fn spawn_status(mut commands: Commands) {
    commands
        .spawn((
            StatusRow,
            // On a phone: at the bottom, above the chat bar.
            crate::mobiel::Verschuif::bottom(crate::mobiel::STATUS_BOTTOM_COMPACT),
            // Under the panels, which on a phone can reach this far down,
            // and out of sight when one does.
            GlobalZIndex(-1),
            crate::mobiel::StepsAside,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Px(12.0),
                // On a phone the line wraps instead of running off screen.
                max_width: Val::Percent(94.0),
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(6.0),
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((pill(), BackgroundColor(palette::PANEL)))
                .with_children(|panel| {
                    panel.spawn((
                        StatusText,
                        Text::new(""),
                        TextFont::from_font_size(14.0),
                        TextColor(palette::PANEL_TEXT),
                    ));
                });
            row.spawn((
                KnopenPill,
                Node {
                    display: Display::None,
                    ..pill()
                },
                BackgroundColor(palette::GOLD),
            ))
            .with_children(|panel| {
                panel.spawn((
                    KnopenText,
                    Text::new(""),
                    TextFont::from_font_size(14.0),
                    TextColor(palette::INK),
                ));
            });
        });
}

fn track_knopen(knopen: Res<MyKnopen>, time: Res<Time>, mut change: ResMut<KnopenChange>) {
    if !knopen.is_changed() || knopen.0 == change.last {
        return;
    }
    match (change.last, knopen.0) {
        (Some(before), Some(now)) => {
            change.delta = i64::from(now) - i64::from(before);
            change.until = time.elapsed_secs() + CHANGE_SECONDS;
        }
        _ => change.delta = 0,
    }
    change.last = knopen.0;
}

fn show_knopen(
    knopen: Res<MyKnopen>,
    time: Res<Time>,
    change: Res<KnopenChange>,
    mut pills: Query<&mut Node, With<KnopenPill>>,
    mut texts: Query<&mut Text, With<KnopenText>>,
) {
    for mut node in &mut pills {
        let display = if knopen.0.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some(k) = knopen.0 else {
        return;
    };
    let delta = if time.elapsed_secs() < change.until {
        change.delta
    } else {
        0
    };
    let line = knopen_text(k, delta);
    for mut text in &mut texts {
        if text.0 != line {
            text.0.clone_from(&line);
        }
    }
}

fn show_status(
    status: Res<StatusLine>,
    current: Res<CurrentRoom>,
    avatars: Query<(), With<AvatarView>>,
    mut texts: Query<&mut Text, With<StatusText>>,
) {
    let line = status_text(&status.0, &current.name, avatars.iter().count());
    for mut text in &mut texts {
        if text.0 != line {
            text.0.clone_from(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_reads_well() {
        assert_eq!(status_text("Verbinden...", "", 0), "Verbinden...");
        assert_eq!(
            status_text("Je bent binnen als Mira", "Het Plein", 3),
            "Je bent binnen als Mira  |  Het Plein  |  3 aanwezig"
        );
        assert_eq!(status_text("", "Proefplek", 1), "Proefplek  |  1 aanwezig");
    }

    #[test]
    fn knopen_pill_shows_the_balance_and_its_change() {
        assert_eq!(knopen_text(200, 0), "200 Knopen");
        assert_eq!(knopen_text(1, 0), "1 Knoop");
        assert_eq!(knopen_text(205, 5), "205 Knopen  +5");
        assert_eq!(knopen_text(190, -10), "190 Knopen  -10");
    }

    #[test]
    fn a_purchase_shows_what_it_cost() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<MyKnopen>()
            .init_resource::<KnopenChange>()
            .add_systems(Update, track_knopen);
        app.world_mut().resource_mut::<MyKnopen>().0 = Some(200);
        app.update();
        assert_eq!(
            app.world().resource::<KnopenChange>().delta,
            0,
            "the first balance"
        );
        app.world_mut().resource_mut::<MyKnopen>().0 = Some(190);
        app.update();
        let change = app.world().resource::<KnopenChange>();
        assert_eq!((change.last, change.delta), (Some(190), -10));
    }
}
