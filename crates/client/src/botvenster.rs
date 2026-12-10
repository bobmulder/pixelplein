//! Het venster om een bot in te stellen: dubbelklik op de laadpaal (als je
//! er mag bouwen) en de server stuurt wat de bot nu weet. Je geeft hem een
//! naam en tot vijf zinnen, en kiest of hij rondloopt en of hij groet.
//! Met de flag `bot_trefwoorden` leer je hem ook wat hij antwoordt op een
//! woord.
//! Bewaar stuurt het terug; de server schoont het op en haalt het door het
//! woordfilter.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::bot::{
    BOT_ANTWOORDEN, BOT_NAAM_LENGTE, BOT_VRAGEN, BOT_WOORD_LENGTE, BOT_ZIN_LENGTE, BOT_ZINNEN,
};
use pixelplein_protocol::{BotAntwoord, BotInstellingen, BotVraag, ClientMsg, Flag, ServerMsg};

use crate::net::{FlagKnop, Incoming, Outgoing};
use crate::palette;
use crate::room::{self, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::Tekst;

const PANEL_WIDTH: f32 = 420.0;
const INNER: f32 = PANEL_WIDTH - 24.0;

/// Waar het typen heen gaat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Veld {
    Naam,
    #[default]
    NieuweZin,
    Woord,
    Antwoord,
    Vraag,
    VraagAntwoord,
}

/// Het venster en wat het weet.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct BotUi {
    pub open: bool,
    /// De laadpaal van de bot.
    pub item: u64,
    pub inst: BotInstellingen,
    pub veld: Veld,
    /// De zin die we typen, voor Voeg toe.
    pub nieuw: String,
    /// Het trefwoord en antwoord die we typen.
    pub woord: String,
    pub antwoord: String,
    /// De quizvraag en het antwoord die we typen.
    pub vraag: String,
    pub vraag_antwoord: String,
}

