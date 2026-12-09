//! Het venster "Functies aan en uit", alleen voor beheerders: per feature
//! flag (zie [`pixelplein_protocol::flags`]) een leesbare naam, wat hij
//! doet, en een schakelaar met drie standen: Aan, Alleen beheerders en Uit.
//! Een klik zet de flag meteen op de server; die stuurt de nieuwe standen
//! terug ([`ServerMsg::FlagStanden`]).
//!
//! Openen: de knop "Functies" rechtsboven (alleen voor beheerders) of
//! `/flag` in de chat.

use bevy::prelude::*;
use pixelplein_protocol::flags::FlagInfo;
use pixelplein_protocol::{ClientMsg, Flag, FlagStand, ServerMsg};
use pixelplein_tekst::Tekst;

use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::room::ChatTyped;
use crate::ui_hit::{ButtonClicked, Solid, UiHitPlugin};
use crate::uikit::{self, Accent, Bar, Look, On, PixelIcon, slot};

const VENSTER_BREEDTE: f32 = 640.0;

/// De standen in de volgorde van de schakelaar.
const SCHAKELAAR: [FlagStand; 3] = [FlagStand::Aan, FlagStand::Beheerders, FlagStand::Uit];

/// Het venster en wat het weet.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct FlagVenster {
    pub open: bool,
    /// Wij zijn beheerder: alleen dan is er een knop.
    pub admin: bool,
    /// De stand van elke flag, zoals de server hem het laatst stuurde.
    pub standen: Vec<FlagInfo>,
}

impl FlagVenster {
    /// De stand van `flag`, als de server hem al stuurde.
    pub fn stand(&self, flag: Flag) -> Option<FlagStand> {
        self.standen
            .iter()
            .find(|f| f.flag == flag.key())
            .map(|f| f.stand)
    }

    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::Welcome { admin, .. } => {
                self.admin = *admin;
                if !admin {
                    self.open = false;
                }
            }
            ServerMsg::FlagStanden { flags } => self.standen.clone_from(flags),
            _ => {}
        }
    }

    /// Wat een klik doet, en wat er naar de server gaat.
    pub fn press(&mut self, knop: FlagKnop) -> Option<ClientMsg> {
        match knop {
            FlagKnop::Toggle => {
                self.open = !self.open && self.admin;
                self.open.then(vraag_standen)
            }
            FlagKnop::Sluit => {
                self.open = false;
                None
            }
            FlagKnop::Zet(flag, stand) => {
                if !self.admin || self.stand(flag) == Some(stand) {
                    return None;
                }
                // Meteen in beeld; de server stuurt de echte stand terug.
                if let Some(info) = self.standen.iter_mut().find(|f| f.flag == flag.key()) {
                    info.stand = stand;
                }
                Some(ClientMsg::Flag {
                    flag: flag.key().to_owned(),
                    stand: Some(stand),
                })
            }
        }
    }
}

/// Vraagt de server om alle standen.
fn vraag_standen() -> ClientMsg {
    ClientMsg::Flag {
        flag: String::new(),
        stand: None,
    }
}

/// De knoppen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagKnop {
    Toggle,
    Sluit,
    Zet(Flag, FlagStand),
}

#[derive(Component)]
struct Venster;

pub struct FlagVensterPlugin;

impl Plugin for FlagVensterPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.init_resource::<FlagVenster>()
            .add_systems(Startup, spawn)
            .add_systems(Update, (receive, typed, press, show).chain());
    }
}

fn spawn(mut commands: Commands, bars: Option<Res<uikit::Toolbars>>) {
    let tool = uikit::spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Corner,
        slot::FLAGS,
        PixelIcon::Schakelaar,
        FlagKnop::Toggle,
    );
    commands.entity(tool).with_child(uikit::text(
        Tekst::FlagsKnop.tekst(),
        13.0,
        palette::PANEL_TEXT,
    ));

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
                Accent::Violet,
                PixelIcon::Schakelaar,
                Tekst::FlagsVenster.tekst(),
                (),
                FlagKnop::Sluit,
            );
            venster.spawn((
                uikit::text(Tekst::FlagsUitleg.tekst(), 13.0, palette::PANEL_HINT),
                Node {
                    max_width: Val::Px(VENSTER_BREEDTE - 40.0),
                    ..default()
                },
            ));
            venster
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    max_height: Val::Vh(60.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                })
                .with_children(|lijst| {
                    for flag in Flag::ALLE {
                        lijst
                            .spawn((
                                Look::Section,
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::SpaceBetween,
                                    column_gap: Val::Px(12.0),
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                    ..default()
                                },
                            ))
                            .with_children(|blok| {
                                blok.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(2.0),
                                    flex_grow: 1.0,
                                    flex_shrink: 1.0,
                                    ..default()
                                })
                                .with_children(|links| {
                                    links.spawn(uikit::bold(
                                        flag.naam(),
                                        15.0,
                                        palette::PANEL_TEXT,
                                    ));
                                    links.spawn(uikit::text(
                                        flag.omschrijving(),
                                        12.0,
                                        palette::PANEL_HINT,
                                    ));
                                });
                                blok.spawn(Node {
                                    column_gap: Val::Px(4.0),
                                    flex_shrink: 0.0,
                                    ..default()
                                })
                                .with_children(|rij| {
                                    for stand in SCHAKELAAR {
                                        rij.spawn((
                                            uikit::tab(stand.naam()),
                                            On::default(),
                                            FlagKnop::Zet(flag, stand),
                                        ));
                                    }
                                });
                            });
                    }
                });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<FlagVenster>) {
    for Incoming(msg) in incoming.read() {
        if matches!(
            msg,
            ServerMsg::Welcome { .. } | ServerMsg::FlagStanden { .. }
        ) {
            ui.receive(msg);
        }
    }
}

