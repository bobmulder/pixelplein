//! Stoelendans: een bord boven de chatbalk met de ronde, de aftelling,
//! wie er afviel en een startknop. Alleen in de plek van Stoelendans; de
//! muziek komt uit de jukebox en de stoelen zijn gewoon spul. Alleen
//! online.

use std::collections::HashMap;

use bevy::prelude::*;
use pixelplein_protocol::stoelendans::{MIN_PLAYERS, REWARD};
use pixelplein_protocol::{AvatarId, ClientMsg, ServerMsg, StoelendansPhase, StoelendansState};

use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::room::{self, CurrentRoom, TICK_SECONDS};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Het spel zoals de server het laatst vertelde.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct StoelendansView {
    /// `None` buiten de plek van Stoelendans.
    pub state: Option<StoelendansState>,
    /// De namen van wie er in de plek is, voor wie er afvalt of wint.
    pub names: HashMap<AvatarId, String>,
}

impl StoelendansView {
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            // Elke plek begint zonder spel; Stoelendans stuurt er zo een.
            ServerMsg::RoomSnapshot { avatars, .. } => {
                *self = Self::default();
                self.names = avatars.iter().map(|a| (a.id, a.name.clone())).collect();
            }
            ServerMsg::Welcome { .. } => *self = Self::default(),
            ServerMsg::AvatarJoined { avatar } => {
                self.names.insert(avatar.id, avatar.name.clone());
            }
            ServerMsg::Stoelendans { game } => self.state = Some(game.clone()),
            _ => {}
        }
    }

    fn name(&self, avatar: AvatarId) -> &str {
        self.names.get(&avatar).map_or("?", String::as_str)
    }

    /// De regels van het bord voor de speler met avatar `me`.
    pub fn lines(&self, me: Option<AvatarId>) -> (String, String) {
        let Some(state) = &self.state else {
            return (String::new(), String::new());
        };
        let seconds = (f32::from(state.ticks_left) * TICK_SECONDS).ceil() as u32;
        let plays = me.is_some_and(|me| state.plays(me));
        let round = state.round;
        let players = state.players.len();
        match state.phase {
            StoelendansPhase::Waiting => (
                Tekst::StoelendansUitleg.tekst().to_owned(),
                tekst!(MeerSpelersSpelBeginnen, MIN_PLAYERS),
            ),
            StoelendansPhase::Countdown => (
                tekst!(SpelBegintOver, seconds),
                Tekst::StoelendansLoopRond.tekst().to_owned(),
            ),
            StoelendansPhase::Music => (
                tekst!(StoelendansMuziek, round, players),
                if plays {
                    Tekst::StoelendansLoopTot.tekst().to_owned()
                } else {
                    Tekst::StoelendansKijktMee.tekst().to_owned()
                },
            ),
            StoelendansPhase::Search => (
                tekst!(StoelendansZoek, seconds),
                tekst!(StoelendansStoelen, chairs = state.chairs, players),
            ),
            StoelendansPhase::RoundOver => {
                let names: Vec<&str> = state.out.iter().map(|&a| self.name(a)).collect();
                let headline = match names.as_slice() {
                    [] => tekst!(StoelendansNiemandAf, round),
                    [one] => tekst!(StoelendansValtAf, round, names = *one),
                    [rest @ .., last] => tekst!(
                        StoelendansVallenAf,
                        round,
                        names = format!("{} {} {last}", rest.join(", "), Tekst::En)
                    ),
                };
                let out = me.is_some_and(|me| state.out.contains(&me));
                let second = if out {
                    Tekst::StoelendansJijBentAf.tekst().to_owned()
                } else if plays {
                    Tekst::StoelendansJeZit.tekst().to_owned()
                } else {
                    Tekst::StoelendansKijktMee.tekst().to_owned()
                };
                (headline, second)
            }
            StoelendansPhase::Result => {
                let headline = match state.winner {
                    Some(winner) => tekst!(StoelendansWint, name = self.name(winner)),
                    None => Tekst::StoelendansGeenWinnaar.tekst().to_owned(),
                };
                let second = if me.is_some() && state.winner == me {
                    tekst!(GewonnenAccountKrijgKnopen, REWARD)
                } else {
                    Tekst::ZoMeteenNieuwSpel.tekst().to_owned()
                };
                (headline, second)
            }
        }
    }
}

/// De startknop.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartButton;

#[derive(Component)]
struct Board;

#[derive(Component)]
struct Headline;

#[derive(Component)]
struct Subline;

/// Het bord van Stoelendans. Alleen online.
pub struct StoelendansPlugin;

impl Plugin for StoelendansPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<StoelendansView>()
            .add_systems(Startup, spawn_board)
            .add_systems(
                Update,
                (receive, press_start)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(Update, show_board.in_set(room::RoomSystems::Views));
    }
}