impl BotUi {
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::BotInstellingen { item, instellingen } => {
                let ander = *item != self.item || !self.open;
                self.item = *item;
                self.inst = instellingen.clone();
                if ander {
                    self.nieuw.clear();
                    self.woord.clear();
                    self.antwoord.clear();
                    self.vraag.clear();
                    self.vraag_antwoord.clear();
                    self.veld = Veld::NieuweZin;
                }
                self.open = true;
            }
            ServerMsg::RoomSnapshot { .. } => self.open = false,
            _ => {}
        }
    }

    /// Of er nog een zin bij kan.
    pub fn plek_voor_zin(&self) -> bool {
        self.inst.zinnen.len() < BOT_ZINNEN
    }

    /// Of er nog een trefwoord bij kan.
    pub fn plek_voor_antwoord(&self) -> bool {
        self.inst.antwoorden.len() < BOT_ANTWOORDEN
    }

    fn voeg_antwoord_toe(&mut self) {
        let woord = self.woord.trim().to_owned();
        let antwoord = self.antwoord.trim().to_owned();
        if !woord.is_empty() && !antwoord.is_empty() && self.plek_voor_antwoord() {
            self.inst.antwoorden.push(BotAntwoord { woord, antwoord });
            self.woord.clear();
            self.antwoord.clear();
        }
    }

    /// Of er nog een quizvraag bij kan.
    pub fn plek_voor_vraag(&self) -> bool {
        self.inst.vragen.len() < BOT_VRAGEN
    }

    fn voeg_vraag_toe(&mut self) {
        let vraag = self.vraag.trim().to_owned();
        let antwoord = self.vraag_antwoord.trim().to_owned();
        if !vraag.is_empty() && !antwoord.is_empty() && self.plek_voor_vraag() {
            self.inst.vragen.push(BotVraag { vraag, antwoord });
            self.vraag.clear();
            self.vraag_antwoord.clear();
        }
    }

    fn voeg_toe(&mut self) {
        let zin = self.nieuw.trim().to_owned();
        if !zin.is_empty() && self.plek_voor_zin() {
            self.inst.zinnen.push(zin);
            self.nieuw.clear();
        }
    }

    pub fn press(&mut self, knop: BotKnop) -> Option<ClientMsg> {
        match knop {
            BotKnop::Sluit => self.open = false,
            BotKnop::NaamVeld => self.veld = Veld::Naam,
            BotKnop::ZinVeld => self.veld = Veld::NieuweZin,
            BotKnop::VoegToe => self.voeg_toe(),
            BotKnop::Wis(i) => {
                if i < self.inst.zinnen.len() {
                    self.inst.zinnen.remove(i);
                }
            }
            BotKnop::WoordVeld => self.veld = Veld::Woord,
            BotKnop::AntwoordVeld => self.veld = Veld::Antwoord,
            BotKnop::VoegAntwoordToe => self.voeg_antwoord_toe(),
            BotKnop::WisAntwoord(i) => {
                if i < self.inst.antwoorden.len() {
                    self.inst.antwoorden.remove(i);
                }
            }
            BotKnop::VraagVeld => self.veld = Veld::Vraag,
            BotKnop::VraagAntwoordVeld => self.veld = Veld::VraagAntwoord,
            BotKnop::VoegVraagToe => self.voeg_vraag_toe(),
            BotKnop::WisVraag(i) => {
                if i < self.inst.vragen.len() {
                    self.inst.vragen.remove(i);
                }
            }
            BotKnop::Rondlopen => self.inst.rondlopen = !self.inst.rondlopen,
            BotKnop::Groeten => self.inst.groeten = !self.inst.groeten,
            BotKnop::Ober => self.inst.ober = !self.inst.ober,
            BotKnop::Bewaar => {
                // Een half getypte zin telt ook mee.
                self.voeg_toe();
                self.voeg_antwoord_toe();
                self.voeg_vraag_toe();
                self.open = false;
                return Some(ClientMsg::BotBewaar {
                    item: self.item,
                    instellingen: self.inst.clone(),
                });
            }
        }
        None
    }

    pub fn key(&mut self, key: &Key, text: Option<&str>) -> Option<ClientMsg> {
        let (veld, max) = match self.veld {
            Veld::Naam => (&mut self.inst.naam, BOT_NAAM_LENGTE),
            Veld::NieuweZin => (&mut self.nieuw, BOT_ZIN_LENGTE),
            Veld::Woord => (&mut self.woord, BOT_WOORD_LENGTE),
            Veld::Antwoord => (&mut self.antwoord, BOT_ZIN_LENGTE),
            Veld::Vraag => (&mut self.vraag, BOT_ZIN_LENGTE),
            Veld::VraagAntwoord => (&mut self.vraag_antwoord, BOT_WOORD_LENGTE),
        };
        match key {
            Key::Enter => match self.veld {
                Veld::Naam => self.veld = Veld::NieuweZin,
                Veld::NieuweZin => self.voeg_toe(),
                Veld::Woord => self.veld = Veld::Antwoord,
                Veld::Antwoord => {
                    self.voeg_antwoord_toe();
                    self.veld = Veld::Woord;
                }
                Veld::Vraag => self.veld = Veld::VraagAntwoord,
                Veld::VraagAntwoord => {
                    self.voeg_vraag_toe();
                    self.veld = Veld::Vraag;
                }
            },
            Key::Tab => {
                self.veld = match self.veld {
                    Veld::Naam => Veld::NieuweZin,
                    Veld::NieuweZin => Veld::Woord,
                    Veld::Woord => Veld::Antwoord,
                    Veld::Antwoord => Veld::Vraag,
                    Veld::Vraag => Veld::VraagAntwoord,
                    Veld::VraagAntwoord => Veld::Naam,
                }
            }
            Key::Escape => self.open = false,
            Key::Backspace => {
                veld.pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && veld.chars().count() < max {
                        veld.push(c);
                    }
                }
            }
        }
        None
    }

    /// Wat er in een veld staat, met een streepje waar je typt.
    fn veld_tekst(&self, veld: Veld) -> String {
        let (tekst, leeg) = match veld {
            Veld::Naam => (&self.inst.naam, Tekst::BotNaamTyp),
            Veld::NieuweZin => (&self.nieuw, Tekst::BotZinTyp),
            Veld::Woord => (&self.woord, Tekst::BotWoordTyp),
            Veld::Antwoord => (&self.antwoord, Tekst::BotAntwoordTyp),
            Veld::Vraag => (&self.vraag, Tekst::Vraag),
            Veld::VraagAntwoord => (&self.vraag_antwoord, Tekst::BotVraagAntwoordTyp),
        };
        if self.veld == veld {
            format!("{tekst}|")
        } else if tekst.is_empty() {
            leeg.tekst().to_owned()
        } else {
            tekst.clone()
        }
    }
}

