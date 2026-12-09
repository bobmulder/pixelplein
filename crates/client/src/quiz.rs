//! De Quiz: drie gekleurde vakken op de vloer en een bord boven de
//! chatbalk met de vraag, de antwoorden per kleur, de aftelling en de
//! punten. Alleen in de plek van de Quiz. Alleen online.

use std::collections::HashMap;

use bevy::prelude::*;
use pixelplein_protocol::kleurvlak::team_name;
use pixelplein_protocol::quiz::{ANSWERS, MIN_PLAYERS, REWARD, vak_tiles};
use pixelplein_protocol::{AvatarId, ClientMsg, QuizPhase, QuizState, ServerMsg};

use crate::iso::{layer, tile_translation};
use crate::kleurvlak::coloured_tile_mesh;
use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::room::{self, CurrentRoom, TICK_SECONDS};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Het spel zoals de server het laatst vertelde.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct QuizView {
    /// `None` buiten de plek van de Quiz.
    pub state: Option<QuizState>,
    /// De namen van wie er in de plek is, voor wie er wint.
    pub names: HashMap<AvatarId, String>,
}

/// De kleur van vak `vak`, zoals op de vloer.
fn vak_name(vak: u8) -> &'static str {
    team_name(vak)
}

impl QuizView {
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            // Elke plek begint zonder spel; de Quiz stuurt er zo een.
            ServerMsg::RoomSnapshot { avatars, .. } => {
                *self = Self::default();
                self.names = avatars.iter().map(|a| (a.id, a.name.clone())).collect();
            }
            ServerMsg::Welcome { .. } => *self = Self::default(),
            ServerMsg::AvatarJoined { avatar } => {
                self.names.insert(avatar.id, avatar.name.clone());
            }
            ServerMsg::Quiz { game } => self.state = Some(game.clone()),
            _ => {}
        }
    }

    fn name(&self, avatar: AvatarId) -> &str {
        self.names.get(&avatar).map_or("?", String::as_str)
    }

    /// De vakken die gekleurd op de vloer horen: alle drie, behalve als het
    /// antwoord bekend is; dan alleen het goede.
    pub fn vakken(&self) -> Vec<u8> {
        let Some(state) = &self.state else {
            return Vec::new();
        };
        match (state.phase, state.correct) {
            (QuizPhase::Reveal, Some(goed)) => vec![goed],
            _ => (0..ANSWERS).filter_map(|v| u8::try_from(v).ok()).collect(),
        }
    }

    /// De regels van het bord voor de speler met avatar `me`.
    pub fn lines(&self, me: Option<AvatarId>) -> (String, String) {
        let Some(state) = &self.state else {
            return (String::new(), String::new());
        };
        let seconds = (f32::from(state.ticks_left) * TICK_SECONDS).ceil() as u32;
        let answer = |vak: u8| {
            let antwoord = state
                .answers
                .get(usize::from(vak))
                .map_or("?", String::as_str);
            tekst!(QuizAntwoord, kleur = vak_name(vak), antwoord)
        };
        let vraag = || {
            tekst!(
                QuizVraag,
                number = state.number,
                total = state.total,
                question = &state.question
            )
        };
        match state.phase {
            QuizPhase::Waiting => (
                Tekst::QuizUitleg.tekst().to_owned(),
                tekst!(MeerSpelersSpelBeginnen, MIN_PLAYERS),
            ),
            QuizPhase::Countdown => (
                tekst!(SpelBegintOver, seconds),
                Tekst::QuizLoopNaarVak.tekst().to_owned(),
            ),
            QuizPhase::Question => {
                let answers = (0..state.answers.len())
                    .filter_map(|v| u8::try_from(v).ok())
                    .map(answer)
                    .collect::<Vec<_>>()
                    .join("  |  ");
                (vraag(), tekst!(QuizAntwoorden, answers, seconds))
            }
            QuizPhase::Reveal => {
                let headline = match state.correct {
                    Some(goed) => tekst!(QuizGoedeAntwoord, answer = answer(goed)),
                    None => vraag(),
                };
                let second = match me.and_then(|me| state.score_of(me).map(|s| (me, s))) {
                    Some((me, score)) if state.right.contains(&me) => {
                        tekst!(QuizJijGoed, score)
                    }
                    Some((_, score)) => tekst!(QuizJijFout, score),
                    None => tekst!(
                        QuizAantalGoed,
                        right = state.right.len(),
                        players = state.scores.len()
                    ),
                };
                (headline, second)
            }
            QuizPhase::Result => {
                let names: Vec<&str> = state.winners.iter().map(|&a| self.name(a)).collect();
                let score = state
                    .winners
                    .first()
                    .and_then(|&w| state.score_of(w))
                    .unwrap_or(0);
                let headline = match names.as_slice() {
                    [] => Tekst::QuizGeenWinnaar.tekst().to_owned(),
                    [one] => tekst!(QuizWint, names = *one, score),
                    [rest @ .., last] => tekst!(
                        QuizWinnen,
                        names = format!("{} {} {last}", rest.join(", "), Tekst::En),
                        score
                    ),
                };
                let won = me.is_some_and(|me| state.winners.contains(&me));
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

/// De startknop.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartButton;

#[derive(Component)]
struct Board;

#[derive(Component)]
struct Headline;

#[derive(Component)]
struct Subline;

/// Een gekleurde tegel van een vak.
#[derive(Component)]
struct VakTile;

/// De vakken en het bord van de Quiz. Alleen online.
pub struct QuizPlugin;

impl Plugin for QuizPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<QuizView>()
            .add_systems(Startup, spawn_board)
            .add_systems(
                Update,
                (receive, press_start)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_board, draw_vakken).in_set(room::RoomSystems::Views),
            );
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

fn receive(mut incoming: MessageReader<Incoming>, mut view: ResMut<QuizView>) {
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
            outgoing.write(Outgoing(ClientMsg::QuizStart));
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_board(
    view: Res<QuizView>,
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
        .is_some_and(|s| s.phase == QuizPhase::Waiting);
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

/// Wat [`draw_vakken`] onthoudt: de meshes en welke vakken er staan.
#[derive(Default)]
struct Tekening {
    handles: Option<(Vec<Handle<Mesh>>, Handle<ColorMaterial>)>,
    shown: Vec<u8>,
}

/// Tekent de vakken opnieuw als ze veranderen.
#[allow(clippy::type_complexity)]
fn draw_vakken(
    mut commands: Commands,
    view: Res<QuizView>,
    current: Res<CurrentRoom>,
    drawn: Query<Entity, With<VakTile>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut drawing: Local<Tekening>,
) {
    if !view.is_changed() && !current.is_changed() {
        return;
    }
    let vakken = view.vakken();
    if drawing.shown == vakken && !current.is_changed() {
        return;
    }
    for entity in &drawn {
        commands.entity(entity).despawn();
    }
    drawing.shown.clone_from(&vakken);
    let Some(layout) = &current.layout else {
        return;
    };
    let (vak_meshes, white) = drawing.handles.get_or_insert_with(|| {
        (
            (0..ANSWERS)
                .map(|v| meshes.add(coloured_tile_mesh(u8::try_from(v).unwrap_or(0)).build()))
                .collect(),
            materials.add(ColorMaterial::from(Color::WHITE)),
        )
    });
    for vak in vakken {
        let Some(mesh) = vak_meshes.get(usize::from(vak)) else {
            continue;
        };
        for pos in vak_tiles(vak) {
            let Some(z) = layout.height(pos) else {
                continue;
            };
            commands.spawn((
                VakTile,
                Mesh2d(mesh.clone()),
                MeshMaterial2d(white.clone()),
                Transform::from_translation(tile_translation(pos, z, layer::COLOURED)),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::QuizScore;

    fn named(view: &mut QuizView) {
        view.names.insert(AvatarId(1), "Anna".to_owned());
        view.names.insert(AvatarId(2), "Bram".to_owned());
    }

    fn vraag(phase: QuizPhase) -> QuizState {
        QuizState {
            phase,
            ticks_left: 20,
            number: 2,
            total: 6,
            question: "Hoeveel poten heeft een spin?".to_owned(),
            answers: vec!["Zes".to_owned(), "Acht".to_owned(), "Tien".to_owned()],
            scores: vec![
                QuizScore {
                    avatar: AvatarId(1),
                    score: 2,
                },
                QuizScore {
                    avatar: AvatarId(2),
                    score: 1,
                },
            ],
            ..QuizState::default()
        }
    }

    #[test]
    fn het_bord_toont_vraag_antwoorden_en_uitslag() {
        let mut view = QuizView::default();
        assert_eq!(view.lines(None).0, "");
        assert!(view.vakken().is_empty());
        named(&mut view);
        view.receive(&ServerMsg::Quiz {
            game: vraag(QuizPhase::Question),
        });
        let (headline, subline) = view.lines(Some(AvatarId(1)));
        assert_eq!(headline, "Vraag 2/6: Hoeveel poten heeft een spin?");
        assert_eq!(subline, "Oranje: Zes  |  Blauw: Acht  |  Groen: Tien  (10)");
        assert_eq!(view.vakken(), vec![0, 1, 2]);

        view.receive(&ServerMsg::Quiz {
            game: QuizState {
                correct: Some(1),
                right: vec![AvatarId(1)],
                ..vraag(QuizPhase::Reveal)
            },
        });
        let (headline, subline) = view.lines(Some(AvatarId(1)));
        assert_eq!(headline, "Het goede antwoord: Blauw: Acht");
        assert_eq!(subline, "Goed! Je score is nu 2.");
        assert_eq!(
            view.lines(Some(AvatarId(2))).1,
            "Helaas, fout. Je score is 1."
        );
        assert_eq!(view.lines(Some(AvatarId(9))).1, "Goed: 1 van de 2 spelers.");
        assert_eq!(view.vakken(), vec![1], "alleen het goede vak blijft");

        view.receive(&ServerMsg::Quiz {
            game: QuizState {
                winners: vec![AvatarId(1)],
                ..vraag(QuizPhase::Result)
            },
        });
        assert_eq!(view.lines(None).0, "Anna wint de quiz met 2 goed!");
        assert!(view.lines(Some(AvatarId(1))).1.starts_with("Gewonnen!"));
        view.receive(&ServerMsg::Quiz {
            game: QuizState {
                winners: Vec::new(),
                ..vraag(QuizPhase::Result)
            },
        });
        assert_eq!(
            view.lines(None).0,
            "Niemand had een vraag goed: geen winnaar."
        );
    }

    #[test]
    fn another_plek_has_no_board() {
        let mut view = QuizView::default();
        view.receive(&ServerMsg::Quiz {
            game: QuizState::default(),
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
