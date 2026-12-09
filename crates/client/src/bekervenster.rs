//! Het venster van een beker: dubbelklik erop en de server stuurt wat
//! erop staat. Staat er nog niets op en mag je hier bouwen, dan typ je een
//! korte tekst en graveer je hem; je naam en de datum komen erbij. Dat kan
//! maar één keer.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::beker::OPSCHRIFT_LENGTE;
use pixelplein_protocol::{ClientMsg, Opschrift, ServerMsg};

use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::room::{self, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

const PANEL_WIDTH: f32 = 340.0;
const INNER: f32 = PANEL_WIDTH - 24.0;

/// Het venster en wat het weet.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct BekerUi {
    pub open: bool,
    pub item: u64,
    pub opschrift: Option<Opschrift>,
    pub mag_graveren: bool,
    /// Wat we typen.
    pub tekst: String,
}

impl BekerUi {
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::Beker {
                item,
                opschrift,
                mag_graveren,
            } => {
                if *item != self.item || !self.open {
                    self.tekst.clear();
                }
                self.item = *item;
                self.opschrift.clone_from(opschrift);
                self.mag_graveren = *mag_graveren;
                self.open = true;
            }
            ServerMsg::RoomSnapshot { .. } => self.open = false,
            _ => {}
        }
    }

    /// Of je nu kunt typen.
    pub fn typt(&self) -> bool {
        self.open && self.mag_graveren && self.opschrift.is_none()
    }

    fn graveer(&mut self) -> Option<ClientMsg> {
        let tekst = self.tekst.trim().to_owned();
        if !self.typt() || tekst.is_empty() {
            return None;
        }
        Some(ClientMsg::Graveer {
            item: self.item,
            tekst,
        })
    }

    pub fn press(&mut self, knop: BekerKnop) -> Option<ClientMsg> {
        match knop {
            BekerKnop::Sluit => {
                self.open = false;
                None
            }
            BekerKnop::Graveer => self.graveer(),
        }
    }

    pub fn key(&mut self, key: &Key, text: Option<&str>) -> Option<ClientMsg> {
        match key {
            Key::Escape => self.open = false,
            Key::Enter => return self.graveer(),
            Key::Backspace => {
                self.tekst.pop();
            }
            _ if self.typt() => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && self.tekst.chars().count() < OPSCHRIFT_LENGTE {
                        self.tekst.push(c);
                    }
                }
            }
            _ => {}
        }
        None
    }

    /// De grote regel: het opschrift, of wat je typt.
    fn hoofdtekst(&self) -> String {
        match &self.opschrift {
            Some(o) => format!("\u{201c}{}\u{201d}", o.tekst),
            None if self.mag_graveren => {
                if self.tekst.is_empty() {
                    format!("|{}", Tekst::BekerTyp.tekst())
                } else {
                    format!("{}|", self.tekst)
                }
            }
            None => Tekst::BekerLeeg.tekst().to_owned(),
        }
    }

    /// De kleine regel eronder.
    fn onderschrift(&self) -> String {
        match &self.opschrift {
            Some(o) => {
                let door = &o.door;
                let datum = datum(o.op);
                tekst!(BekerDoor, door, datum)
            }
            None if self.mag_graveren => Tekst::BekerGraveerUitleg.tekst().to_owned(),
            None => String::new(),
        }
    }
}

/// Een datum als dag-maand-jaar, in de tijdzone van de speler.
fn datum(op: i64) -> String {
    const DAG: i64 = 24 * 60 * 60;
    let (_, offset) = crate::buren::clock_now();
    let dag = (op + offset).div_euclid(DAG);
    // Dag, maand en jaar uit de dagen sinds 1970 (civil from days).
    let z = dag + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let j = yoe + era * 400 + i64::from(m <= 2);
    format!("{d}-{m}-{j}")
}

/// De knoppen van het venster.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BekerKnop {
    Sluit,
    Graveer,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Deel {
    Paneel,
    GraveerKnop,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Hoofd,
    Onder,
}

pub struct BekerPlugin;