/// De knoppen van het venster.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotKnop {
    Sluit,
    NaamVeld,
    ZinVeld,
    VoegToe,
    Wis(usize),
    WoordVeld,
    AntwoordVeld,
    VoegAntwoordToe,
    WisAntwoord(usize),
    VraagVeld,
    VraagAntwoordVeld,
    VoegVraagToe,
    WisVraag(usize),
    Rondlopen,
    Groeten,
    Ober,
    Bewaar,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Deel {
    Paneel,
    Zin(usize),
    NieuweRij,
    Antwoord(usize),
    NieuwAntwoord,
    Vraag(usize),
    NieuweVraag,
}

/// Teksten die veranderen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Naam,
    Zin(usize),
    Nieuw,
    Antwoord(usize),
    Woord,
    NieuwAntwoord,
    Vraag(usize),
    VraagTyp,
    VraagAntwoordTyp,
    Rondlopen,
    Groeten,
    Ober,
}

pub struct BotPlugin;

impl Plugin for BotPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<KeyboardInput>()
            .init_resource::<BotUi>()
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

fn knop(label: &str, actie: BotKnop, width: f32) -> impl Bundle {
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

fn knop_met_label(label: Label, actie: BotKnop, width: f32) -> impl Bundle {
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
        children![(label, text("", 13.0, palette::PANEL_TEXT))],
    )
}

