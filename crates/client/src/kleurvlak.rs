//! Kleurvlak (design 2.4, M14): the coloured tiles of the field and a
//! scoreboard above the chat bar with the time, the scores and a start
//! button. Shown only in the Kleurvlak plek. Online only.

use std::collections::HashMap;

use bevy::prelude::*;
use pixelplein_protocol::kleurvlak::{MIN_PLAYERS, REWARD, team_name};
use pixelplein_protocol::{
    AvatarId, ClientMsg, KleurvlakPhase, KleurvlakState, ServerMsg, TilePos,
};

use crate::iso::{layer, tile_translation};
use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::render::diamond;
use crate::room::{self, CurrentRoom, TICK_SECONDS};
use crate::shape::ShapeBuilder;
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// The game as the server last told it.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct KleurvlakView {
    /// `None` outside the Kleurvlak plek.
    pub state: Option<KleurvlakState>,
    pub tiles: HashMap<TilePos, u8>,
}

impl KleurvlakView {
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            // Every plek starts without a game; Kleurvlak sends one next.
            ServerMsg::RoomSnapshot { .. } | ServerMsg::Welcome { .. } => *self = Self::default(),
            ServerMsg::Kleurvlak { game } => {
                if matches!(
                    game.phase,
                    KleurvlakPhase::Waiting | KleurvlakPhase::Countdown
                ) {
                    self.tiles.clear();
                }
                self.state = Some(game.clone());
            }
            ServerMsg::TilesColoured { tiles } => {
                for tile in tiles {
                    self.tiles.insert(tile.pos, tile.team);
                }
            }
            _ => {}
        }
    }

    /// The lines of the scoreboard for the player with avatar `me`.
    pub fn lines(&self, me: Option<AvatarId>) -> (String, String) {
        let Some(state) = &self.state else {
            return (String::new(), String::new());
        };
        let seconds = (f32::from(state.ticks_left) * TICK_SECONDS).ceil() as u32;
        let scores = state
            .teams
            .iter()
            .map(|t| format!("{} {}", team_name(t.team), t.score))
            .collect::<Vec<_>>()
            .join("  |  ");
        let mine = me
            .and_then(|me| state.team_of(me))
            .map(|t| tekst!(JijBent, team = team_name(t)));
        match state.phase {
            KleurvlakPhase::Waiting => (
                Tekst::KleurvlakKleurTeamZoveel.tekst().to_owned(),
                tekst!(MeerSpelersSpelBeginnen, MIN_PLAYERS),
            ),
            KleurvlakPhase::Countdown => (
                tekst!(SpelBegintOver, seconds),
                Tekst::StapTegelsZeTeamkleur.tekst().to_owned(),
            ),
            KleurvlakPhase::Playing => (
                tekst!(
                    Nog,
                    tijd = format!("{}:{:02}", seconds / 60, seconds % 60),
                    scores
                ),
                mine.unwrap_or_else(|| Tekst::KijktMeeDoeVolgende.tekst().to_owned()),
            ),
            KleurvlakPhase::Result => {
                let winners: Vec<&str> = state.winners.iter().map(|&t| team_name(t)).collect();
                let headline = match winners.as_slice() {
                    [one] => tekst!(Wint, one, scores),
                    many => tekst!(
                        GelijkspelTussen,
                        teams = many.join(&format!(" {} ", Tekst::En)),
                        scores
                    ),
                };
                let won = me
                    .and_then(|me| state.team_of(me))
                    .is_some_and(|t| state.winners.contains(&t));
                let second = if won {
                    tekst!(GewonnenAccountKrijgKnopen, REWARD)
                } else {
                    Tekst::ZoMeteenNieuwSpel.tekst().to_owned()
                };
                (headline, second)
            }
        }
    }
}

/// The start button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartButton;

#[derive(Component)]
struct Board;

#[derive(Component)]
struct Headline;

#[derive(Component)]
struct Subline;

/// A coloured tile on the floor.
#[derive(Component)]
struct ColourTile;

const BUTTON: Color = Color::srgb(0.96, 0.55, 0.22);
const BUTTON_HOVER: Color = Color::srgb(0.98, 0.65, 0.35);

/// Kleurvlak's field colours and scoreboard. Online only.
pub struct KleurvlakPlugin;

impl Plugin for KleurvlakPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<KleurvlakView>()
            .add_systems(Startup, spawn_board)
            .add_systems(
                Update,
                (receive, press_start)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_board, colour_button, draw_tiles).in_set(room::RoomSystems::Views),
            );
    }
}