fn spawn_board(mut commands: Commands) {
    commands
        .spawn((
            // Op een telefoon is de onderkant vol: onder de knoppen bovenin.
            crate::mobiel::Verschuif::top(84.0),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(66.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|centre| {
            centre
                .spawn((
                    Board,
                    Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(6.0),
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                        max_width: Val::Px(560.0),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    crate::uikit::Look::Panel,
                ))
                .with_children(|board| {
                    board.spawn((
                        Headline,
                        Text::new(""),
                        TextFont::from_font_size(15.0),
                        TextColor(palette::PANEL_TEXT),
                    ));
                    board.spawn((
                        Subline,
                        Text::new(""),
                        TextFont::from_font_size(13.0),
                        TextColor(palette::PANEL_HINT),
                    ));
                    board.spawn((
                        ClickButton,
                        StartButton,
                        Node {
                            width: Val::Px(120.0),
                            height: Val::Px(28.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(Val::Px(8.0)),
                            ..default()
                        },
                        crate::uikit::Look::Primary,
                        children![(
                            Text::new(Tekst::StartSpel.tekst()),
                            TextFont::from_font_size(14.0),
                            TextColor(palette::PANEL_TEXT),
                        )],
                    ));
                });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut view: ResMut<StoelendansView>) {
    for Incoming(msg) in incoming.read() {
        view.receive(msg);
    }
}

fn press_start(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<(), With<StartButton>>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if buttons.get(*entity).is_ok() {
            outgoing.write(Outgoing(ClientMsg::StoelendansStart));
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_board(
    view: Res<StoelendansView>,
    current: Res<CurrentRoom>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<Board>>,
        Query<&mut Node, With<StartButton>>,
    )>,
    mut texts: ParamSet<(
        Query<&mut Text, With<Headline>>,
        Query<&mut Text, With<Subline>>,
    )>,
) {
    if !view.is_changed() && !current.is_changed() {
        return;
    }
    let shown = view.state.is_some();
    for mut node in &mut nodes.p0() {
        node.display = if shown { Display::Flex } else { Display::None };
    }
    let waiting = view
        .state
        .as_ref()
        .is_some_and(|s| s.phase == StoelendansPhase::Waiting);
    for mut node in &mut nodes.p1() {
        node.display = if waiting {
            Display::Flex
        } else {
            Display::None
        };
    }
    let (headline, subline) = view.lines(current.own.map(AvatarId));
    for mut text in &mut texts.p0() {
        text.0.clone_from(&headline);
    }
    for mut text in &mut texts.p1() {
        text.0.clone_from(&subline);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(view: &mut StoelendansView) {
        view.names.insert(AvatarId(1), "Anna".to_owned());
        view.names.insert(AvatarId(2), "Bram".to_owned());
        view.names.insert(AvatarId(3), "Cleo".to_owned());
    }

    #[test]
    fn the_board_tells_the_round_and_who_is_out() {
        let mut view = StoelendansView::default();
        assert_eq!(view.lines(None).0, "");
        named(&mut view);
        view.receive(&ServerMsg::Stoelendans {
            game: StoelendansState {
                phase: StoelendansPhase::Music,
                round: 1,
                players: vec![AvatarId(1), AvatarId(2), AvatarId(3)],
                ..StoelendansState::default()
            },
        });
        let (headline, subline) = view.lines(Some(AvatarId(2)));
        assert_eq!(headline, "Ronde 1: de muziek speelt!  |  nog 3 spelers");
        assert_eq!(subline, "Loop rond tot de muziek stopt...");
        assert_eq!(
            view.lines(Some(AvatarId(9))).1,
            "Je kijkt mee vanaf de tribune."
        );

        view.receive(&ServerMsg::Stoelendans {
            game: StoelendansState {
                phase: StoelendansPhase::RoundOver,
                ticks_left: 4,
                round: 1,
                chairs: 1,
                players: vec![AvatarId(1)],
                out: vec![AvatarId(2), AvatarId(3)],
                winner: None,
            },
        });
        let (headline, subline) = view.lines(Some(AvatarId(3)));
        assert_eq!(headline, "Ronde 1: Bram en Cleo vallen af.");
        assert_eq!(subline, "Je bent af. Kijk mee vanaf de tribune.");
        assert_eq!(
            view.lines(Some(AvatarId(1))).1,
            "Je zit! Door naar de volgende ronde."
        );

        view.receive(&ServerMsg::Stoelendans {
            game: StoelendansState {
                phase: StoelendansPhase::Result,
                winner: Some(AvatarId(1)),
                ..StoelendansState::default()
            },
        });
        assert_eq!(view.lines(None).0, "Anna wint de stoelendans!");
        assert!(view.lines(Some(AvatarId(1))).1.starts_with("Gewonnen!"));
    }

    #[test]
    fn another_plek_has_no_board() {
        let mut view = StoelendansView::default();
        view.receive(&ServerMsg::Stoelendans {
            game: StoelendansState::default(),
        });
        assert!(view.state.is_some());
        view.receive(&ServerMsg::RoomSnapshot {
            room: pixelplein_protocol::RoomInfo::default(),
            layout: String::new(),
            avatars: Vec::new(),
            items: Vec::new(),
        });
        assert!(view.state.is_none());
    }
}