impl Plugin for BekerPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<KeyboardInput>()
            .init_resource::<BekerUi>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (receive, press_buttons, type_keys)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(Update, show_panel.in_set(room::RoomSystems::Views));
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn knop(label: &str, actie: BekerKnop, width: f32) -> impl Bundle {
    (
        ClickButton,
        actie,
        Node {
            width: Val::Px(width),
            height: Val::Px(26.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        crate::uikit::Look::Button,
        children![text(label, 13.0, palette::PANEL_TEXT)],
    )
}

fn spawn_panel(mut commands: Commands) {
    let centre = commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(120.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .id();
    commands
        .spawn((
            Deel::Paneel,
            Solid,
            ChildOf(centre),
            Node {
                display: Display::None,
                width: Val::Px(PANEL_WIDTH),
                max_width: Val::Percent(96.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            },
            crate::uikit::Look::Panel,
        ))
        .with_children(|p| {
            p.spawn(Node {
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                width: Val::Percent(100.0),
                ..default()
            })
            .with_children(|r| {
                r.spawn((
                    text(Tekst::BekerTitel.tekst(), 16.0, palette::PANEL_TEXT),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
                r.spawn(knop("x", BekerKnop::Sluit, 28.0));
            });
            p.spawn((
                Label::Hoofd,
                text("", 18.0, palette::PANEL_TEXT),
                Node {
                    max_width: Val::Px(INNER),
                    align_self: AlignSelf::Center,
                    ..default()
                },
            ));
            p.spawn((
                Label::Onder,
                text("", 12.0, palette::PANEL_HINT),
                Node {
                    max_width: Val::Px(INNER),
                    align_self: AlignSelf::Center,
                    ..default()
                },
            ));
            p.spawn((
                Deel::GraveerKnop,
                Node {
                    justify_content: JustifyContent::FlexEnd,
                    width: Val::Percent(100.0),
                    ..default()
                },
            ))
            .with_children(|r| {
                r.spawn(knop(Tekst::BekerGraveer.tekst(), BekerKnop::Graveer, 96.0));
            });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<BekerUi>) {
    for Incoming(msg) in incoming.read() {
        if matches!(
            msg,
            ServerMsg::Beker { .. } | ServerMsg::RoomSnapshot { .. }
        ) {
            ui.receive(msg);
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    knoppen: Query<&BekerKnop>,
    mut ui: ResMut<BekerUi>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(actie) = knoppen.get(*entity) else {
            continue;
        };
        if let Some(msg) = ui.press(*actie) {
            outgoing.write(Outgoing(msg));
        }
    }
}

/// Typen gaat naar het venster zolang je kunt graveren; de chat krijgt de
/// toetsen dan niet.
fn type_keys(
    mut keys: MessageReader<KeyboardInput>,
    mut ui: ResMut<BekerUi>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let typt = ui.typt();
    if taken.beker != typt {
        taken.beker = typt;
    }
    if !ui.open {
        keys.clear();
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        // Lezen: alleen Escape sluit; de chat houdt de rest.
        if !typt && key.logical_key != Key::Escape {
            continue;
        }
        if let Some(msg) = ui.key(&key.logical_key, key.text.as_deref()) {
            outgoing.write(Outgoing(msg));
        }
    }
}

fn show_panel(
    ui: Res<BekerUi>,
    mut nodes: Query<(&mut Node, &Deel)>,
    mut labels: Query<(&Label, &mut Text)>,
) {
    if !ui.is_changed() {
        return;
    }
    for (mut node, deel) in &mut nodes {
        let on = match deel {
            Deel::Paneel => ui.open,
            Deel::GraveerKnop => ui.typt(),
        };
        let display = if on { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (label, mut text) in &mut labels {
        let inhoud = match label {
            Label::Hoofd => ui.hoofdtekst(),
            Label::Onder => ui.onderschrift(),
        };
        if text.0 != inhoud {
            text.0 = inhoud;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leeg(mag: bool) -> BekerUi {
        let mut ui = BekerUi::default();
        ui.receive(&ServerMsg::Beker {
            item: 4,
            opschrift: None,
            mag_graveren: mag,
        });
        ui
    }

    fn typ(ui: &mut BekerUi, tekst: &str) {
        ui.key(&Key::Character(tekst.into()), Some(tekst));
    }

    #[test]
    fn graveren_stuurt_de_tekst() {
        let mut ui = leeg(true);
        assert!(ui.typt());
        typ(&mut ui, "Kampioen");
        ui.key(&Key::Backspace, None);
        typ(&mut ui, "n!");
        assert_eq!(
            ui.press(BekerKnop::Graveer),
            Some(ClientMsg::Graveer {
                item: 4,
                tekst: "Kampioen!".into()
            })
        );
    }

    #[test]
    fn zonder_rechten_of_met_opschrift_typ_je_niet() {
        let mut ui = leeg(false);
        typ(&mut ui, "x");
        assert!(ui.tekst.is_empty());
        assert_eq!(ui.key(&Key::Enter, None), None);
        assert_eq!(ui.hoofdtekst(), Tekst::BekerLeeg.tekst());

        ui.receive(&ServerMsg::Beker {
            item: 4,
            opschrift: Some(Opschrift {
                tekst: "Beste kok".into(),
                door: "Noor".into(),
                op: 0,
            }),
            mag_graveren: false,
        });
        assert!(!ui.typt());
        assert!(ui.hoofdtekst().contains("Beste kok"));
        assert!(ui.onderschrift().contains("Noor"));
    }

    #[test]
    fn een_opschrift_is_kort() {
        let mut ui = leeg(true);
        typ(&mut ui, &"a".repeat(OPSCHRIFT_LENGTE + 5));
        assert_eq!(ui.tekst.chars().count(), OPSCHRIFT_LENGTE);
    }

    #[test]
    fn de_datum_als_dag_maand_jaar() {
        // 9 december 2026, 12:00 UTC.
        assert!(datum(1_796_817_600).ends_with("12-2026"));
    }
}
