//! The status bar at the top of the screen: only the plek and how many are
//! there, or, without a plek, how the connection is. Tips and what just
//! happened are meldingen ([`crate::melding`]), never in this bar. Next to it, for an account, how many Knopen you
//! have; for a few seconds after a change it also shows what came in or
//! went out ("+5", "-10").

use bevy::prelude::*;

use crate::avatar::AvatarView;
use crate::room::{self, CurrentRoom, MyKnopen, StatusLine};
use crate::uikit::{self, Look, PixelIcon};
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

#[derive(Component)]
struct StatusPill;

/// The row at the top with the status line and the Knopen. It grows when
/// its line wraps, and what sits under it moves along (see
/// [`crate::geluid`]).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StatusRow;

/// Je Knopen in de statusbalk. Online opent een klik Wat je verdiende:
/// [`crate::verdiensten`] maakt er zijn knop van.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct KnopenPill;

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

/// What the status bar says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statusbalk {
    /// In a plek: its name and how many are there.
    Plek { naam: String, aanwezig: String },
    /// No plek (yet): how the connection is.
    Verbinding(String),
    /// Nothing to say.
    Leeg,
}

/// What the status bar says, from the connection's line, the plek's name
/// and the number of avatars. A problem with the connection goes first:
/// the plek on screen is then no longer live.
pub fn statusbalk(verbinding: &str, plek: &str, present: usize) -> Statusbalk {
    if !verbinding.is_empty() {
        return Statusbalk::Verbinding(verbinding.to_owned());
    }
    if plek.is_empty() {
        return Statusbalk::Leeg;
    }
    Statusbalk::Plek {
        naam: plek.to_owned(),
        aanwezig: match present {
            1 => Tekst::EenAanwezig.tekst().to_owned(),
            n => tekst!(Aanwezig, n),
        },
    }
}

/// A part of the status bar that only shows in a plek.
#[derive(Component)]
struct InPlek;

#[derive(Component)]
struct AanwezigText;

/// The plek's name in the status bar. Online it opens the Plattegrond:
/// [`crate::plekken`] makes it its button.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PlekDeel;

/// How many are there, in the status bar. Online it opens Mensen:
/// [`crate::moderatie`] makes it its button.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct MensenDeel;

/// A part of the status bar.
fn deel() -> Node {
    Node {
        height: Val::Px(26.0),
        padding: UiRect::axes(Val::Px(10.0), Val::ZERO),
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn pill() -> Node {
    Node {
        height: Val::Px(36.0),
        padding: UiRect::axes(Val::Px(14.0), Val::ZERO),
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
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
            row.spawn((
                StatusPill,
                Look::Pill,
                Node {
                    padding: UiRect::axes(Val::Px(3.0), Val::Px(2.0)),
                    ..pill()
                },
            ))
            .with_children(|panel| {
                // The plek: a click opens the Plattegrond (see
                // [`crate::plekken`]).
                panel
                    .spawn((PlekDeel, Look::PillDeel, deel()))
                    .with_children(|deel| {
                        deel.spawn((InPlek, uikit::icon_node(PixelIcon::Kaart, 2.0)));
                        deel.spawn((StatusText, uikit::bold("", 14.0, uikit::INK)));
                    });
                panel.spawn((
                    InPlek,
                    Node {
                        width: Val::Px(3.0),
                        height: Val::Px(18.0),
                        margin: UiRect::horizontal(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.898, 0.863, 0.796)),
                ));
                // Who is there: a click opens Mensen (see
                // [`crate::moderatie`]).
                panel
                    .spawn((InPlek, MensenDeel, Look::PillDeel, deel()))
                    .with_children(|deel| {
                        deel.spawn(uikit::icon_node(PixelIcon::Mensen, 2.0));
                        deel.spawn((AanwezigText, uikit::bold("", 14.0, uikit::INK)));
                    });
            });
            row.spawn((
                KnopenPill,
                Look::Saldo,
                Node {
                    display: Display::None,
                    padding: UiRect::new(Val::Px(6.0), Val::Px(14.0), Val::ZERO, Val::ZERO),
                    ..pill()
                },
            ))
            .with_children(|panel| {
                panel.spawn(uikit::icon_node(PixelIcon::Knoop, 2.0));
                panel.spawn((KnopenText, uikit::bold("", 14.0, uikit::INK)));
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

#[allow(clippy::type_complexity)]
fn show_status(
    status: Res<StatusLine>,
    current: Res<CurrentRoom>,
    avatars: Query<(), With<AvatarView>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<StatusText>>,
        Query<&mut Text, With<AanwezigText>>,
    )>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<InPlek>>,
        Query<&mut Node, With<StatusPill>>,
    )>,
) {
    let balk = statusbalk(&status.0, &current.name, avatars.iter().count());
    let (line, count) = match &balk {
        Statusbalk::Plek { naam, aanwezig } => (naam.as_str(), aanwezig.as_str()),
        Statusbalk::Verbinding(text) => (text.as_str(), ""),
        Statusbalk::Leeg => ("", ""),
    };
    for mut text in &mut texts.p0() {
        if text.0 != line {
            text.0 = line.to_owned();
        }
    }
    for mut text in &mut texts.p1() {
        if text.0 != count {
            text.0 = count.to_owned();
        }
    }
    let shown = |on: bool| if on { Display::Flex } else { Display::None };
    let in_plek = shown(matches!(balk, Statusbalk::Plek { .. }));
    for mut node in &mut nodes.p0() {
        if node.display != in_plek {
            node.display = in_plek;
        }
    }
    let any = shown(balk != Statusbalk::Leeg);
    for mut node in &mut nodes.p1() {
        if node.display != any {
            node.display = any;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_only_says_where_you_are() {
        assert_eq!(
            statusbalk("Verbinden...", "", 0),
            Statusbalk::Verbinding("Verbinden...".to_owned())
        );
        assert_eq!(
            statusbalk("", "Het Plein", 3),
            Statusbalk::Plek {
                naam: "Het Plein".to_owned(),
                aanwezig: "3 aanwezig".to_owned()
            }
        );
        assert_eq!(
            statusbalk("", "Proefplek", 1),
            Statusbalk::Plek {
                naam: "Proefplek".to_owned(),
                aanwezig: "1 aanwezig".to_owned()
            }
        );
        // The connection is gone: the plek on screen is not live.
        assert_eq!(
            statusbalk("Geen verbinding.", "Het Plein", 3),
            Statusbalk::Verbinding("Geen verbinding.".to_owned())
        );
        assert_eq!(statusbalk("", "", 0), Statusbalk::Leeg);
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