/// `/flag` zonder meer opent het venster; de vraag om de standen stuurt
/// [`crate::net`] al.
fn typed(mut typed: MessageReader<ChatTyped>, mut ui: ResMut<FlagVenster>) {
    for ChatTyped(regel) in typed.read() {
        if let Some(ClientMsg::Flag { flag, .. }) = crate::net::flag_command(regel)
            && flag.is_empty()
            && ui.admin
        {
            ui.open = true;
        }
    }
}

fn press(
    mut clicked: MessageReader<ButtonClicked>,
    knoppen: Query<&FlagKnop>,
    mut ui: ResMut<FlagVenster>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if let Ok(knop) = knoppen.get(*entity)
            && let Some(msg) = ui.press(*knop)
        {
            outgoing.write(Outgoing(msg));
        }
    }
}

#[allow(clippy::type_complexity)]
fn show(
    ui: Res<FlagVenster>,
    mut nodes: Query<(&mut Node, Option<&FlagKnop>), Or<(With<Venster>, With<FlagKnop>)>>,
    mut schakelaars: Query<(&FlagKnop, &mut On)>,
) {
    if !ui.is_changed() {
        return;
    }
    let toon = |aan: bool| if aan { Display::Flex } else { Display::None };
    for (mut node, knop) in &mut nodes {
        let display = match knop {
            None => toon(ui.open),
            Some(FlagKnop::Toggle) => toon(ui.admin),
            Some(_) => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (knop, mut on) in &mut schakelaars {
        let aan = match knop {
            FlagKnop::Zet(flag, stand) => ui.stand(*flag) == Some(*stand),
            FlagKnop::Toggle => ui.open,
            FlagKnop::Sluit => continue,
        };
        on.set_if_neq(On(aan));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(flag: Flag, stand: FlagStand) -> FlagInfo {
        FlagInfo {
            flag: flag.key().to_owned(),
            naam: flag.naam().to_owned(),
            omschrijving: flag.omschrijving().to_owned(),
            stand,
            standaard: FlagStand::Aan,
            door: None,
            op: None,
        }
    }

    fn beheerder() -> FlagVenster {
        let mut ui = FlagVenster::default();
        ui.receive(&ServerMsg::Welcome {
            user: pixelplein_protocol::UserInfo {
                id: pixelplein_protocol::UserId(1),
                name: "Bob".into(),
            },
            protocol: pixelplein_protocol::PROTOCOL_VERSION,
            admin: true,
        });
        ui
    }

    #[test]
    fn alleen_een_beheerder_opent_het_venster() {
        let mut speler = FlagVenster::default();
        assert_eq!(speler.press(FlagKnop::Toggle), None);
        assert!(!speler.open);

        let mut ui = beheerder();
        assert_eq!(ui.press(FlagKnop::Toggle), Some(vraag_standen()));
        assert!(ui.open);
        ui.press(FlagKnop::Sluit);
        assert!(!ui.open);
    }

    #[test]
    fn een_schakelaar_zet_de_flag() {
        let mut ui = beheerder();
        ui.receive(&ServerMsg::FlagStanden {
            flags: vec![info(Flag::Markt, FlagStand::Aan)],
        });
        assert_eq!(ui.stand(Flag::Markt), Some(FlagStand::Aan));
        // Wat al zo staat, stuurt niets.
        assert_eq!(ui.press(FlagKnop::Zet(Flag::Markt, FlagStand::Aan)), None);
        assert_eq!(
            ui.press(FlagKnop::Zet(Flag::Markt, FlagStand::Uit)),
            Some(ClientMsg::Flag {
                flag: "markt".into(),
                stand: Some(FlagStand::Uit),
            })
        );
        assert_eq!(ui.stand(Flag::Markt), Some(FlagStand::Uit));
    }
}

#[cfg(test)]
mod app_tests {
    use super::*;

    #[test]
    fn de_systemen_bijten_elkaar_niet() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<ChatTyped>()
            .add_plugins(FlagVensterPlugin);
        app.update();
        app.update();
    }
}