/// Een invulveld: klik erop en je typt erin.
fn veld(label: Label, actie: BotKnop) -> impl Bundle {
    (
        ClickButton,
        actie,
        Node {
            flex_grow: 1.0,
            min_height: Val::Px(30.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            ..default()
        },
        crate::uikit::Look::Field,
        children![(label, text("", 13.0, palette::INK))],
    )
}

fn rij() -> Node {
    Node {
        column_gap: Val::Px(6.0),
        align_items: AlignItems::Center,
        width: Val::Percent(100.0),
        ..default()
    }
}

fn spawn_panel(mut commands: Commands) {
    let centre = commands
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
            Deel::Paneel,
            Solid,
            ChildOf(centre),
            Node {
                display: Display::None,
                width: Val::Px(PANEL_WIDTH),
                max_width: Val::Percent(96.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                ..default()
            },
            crate::uikit::Look::Panel,
        ))
        .with_children(|p| {
            p.spawn(rij()).with_children(|r| {
                r.spawn((
                    text(Tekst::BotInstellen.tekst(), 16.0, palette::PANEL_TEXT),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
                r.spawn(knop("x", BotKnop::Sluit, 28.0));
            });
            p.spawn((
                text(Tekst::BotUitleg.tekst(), 12.0, palette::PANEL_HINT),
                Node {
                    max_width: Val::Px(INNER),
                    ..default()
                },
            ));
            p.spawn(text(Tekst::Naam.tekst(), 13.0, palette::PANEL_TEXT));
            p.spawn(rij()).with_children(|r| {
                r.spawn(veld(Label::Naam, BotKnop::NaamVeld));
            });
            p.spawn(text(Tekst::BotZinnenKop.tekst(), 13.0, palette::PANEL_TEXT));
            for i in 0..BOT_ZINNEN {
                p.spawn((Deel::Zin(i), rij())).with_children(|r| {
                    r.spawn((
                        Label::Zin(i),
                        text("", 13.0, palette::PANEL_TEXT),
                        Node {
                            flex_grow: 1.0,
                            max_width: Val::Px(INNER - 70.0),
                            ..default()
                        },
                    ));
                    r.spawn(knop(Tekst::Wis.tekst(), BotKnop::Wis(i), 56.0));
                });
            }
            p.spawn((Deel::NieuweRij, rij())).with_children(|r| {
                r.spawn(veld(Label::Nieuw, BotKnop::ZinVeld));
                r.spawn(knop(Tekst::BotVoegToe.tekst(), BotKnop::VoegToe, 84.0));
            });
            // Trefwoorden: alleen met de flag aan.
            p.spawn((
                FlagKnop(Flag::BotTrefwoorden),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    width: Val::Percent(100.0),
                    ..default()
                },
            ))
            .with_children(|a| {
                a.spawn(text(
                    Tekst::BotAntwoordenKop.tekst(),
                    13.0,
                    palette::PANEL_TEXT,
                ));
                a.spawn((
                    text(
                        Tekst::BotAntwoordenUitleg.tekst(),
                        12.0,
                        palette::PANEL_HINT,
                    ),
                    Node {
                        max_width: Val::Px(INNER),
                        ..default()
                    },
                ));
                for i in 0..BOT_ANTWOORDEN {
                    a.spawn((Deel::Antwoord(i), rij())).with_children(|r| {
                        r.spawn((
                            Label::Antwoord(i),
                            text("", 13.0, palette::PANEL_TEXT),
                            Node {
                                flex_grow: 1.0,
                                max_width: Val::Px(INNER - 70.0),
                                ..default()
                            },
                        ));
                        r.spawn(knop(Tekst::Wis.tekst(), BotKnop::WisAntwoord(i), 56.0));
                    });
                }
                a.spawn((Deel::NieuwAntwoord, rij())).with_children(|r| {
                    r.spawn((
                        ClickButton,
                        BotKnop::WoordVeld,
                        Node {
                            width: Val::Px(96.0),
                            min_height: Val::Px(30.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                            align_items: AlignItems::Center,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        crate::uikit::Look::Field,
                        children![(Label::Woord, text("", 13.0, palette::INK))],
                    ));
                    r.spawn(veld(Label::NieuwAntwoord, BotKnop::AntwoordVeld));
                    r.spawn(knop(
                        Tekst::BotVoegToe.tekst(),
                        BotKnop::VoegAntwoordToe,
                        84.0,
                    ));
                });
            });
            // Quizvragen: alleen met de flag aan.
            p.spawn((
                FlagKnop(Flag::BotSpelleider),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    width: Val::Percent(100.0),
                    ..default()
                },
            ))
            .with_children(|a| {
                a.spawn(text(Tekst::BotVragenKop.tekst(), 13.0, palette::PANEL_TEXT));
                a.spawn((
                    text(Tekst::BotVragenUitleg.tekst(), 12.0, palette::PANEL_HINT),
                    Node {
                        max_width: Val::Px(INNER),
                        ..default()
                    },
                ));
                for i in 0..BOT_VRAGEN {
                    a.spawn((Deel::Vraag(i), rij())).with_children(|r| {
                        r.spawn((
                            Label::Vraag(i),
                            text("", 13.0, palette::PANEL_TEXT),
                            Node {
                                flex_grow: 1.0,
                                max_width: Val::Px(INNER - 70.0),
                                ..default()
                            },
                        ));
                        r.spawn(knop(Tekst::Wis.tekst(), BotKnop::WisVraag(i), 56.0));
                    });
                }
                a.spawn((Deel::NieuweVraag, rij())).with_children(|r| {
                    r.spawn(veld(Label::VraagTyp, BotKnop::VraagVeld));
                    r.spawn((
                        ClickButton,
                        BotKnop::VraagAntwoordVeld,
                        Node {
                            width: Val::Px(96.0),
                            min_height: Val::Px(30.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                            align_items: AlignItems::Center,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        crate::uikit::Look::Field,
                        children![(Label::VraagAntwoordTyp, text("", 13.0, palette::INK))],
                    ));
                    r.spawn(knop(Tekst::BotVoegToe.tekst(), BotKnop::VoegVraagToe, 84.0));
                });
            });
            p.spawn(rij()).with_children(|r| {
                r.spawn(knop_met_label(Label::Rondlopen, BotKnop::Rondlopen, 150.0));
                r.spawn(knop_met_label(Label::Groeten, BotKnop::Groeten, 150.0));
            });
            p.spawn((FlagKnop(Flag::BotOber), rij()))
                .with_children(|r| {
                    r.spawn(knop_met_label(Label::Ober, BotKnop::Ober, 150.0));
                });
            p.spawn(Node {
                justify_content: JustifyContent::FlexEnd,
                width: Val::Percent(100.0),
                ..default()
            })
            .with_children(|r| {
                r.spawn(knop(Tekst::Bewaar.tekst(), BotKnop::Bewaar, 90.0));
            });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<BotUi>) {
    for Incoming(msg) in incoming.read() {
        if matches!(
            msg,
            ServerMsg::BotInstellingen { .. } | ServerMsg::RoomSnapshot { .. }
        ) {
            ui.receive(msg);
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    knoppen: Query<&BotKnop>,
    mut ui: ResMut<BotUi>,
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

/// Typen gaat naar het venster zolang het open is; de chat krijgt de
/// toetsen dan niet.
fn type_keys(
    mut keys: MessageReader<KeyboardInput>,
    mut ui: ResMut<BotUi>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    if taken.bot != ui.open {
        taken.bot = ui.open;
    }
    if !ui.open {
        keys.clear();
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        if let Some(msg) = ui.key(&key.logical_key, key.text.as_deref()) {
            outgoing.write(Outgoing(msg));
        }
    }
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

fn show_panel(
    ui: Res<BotUi>,
    mut nodes: Query<(&mut Node, &Deel)>,
    mut labels: Query<(&Label, &mut Text)>,
) {
    if !ui.is_changed() {
        return;
    }
    for (mut node, deel) in &mut nodes {
        let display = displayed(match deel {
            Deel::Paneel => ui.open,
            Deel::Zin(i) => *i < ui.inst.zinnen.len(),
            Deel::NieuweRij => ui.plek_voor_zin(),
            Deel::Antwoord(i) => *i < ui.inst.antwoorden.len(),
            Deel::NieuwAntwoord => ui.plek_voor_antwoord(),
            Deel::Vraag(i) => *i < ui.inst.vragen.len(),
            Deel::NieuweVraag => ui.plek_voor_vraag(),
        });
        if node.display != display {
            node.display = display;
        }
    }
    for (label, mut text) in &mut labels {
        let inhoud = match *label {
            Label::Naam => ui.veld_tekst(Veld::Naam),
            Label::Nieuw => ui.veld_tekst(Veld::NieuweZin),
            Label::Zin(i) => ui.inst.zinnen.get(i).cloned().unwrap_or_default(),
            Label::Woord => ui.veld_tekst(Veld::Woord),
            Label::VraagTyp => ui.veld_tekst(Veld::Vraag),
            Label::VraagAntwoordTyp => ui.veld_tekst(Veld::VraagAntwoord),
            Label::Vraag(i) => ui
                .inst
                .vragen
                .get(i)
                .map(|v| format!("{} → {}", v.vraag, v.antwoord))
                .unwrap_or_default(),
            Label::NieuwAntwoord => ui.veld_tekst(Veld::Antwoord),
            Label::Antwoord(i) => ui
                .inst
                .antwoorden
                .get(i)
                .map(|a| format!("{} → {}", a.woord, a.antwoord))
                .unwrap_or_default(),
            Label::Rondlopen => if ui.inst.rondlopen {
                Tekst::BotRondlopen
            } else {
                Tekst::BotBlijftStaan
            }
            .tekst()
            .to_owned(),
            Label::Ober => if ui.inst.ober {
                Tekst::BotOberAan
            } else {
                Tekst::BotOberUit
            }
            .tekst()
            .to_owned(),
            Label::Groeten => if ui.inst.groeten {
                Tekst::BotGroeten
            } else {
                Tekst::BotGroetNiet
            }
            .tekst()
            .to_owned(),
        };
        if text.0 != inhoud {
            text.0 = inhoud;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> BotUi {
        let mut ui = BotUi::default();
        ui.receive(&ServerMsg::BotInstellingen {
            item: 9,
            instellingen: BotInstellingen {
                naam: "Bram".into(),
                zinnen: vec!["Hoi".into()],
                rondlopen: true,
                groeten: true,
                antwoorden: Vec::new(),
                ober: false,
                vragen: Vec::new(),
            },
        });
        ui
    }

    fn typ(ui: &mut BotUi, tekst: &str) {
        ui.key(&Key::Character(tekst.into()), Some(tekst));
    }

    #[test]
    fn een_bot_instellen_en_bewaren() {
        let mut ui = open();
        assert!(ui.open);
        typ(&mut ui, "Welkom!");
        ui.key(&Key::Enter, None);
        assert_eq!(ui.inst.zinnen, ["Hoi", "Welkom!"]);
        ui.press(BotKnop::Wis(0));
        ui.press(BotKnop::NaamVeld);
        ui.key(&Key::Backspace, None);
        typ(&mut ui, "m");
        ui.press(BotKnop::Groeten);
        typ(&mut ui, "x");
        ui.press(BotKnop::ZinVeld);
        typ(&mut ui, "Half getypt");
        let msg = ui.press(BotKnop::Bewaar);
        assert_eq!(
            msg,
            Some(ClientMsg::BotBewaar {
                item: 9,
                instellingen: BotInstellingen {
                    naam: "Bramx".into(),
                    zinnen: vec!["Welkom!".into(), "Half getypt".into()],
                    rondlopen: true,
                    groeten: false,
                    antwoorden: Vec::new(),
                    ober: false,
                    vragen: Vec::new(),
                },
            })
        );
        assert!(!ui.open);
    }

    #[test]
    fn hoogstens_vijf_zinnen_en_een_korte_naam() {
        let mut ui = open();
        for n in 0..8 {
            typ(&mut ui, &format!("zin {n}"));
            ui.key(&Key::Enter, None);
        }
        assert_eq!(ui.inst.zinnen.len(), BOT_ZINNEN);
        assert!(!ui.plek_voor_zin());
        ui.press(BotKnop::NaamVeld);
        typ(&mut ui, &"a".repeat(40));
        assert_eq!(ui.inst.naam.chars().count(), BOT_NAAM_LENGTE);
    }

    #[test]
    fn een_trefwoord_met_antwoord_toevoegen() {
        let mut ui = open();
        ui.press(BotKnop::WoordVeld);
        typ(&mut ui, "wc");
        ui.key(&Key::Enter, None);
        assert_eq!(ui.veld, Veld::Antwoord, "Enter gaat naar het antwoord");
        typ(&mut ui, "Links achter.");
        ui.key(&Key::Enter, None);
        assert_eq!(ui.veld, Veld::Woord, "en dan naar het volgende woord");
        typ(&mut ui, "koffie");
        ui.press(BotKnop::AntwoordVeld);
        typ(&mut ui, "Staat klaar!");
        let Some(ClientMsg::BotBewaar { instellingen, .. }) = ui.press(BotKnop::Bewaar) else {
            panic!("bewaren stuurt de instellingen");
        };
        assert_eq!(
            instellingen.antwoorden,
            [
                BotAntwoord {
                    woord: "wc".into(),
                    antwoord: "Links achter.".into()
                },
                BotAntwoord {
                    woord: "koffie".into(),
                    antwoord: "Staat klaar!".into()
                },
            ]
        );
    }

    #[test]
    fn hoogstens_zes_trefwoorden() {
        let mut ui = open();
        for n in 0..9 {
            ui.press(BotKnop::WoordVeld);
            typ(&mut ui, &format!("w{n}"));
            ui.press(BotKnop::AntwoordVeld);
            typ(&mut ui, "ja");
            ui.press(BotKnop::VoegAntwoordToe);
        }
        assert_eq!(ui.inst.antwoorden.len(), BOT_ANTWOORDEN);
        ui.press(BotKnop::WisAntwoord(0));
        assert_eq!(ui.inst.antwoorden[0].woord, "w1");
    }

    #[test]
    fn een_quizvraag_toevoegen() {
        let mut ui = open();
        ui.press(BotKnop::VraagVeld);
        typ(&mut ui, "Hoeveel poten heeft een spin?");
        ui.key(&Key::Enter, None);
        assert_eq!(ui.veld, Veld::VraagAntwoord);
        typ(&mut ui, "8");
        ui.key(&Key::Enter, None);
        assert_eq!(
            ui.inst.vragen,
            [BotVraag {
                vraag: "Hoeveel poten heeft een spin?".into(),
                antwoord: "8".into()
            }]
        );
        for n in 0..9 {
            ui.press(BotKnop::VraagVeld);
            typ(&mut ui, &format!("v{n}"));
            ui.press(BotKnop::VraagAntwoordVeld);
            typ(&mut ui, "a");
            ui.press(BotKnop::VoegVraagToe);
        }
        assert_eq!(ui.inst.vragen.len(), BOT_VRAGEN);
    }
}