fn spawn_board(mut commands: Commands) {
    commands
        .spawn((
            // On a phone the bottom is full: under the buttons at the top.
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
                    BackgroundColor(palette::PANEL),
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
                        BackgroundColor(BUTTON),
                        children![(
                            Text::new(Tekst::StartSpel.tekst()),
                            TextFont::from_font_size(14.0),
                            TextColor(palette::PANEL_TEXT),
                        )],
                    ));
                });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut view: ResMut<KleurvlakView>) {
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
            outgoing.write(Outgoing(ClientMsg::KleurvlakStart));
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_board(
    view: Res<KleurvlakView>,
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
        .is_some_and(|s| s.phase == KleurvlakPhase::Waiting);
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

fn colour_button(
    pointer: Res<PointerOnUi>,
    mut buttons: Query<(Entity, &mut BackgroundColor), With<StartButton>>,
) {
    for (entity, mut background) in &mut buttons {
        let colour = if pointer.button == Some(entity) {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        if background.0 != colour {
            background.0 = colour;
        }
    }
}

/// A coloured top face for a tile of team `team`.
pub fn coloured_tile_mesh(team: u8) -> ShapeBuilder {
    let colour = palette::TEAM_COLOURS
        .get(usize::from(team))
        .copied()
        .unwrap_or(palette::ACCENT);
    let mut shape = ShapeBuilder::new();
    shape.polygon(&diamond(0.86), colour);
    shape
}

/// Draws the coloured tiles again whenever they change.
#[allow(clippy::type_complexity)]
fn draw_tiles(
    mut commands: Commands,
    view: Res<KleurvlakView>,
    current: Res<CurrentRoom>,
    drawn: Query<Entity, With<ColourTile>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut handles: Local<Option<(Vec<Handle<Mesh>>, Handle<ColorMaterial>)>>,
) {
    if !view.is_changed() && !current.is_changed() {
        return;
    }
    for entity in &drawn {
        commands.entity(entity).despawn();
    }
    let Some(layout) = &current.layout else {
        return;
    };
    let (team_meshes, white) = handles.get_or_insert_with(|| {
        (
            (0..palette::TEAM_COLOURS.len())
                .map(|t| meshes.add(coloured_tile_mesh(u8::try_from(t).unwrap_or(0)).build()))
                .collect(),
            materials.add(ColorMaterial::from(Color::WHITE)),
        )
    });
    for (&pos, &team) in &view.tiles {
        let (Some(z), Some(mesh)) = (layout.height(pos), team_meshes.get(usize::from(team))) else {
            continue;
        };
        commands.spawn((
            ColourTile,
            Mesh2d(mesh.clone()),
            MeshMaterial2d(white.clone()),
            Transform::from_translation(tile_translation(pos, z, layer::COLOURED)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{ColouredTile, KleurvlakTeam};

    fn playing() -> KleurvlakState {
        KleurvlakState {
            phase: KleurvlakPhase::Playing,
            ticks_left: 150,
            teams: vec![
                KleurvlakTeam {
                    team: 0,
                    score: 12,
                    players: vec![AvatarId(1)],
                },
                KleurvlakTeam {
                    team: 1,
                    score: 7,
                    players: vec![AvatarId(2)],
                },
            ],
            winners: Vec::new(),
        }
    }

    #[test]
    fn the_board_tells_time_scores_and_your_team() {
        let mut view = KleurvlakView::default();
        assert_eq!(view.lines(None).0, "");
        view.receive(&ServerMsg::Kleurvlak { game: playing() });
        let (headline, subline) = view.lines(Some(AvatarId(2)));
        assert_eq!(headline, "Nog 1:15  |  Oranje 12  |  Blauw 7");
        assert_eq!(subline, "Jij bent Blauw.");
        let mut over = playing();
        over.phase = KleurvlakPhase::Result;
        over.winners = vec![0];
        view.receive(&ServerMsg::Kleurvlak { game: over });
        assert!(view.lines(Some(AvatarId(1))).0.starts_with("Oranje wint!"));
        assert!(view.lines(Some(AvatarId(1))).1.starts_with("Gewonnen!"));
    }

    #[test]
    fn tiles_clear_for_a_new_game_and_in_another_plek() {
        let mut view = KleurvlakView::default();
        view.receive(&ServerMsg::Kleurvlak { game: playing() });
        view.receive(&ServerMsg::TilesColoured {
            tiles: vec![ColouredTile {
                pos: TilePos::new(2, 3),
                team: 1,
            }],
        });
        assert_eq!(view.tiles.get(&TilePos::new(2, 3)), Some(&1));
        view.receive(&ServerMsg::Kleurvlak {
            game: KleurvlakState {
                phase: KleurvlakPhase::Countdown,
                ticks_left: 4,
                ..KleurvlakState::default()
            },
        });
        assert!(view.tiles.is_empty());
        view.receive(&ServerMsg::RoomSnapshot {
            room: pixelplein_protocol::RoomInfo::default(),
            layout: String::new(),
            avatars: Vec::new(),
            items: Vec::new(),
        });
        assert!(view.state.is_none());
    }
}
