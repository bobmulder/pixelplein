//! The visitekaartje: a click on an avatar opens a small card beside it
//! with the name, their own short line (the zin), since when they play and
//! how many plekken they have. Under it are what you can do with them:
//! ask them to be your Vriend, open your chat with a Vriend, whisper,
//! ruil, report, block, and for the owner of the plek and beheerders mute, send
//! away and ban. On your own card you write your zin and pick an action
//! (wave, dance, a face, ...), as in the actions menu. Online only.
//!
//! The card is a cream card with a 2 px ink rim and a hard shadow (design
//! 2.2, "Zondagmiddag"); its top strip has the colour of the avatar's
//! clothes.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pixelplein_protocol::kaartje::{MAX_ZIN_CHARS, day_text};
use pixelplein_protocol::moderatie::BAN_DAYS;
use pixelplein_protocol::{
    AvatarId, ClientMsg, ErrorCode, Flag, GestureKind, Kaartje, ModAction, PLEIN_ID, ReportReason,
    ServerMsg, UserId,
};

use crate::avatar::{AvatarView, Look, body_colour};
use crate::buren::BurenUi;
use crate::chat::{ChatInput, whisper_start};
use crate::editor::gesture_label;
use crate::input::{AvatarClicked, AvatarsClickable, TileClicked};
use crate::melding::Melding;
use crate::moderatie::ModUi;
use crate::net::{Incoming, Outgoing, ServerFlags};
use crate::palette;
use crate::room::{self, GestureChosen, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use crate::uikit::Look as Kit;
use pixelplein_tekst::{Tekst, tekst};

/// Width of the card in logical pixels.
pub const CARD_WIDTH: f32 = 290.0;
/// About the height of a card with every button, to keep it on screen.
const CARD_HEIGHT: f32 = 370.0;
/// Your own card has the actions instead of the buttons for others.
const OWN_CARD_HEIGHT: f32 = 380.0;
/// How far the card sits right of the click.
const OFFSET_X: f32 = 22.0;

/// Whose card is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub avatar: AvatarId,
    pub user: UserId,
    pub name: String,
    /// Een bot: zijn kaartje kan alleen melden.
    pub bot: bool,
}

/// A button that asks "Zeker?" before it acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Block,
    Ban,
    Everywhere,
}

/// Which buttons the card shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shown {
    pub ask_buur: bool,
    pub message: bool,
    pub whisper: bool,
    pub ruil: bool,
    pub report: bool,
    /// Blokkeren, of deblokkeren als ze al geblokkeerd zijn.
    pub block: bool,
    pub mute: bool,
    pub kick: bool,
    pub ban: bool,
    pub everywhere: bool,
    pub edit_zin: bool,
    /// Een pluim geven, op het kaartje van een ander.
    pub pluim: bool,
    /// The actions, on your own card.
    pub gestures: bool,
}

/// The card and what it knows.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct KaartjeUi {
    pub target: Option<Target>,
    /// What the server told about them; `None` while waiting.
    pub kaartje: Option<Kaartje>,
    /// Where the click was, in logical pixels from the top left.
    pub at: Vec2,
    /// Choosing a reason to report them.
    pub reporting: bool,
    pub confirm: Option<Confirm>,
    /// We asked them to be our Buur from this card.
    pub asked_buur: bool,
    /// Writing our own zin.
    pub editing: bool,
    pub zin: String,
    pub message: String,
    /// "Fluister" was clicked: the name to whisper to in the chat bar.
    pub whisper: Option<String>,
}

impl KaartjeUi {
    pub fn open(&self) -> bool {
        self.target.is_some()
    }

    /// Opens the card of `avatar`, clicked at `at`, and asks the server
    /// for it.
    /// Een bot heeft geen account: zijn kaartje vraagt niets aan de
    /// server en laat alleen melden zien.
    pub fn show(&mut self, avatar: AvatarId, at: Vec2, mods: &ModUi) -> Option<ClientMsg> {
        if let Some(bot) = mods.bots.iter().find(|p| p.avatar == avatar) {
            *self = Self {
                target: Some(Target {
                    avatar,
                    user: bot.user,
                    name: bot.name.clone(),
                    bot: true,
                }),
                at,
                ..Self::default()
            };
            return None;
        }
        let person = mods.people.iter().find(|p| p.avatar == avatar)?;
        let same = self.target.as_ref().is_some_and(|t| t.user == person.user);
        let kaartje = if same { self.kaartje.take() } else { None };
        *self = Self {
            target: Some(Target {
                avatar,
                user: person.user,
                name: person.name.clone(),
                bot: false,
            }),
            kaartje,
            at,
            ..Self::default()
        };
        Some(ClientMsg::Kaartje { user: person.user })
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    fn is_mine(&self, mods: &ModUi) -> bool {
        self.target
            .as_ref()
            .is_some_and(|t| Some(t.user) == mods.me)
    }

    /// Which buttons to show, from what the Mensen panel and the Buren
    /// list know.
    pub fn shown(&self, mods: &ModUi, buren: &BurenUi) -> Shown {
        let Some(target) = &self.target else {
            return Shown::default();
        };
        if target.bot {
            return Shown {
                report: true,
                ..Shown::default()
            };
        }
        let other = Some(target.user) != mods.me;
        let account = self.kaartje.is_some();
        let buur = buren.list.iter().any(|b| b.user == target.user);
        let owner = mods.room.owner.as_deref() == Some(target.name.as_str());
        let touchable = other && mods.moderator() && !owner;
        // Wie geblokkeerd is, krijgt niets meer van ons.
        let open = other && !buren.is_blocked(target.user);
        Shown {
            ask_buur: open && buren.member && account && !buur,
            message: open && buur,
            whisper: open,
            ruil: open && buren.member && account,
            report: other,
            block: other && buren.member && account,
            mute: touchable,
            kick: touchable && mods.room.id != PLEIN_ID,
            ban: touchable && mods.room.owner.is_some(),
            everywhere: other && mods.admin,
            edit_zin: !other && buren.member && account,
            pluim: open && buren.member && account,
            gestures: !other,
        }
    }

    /// Takes in a message from the server.
    pub fn receive(&mut self, msg: &ServerMsg) {
        let Some(target) = &self.target else {
            return;
        };
        match msg {
            ServerMsg::Kaartje { kaartje } if kaartje.user == target.user => {
                if self.editing {
                    self.editing = false;
                    self.message = Tekst::ZinStaatErop.tekst().to_owned();
                }
                self.kaartje = Some(kaartje.clone());
            }
            ServerMsg::Error {
                code:
                    ErrorCode::UnknownPlayer
                    | ErrorCode::BadSettings
                    | ErrorCode::RateLimited
                    | ErrorCode::BadTarget
                    | ErrorCode::NotLoggedIn,
                message,
            } => self.message.clone_from(message),
            ServerMsg::AvatarLeft { id } if *id == target.avatar => self.close(),
            ServerMsg::RoomSnapshot { .. } | ServerMsg::Welcome { .. } => self.close(),
            _ => {}
        }
    }

    /// What a click on `action` does. Mute changes the Mensen panel's
    /// list of who we muted, and "Chat" opens the chat window with them.
    pub fn press(
        &mut self,
        action: KaartjeButton,
        mods: &mut ModUi,
        buren: &mut BurenUi,
    ) -> Option<ClientMsg> {
        let confirm = self.confirm.take();
        let target = self.target.clone()?;
        match action {
            KaartjeButton::Close => {
                self.close();
                None
            }
            KaartjeButton::AskBuur => {
                if self.asked_buur {
                    return None;
                }
                self.asked_buur = true;
                Some(ClientMsg::AskBuur { name: target.name })
            }
            KaartjeButton::Message => {
                buren.open_chat(target.user.0);
                self.close();
                None
            }
            KaartjeButton::Whisper => {
                self.whisper = Some(target.name);
                self.target = None;
                None
            }
            KaartjeButton::Ruil => {
                self.message = tekst!(GevraagdWilRuilen, name = target.name);
                Some(ClientMsg::RuilAsk { user: target.user })
            }
            KaartjeButton::Report => {
                self.reporting = !self.reporting;
                None
            }
            KaartjeButton::Reason(reason) => {
                self.reporting = false;
                self.message = Tekst::MeldingVersturen.tekst().to_owned();
                Some(ClientMsg::Report {
                    avatar: target.avatar,
                    reason,
                })
            }
            KaartjeButton::Block => {
                if buren.is_blocked(target.user) {
                    self.message = tekst!(GedeblokkeerdNaam, name = target.name);
                    Some(ClientMsg::Unblock { user: target.user })
                } else if confirm == Some(Confirm::Block) {
                    self.reporting = false;
                    self.message = Tekst::Geblokkeerd.tekst().to_owned();
                    Some(ClientMsg::Block { user: target.user })
                } else {
                    self.confirm = Some(Confirm::Block);
                    None
                }
            }
            KaartjeButton::Mute => {
                let avatar = target.avatar;
                let action = if mods.muted.remove(&avatar) {
                    ModAction::Unmute
                } else {
                    mods.muted.insert(avatar);
                    ModAction::Mute
                };
                Some(ClientMsg::Moderate { avatar, action })
            }
            KaartjeButton::Kick => {
                self.close();
                Some(ClientMsg::Moderate {
                    avatar: target.avatar,
                    action: ModAction::Kick,
                })
            }
            KaartjeButton::Ban => {
                if confirm == Some(Confirm::Ban) {
                    self.close();
                    Some(ClientMsg::Moderate {
                        avatar: target.avatar,
                        action: ModAction::Ban,
                    })
                } else {
                    self.confirm = Some(Confirm::Ban);
                    None
                }
            }
            KaartjeButton::Everywhere => {
                if confirm == Some(Confirm::Everywhere) {
                    self.close();
                    Some(ClientMsg::GlobalBan {
                        user: target.user,
                        days: BAN_DAYS,
                    })
                } else {
                    self.confirm = Some(Confirm::Everywhere);
                    None
                }
            }
            KaartjeButton::Pluim => {
                let kaartje = self.kaartje.as_ref()?;
                if kaartje.pluim_gegeven || kaartje.pluimen_over == 0 {
                    return None;
                }
                self.message = tekst!(PluimVoor, name = target.name);
                Some(ClientMsg::GeefPluim { user: target.user })
            }
            // Sent as a GestureChosen by `press_buttons`.
            KaartjeButton::Gesture(_) => None,
            KaartjeButton::EditZin => {
                if self.editing {
                    return self.save_zin();
                }
                self.editing = true;
                self.message.clear();
                self.zin = self
                    .kaartje
                    .as_ref()
                    .map(|k| k.zin.clone())
                    .unwrap_or_default();
                None
            }
        }
    }

    fn save_zin(&mut self) -> Option<ClientMsg> {
        self.message = Tekst::EvenOpslaan.tekst().to_owned();
        Some(ClientMsg::SetZin {
            zin: self.zin.trim().to_owned(),
        })
    }

    /// Applies one key press while writing the zin.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> Option<ClientMsg> {
        match key {
            Key::Enter => return self.save_zin(),
            Key::Escape => {
                self.editing = false;
                self.message.clear();
            }
            Key::Backspace => {
                self.zin.pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && self.zin.chars().count() < MAX_ZIN_CHARS {
                        self.zin.push(c);
                    }
                }
            }
        }
        None
    }

    /// The lines under the name: the zin, since when and the plekken.
    pub fn lines(&self, mods: &ModUi) -> (String, String) {
        if self.editing {
            return (
                format!("{}|", self.zin),
                Tekst::EnterBewaartEscStopt.tekst().to_owned(),
            );
        }
        if self.target.as_ref().is_some_and(|t| t.bot) {
            return (Tekst::BotKaartje.tekst().to_owned(), String::new());
        }
        let Some(kaartje) = &self.kaartje else {
            return (Tekst::EvenKijken.tekst().to_owned(), String::new());
        };
        let zin = if !kaartje.zin.is_empty() {
            format!("\"{}\"", kaartje.zin)
        } else if self.is_mine(mods) {
            Tekst::GeenEigenZinSchrijf.tekst().to_owned()
        } else {
            Tekst::GeenEigenZin.tekst().to_owned()
        };
        let plekken = match kaartje.plekken {
            0 => Tekst::GeenEigenPlek.tekst().to_owned(),
            1 => Tekst::EenPlek.tekst().to_owned(),
            n => tekst!(PlekkenAantal, n),
        };
        let pluimen = match kaartje.pluimen {
            0 => Tekst::GeenPluimen.tekst().to_owned(),
            1 => Tekst::EenPluim.tekst().to_owned(),
            n => tekst!(PluimenAantal, n),
        };
        let since = tekst!(OpPixelpleinSinds, day = day_text(kaartje.since));
        let about = tekst!(KaartjeOver, since, plekken, pluimen);
        (zin, about)
    }
}

impl KaartjeUi {
    /// Wat de knop voor een pluim zegt.
    pub fn pluim_label(&self) -> String {
        match &self.kaartje {
            Some(k) if k.pluim_gegeven => Tekst::PluimGegeven.tekst().to_owned(),
            Some(k) if k.pluimen_over == 0 => Tekst::GeenPluimenMeer.tekst().to_owned(),
            Some(k) => tekst!(PluimGeven, over = k.pluimen_over),
            None => String::new(),
        }
    }

    /// Of de knop voor een pluim nu iets doet.
    fn pluim_kan(&self) -> bool {
        self.kaartje
            .as_ref()
            .is_some_and(|k| !k.pluim_gegeven && k.pluimen_over > 0)
    }
}

/// The buttons of the card.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum KaartjeButton {
    Close,
    AskBuur,
    Message,
    Whisper,
    Ruil,
    Report,
    Reason(ReportReason),
    Block,
    Mute,
    Kick,
    Ban,
    Everywhere,
    EditZin,
    /// Geef een pluim.
    Pluim,
    /// An action of your own avatar, on your own card.
    Gesture(GestureKind),
}

/// The parts of the card that move, colour and show.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Card,
    Strip,
    Gestures,
    Reasons,
    Moderation,
    Message,
}

/// Texts that change.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Name,
    Role,
    Zin,
    About,
    AskBuur,
    Block,
    Mute,
    Ban,
    Everywhere,
    EditZin,
    Pluim,
    Message,
}

pub struct KaartjePlugin;

impl Plugin for KaartjePlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<AvatarClicked>()
            .add_message::<TileClicked>()
            .init_resource::<KaartjeUi>()
            .init_resource::<ModUi>()
            .init_resource::<BurenUi>()
            .insert_resource(AvatarsClickable)
            .add_systems(Startup, spawn_card)
            .add_systems(
                Update,
                (receive, open_on_click, press_buttons, type_zin)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_card, colour_buttons).in_set(room::RoomSystems::Views),
            );
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

/// A button from the kit; [`colour_buttons`] makes it [`Kit::Danger`]
/// while it asks "zeker?" and lights it up ([`On`](crate::uikit::On))
/// while what it opened is open.
fn face(action: KaartjeButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Kit::Button,
        Node {
            width: Val::Px(width),
            height: Val::Px(crate::uikit::BUTTON_HEIGHT),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
    )
}

fn button(label: &str, action: KaartjeButton, width: f32) -> impl Bundle {
    (
        face(action, width),
        children![(text(label, 14.0, palette::INK), crate::uikit::Label)],
    )
}

fn labelled_button(action: KaartjeButton, label: Label, width: f32) -> impl Bundle {
    (
        face(action, width),
        children![(label, text("", 14.0, palette::INK), crate::uikit::Label)],
    )
}

fn row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(GAP),
        row_gap: Val::Px(GAP),
        ..default()
    }
}

/// Room between buttons.
const GAP: f32 = 6.0;
/// The width inside the card.
const INNER: f32 = CARD_WIDTH - 2.0 * crate::uikit::WINDOW_EDGE;
/// Two buttons side by side fill the card.
const HALF: f32 = (INNER - GAP) / 2.0;
/// Three buttons side by side fill a section in the card (12 padding
/// and a 2 pixel rim on each side).
const THIRD: f32 = (INNER - 28.0 - 2.0 * GAP) / 3.0;

fn spawn_card(mut commands: Commands) {
    let pad = Val::Px(crate::uikit::WINDOW_PADDING);
    commands
        .spawn((
            Part::Card,
            Solid,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: Val::Px(CARD_WIDTH),
                ..default()
            },
        ))
        .with_children(|card| {
            // A window from the kit, with the strip as its title bar.
            card.spawn((
                Kit::Panel,
                Node {
                    display: Display::Flex,
                    width: Val::Percent(100.0),
                    row_gap: Val::Px(8.0),
                    ..crate::uikit::window_node(CARD_WIDTH)
                },
            ))
            .with_children(|body| {
                // The title bar in the colour of their clothes, with the name.
                body.spawn((
                    Part::Strip,
                    Kit::TitleBar(crate::uikit::Accent::Orange),
                    crate::uikit::BarColour(palette::ACCENT),
                    Node {
                        margin: UiRect {
                            left: -pad,
                            right: -pad,
                            top: -pad,
                            bottom: Val::ZERO,
                        },
                        padding: UiRect::new(pad, Val::Px(10.0), Val::Px(6.0), Val::Px(8.0)),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        ..default()
                    },
                ))
                .with_children(|strip| {
                    strip
                        .spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_shrink: 1.0,
                            ..default()
                        })
                        .with_children(|names| {
                            names.spawn((Label::Name, crate::uikit::heading("", 20.0)));
                            names.spawn((Label::Role, crate::uikit::bold("", 12.0, palette::INK)));
                        });
                    strip.spawn((crate::uikit::close_button(), KaartjeButton::Close));
                });
                body.spawn((
                    Label::Zin,
                    text("", 14.0, palette::INK),
                    Node {
                        max_width: Val::Px(INNER),
                        ..default()
                    },
                ));
                body.spawn((Label::About, text("", 12.0, crate::uikit::MUTED)));
                body.spawn(row()).with_children(|r| {
                    r.spawn(labelled_button(KaartjeButton::Pluim, Label::Pluim, INNER));
                    r.spawn(labelled_button(
                        KaartjeButton::EditZin,
                        Label::EditZin,
                        INNER,
                    ));
                    r.spawn(labelled_button(
                        KaartjeButton::AskBuur,
                        Label::AskBuur,
                        HALF,
                    ));
                    r.spawn(button(Tekst::Chat.tekst(), KaartjeButton::Message, HALF));
                    r.spawn(button(
                        Tekst::Fluister.tekst(),
                        KaartjeButton::Whisper,
                        HALF,
                    ));
                    r.spawn(button(Tekst::Ruil.tekst(), KaartjeButton::Ruil, HALF));
                    r.spawn(button(Tekst::Meld.tekst(), KaartjeButton::Report, HALF));
                    r.spawn(labelled_button(KaartjeButton::Block, Label::Block, HALF));
                });
                body.spawn((Part::Gestures, crate::uikit::section()))
                    .with_children(|g| {
                        g.spawn(crate::uikit::field_label(Tekst::Acties.tekst()));
                        g.spawn(row()).with_children(|r| {
                            for kind in GestureKind::ALL {
                                r.spawn(button(
                                    gesture_label(kind),
                                    KaartjeButton::Gesture(kind),
                                    THIRD,
                                ));
                            }
                        });
                    });
                body.spawn((Part::Reasons, row())).with_children(|r| {
                    for reason in ReportReason::ALL {
                        r.spawn(button(reason.label(), KaartjeButton::Reason(reason), HALF));
                    }
                });
                body.spawn((Part::Moderation, row())).with_children(|r| {
                    r.spawn(labelled_button(KaartjeButton::Mute, Label::Mute, HALF));
                    r.spawn(button(Tekst::StuurWeg.tekst(), KaartjeButton::Kick, HALF));
                    r.spawn(labelled_button(KaartjeButton::Ban, Label::Ban, HALF));
                    r.spawn(labelled_button(
                        KaartjeButton::Everywhere,
                        Label::Everywhere,
                        HALF,
                    ));
                });
                body.spawn((
                    Part::Message,
                    Label::Message,
                    text("", 12.0, crate::uikit::MUTED),
                    Node {
                        max_width: Val::Px(INNER),
                        ..default()
                    },
                ));
            });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<KaartjeUi>) {
    for Incoming(msg) in incoming.read() {
        if ui.open() {
            ui.receive(msg);
        }
    }
}

fn open_on_click(
    mut clicks: MessageReader<AvatarClicked>,
    mut floor: MessageReader<TileClicked>,
    mods: Res<ModUi>,
    mut ui: ResMut<KaartjeUi>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    // Walking somewhere else puts the card away.
    if floor.read().count() > 0 && ui.open() && !ui.editing {
        ui.close();
    }
    for click in clicks.read() {
        if let Some(msg) = ui.show(AvatarId(click.id), click.cursor, &mods) {
            outgoing.write(Outgoing(msg));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&KaartjeButton>,
    mut ui: ResMut<KaartjeUi>,
    mut mods: ResMut<ModUi>,
    mut buren: ResMut<BurenUi>,
    mut outgoing: MessageWriter<Outgoing>,
    mut meldingen: MessageWriter<Melding>,
    chat: Option<ResMut<ChatInput>>,
    mut gestures: MessageWriter<GestureChosen>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        // An action goes the same way as one from the actions menu.
        if let KaartjeButton::Gesture(kind) = *action {
            gestures.write(GestureChosen(kind));
            continue;
        }
        if let Some(msg) = ui.press(*action, &mut mods, &mut buren) {
            if let ClientMsg::RuilAsk { .. } = msg {
                meldingen.write(Melding::info(ui.message.clone()));
            }
            outgoing.write(Outgoing(msg));
        }
    }
    // "Fluister" puts `@naam ` in the chat bar.
    if let Some(name) = ui.whisper.take() {
        ui.close();
        if let Some(mut chat) = chat {
            chat.0 = whisper_start(&name);
        }
    }
}

fn type_zin(
    mut keys: MessageReader<KeyboardInput>,
    mut ui: ResMut<KaartjeUi>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let typing = ui.open() && ui.editing;
    if taken.kaartje != typing {
        taken.kaartje = typing;
    }
    if !typing {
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show_card(
    ui: Res<KaartjeUi>,
    mods: Res<ModUi>,
    buren: Res<BurenUi>,
    windows: Query<&Window, With<PrimaryWindow>>,
    avatars: Query<(&AvatarView, &Look)>,
    mut nodes: Query<
        (&mut Node, Option<&Part>, Option<&KaartjeButton>),
        Or<(With<Part>, With<KaartjeButton>)>,
    >,
    mut strips: Query<(&Part, &mut crate::uikit::BarColour)>,
    mut labels: Query<(&Label, &mut Text)>,
    flags: Option<Res<ServerFlags>>,
) {
    let flags_changed = flags.as_ref().is_some_and(|f| f.is_changed());
    if !ui.is_changed() && !mods.is_changed() && !buren.is_changed() && !flags_changed {
        return;
    }
    let mut shown = ui.shown(&mods, &buren);
    // Met de flag uit is de knop weg; het totaal blijft op het kaartje.
    shown.pluim &= flags.is_none_or(|f| f.aan(Flag::Pluimen));
    let window = windows
        .single()
        .map_or(Vec2::new(1280.0, 720.0), |w| w.size());
    let left = (ui.at.x + OFFSET_X)
        .min(window.x - CARD_WIDTH - 12.0)
        .max(8.0);
    let top = (ui.at.y - 70.0)
        .min(
            window.y
                - if shown.gestures {
                    OWN_CARD_HEIGHT
                } else {
                    CARD_HEIGHT
                }
                - 64.0,
        )
        .max(52.0);
    for (mut node, part, action) in &mut nodes {
        let display = match (part, action) {
            (Some(Part::Card), _) => {
                node.left = Val::Px(left);
                node.top = Val::Px(top);
                displayed(ui.open())
            }
            (Some(Part::Strip), _) => continue,
            (Some(Part::Gestures), _) => displayed(shown.gestures),
            (Some(Part::Reasons), _) => displayed(ui.reporting && shown.report),
            (Some(Part::Moderation), _) => {
                displayed(shown.mute || shown.kick || shown.ban || shown.everywhere)
            }
            (Some(Part::Message), _) => displayed(!ui.message.is_empty()),
            (None, Some(KaartjeButton::AskBuur)) => displayed(shown.ask_buur),
            (None, Some(KaartjeButton::Message)) => displayed(shown.message),
            (None, Some(KaartjeButton::Whisper)) => displayed(shown.whisper),
            (None, Some(KaartjeButton::Ruil)) => displayed(shown.ruil),
            (None, Some(KaartjeButton::Report)) => displayed(shown.report),
            (None, Some(KaartjeButton::Block)) => displayed(shown.block),
            (None, Some(KaartjeButton::Mute)) => displayed(shown.mute),
            (None, Some(KaartjeButton::Kick)) => displayed(shown.kick),
            (None, Some(KaartjeButton::Ban)) => displayed(shown.ban),
            (None, Some(KaartjeButton::Everywhere)) => displayed(shown.everywhere),
            (None, Some(KaartjeButton::EditZin)) => displayed(shown.edit_zin),
            (None, Some(KaartjeButton::Pluim)) => displayed(shown.pluim),
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    // The strip takes the colour of their clothes.
    if let Some(target) = &ui.target {
        let colour = avatars
            .iter()
            .find(|(view, _)| view.id == target.avatar.0)
            .map_or(palette::ACCENT, |(_, look)| {
                palette::lighter(body_colour(&look.0), 0.35)
            });
        for (_, mut bar) in strips.iter_mut().filter(|(part, _)| **part == Part::Strip) {
            if bar.0 != colour {
                bar.0 = colour;
            }
        }
    }
    let target = ui.target.as_ref();
    let (zin, about) = ui.lines(&mods);
    let sure = |c: Confirm, label: Tekst| {
        if ui.confirm == Some(c) {
            Tekst::Zeker.tekst().to_owned()
        } else {
            label.tekst().to_owned()
        }
    };
    for (label, mut text) in &mut labels {
        let content = match label {
            Label::Name => target.map(|t| t.name.clone()).unwrap_or_default(),
            Label::Role => match target {
                Some(t) if Some(t.user) == mods.me => Tekst::DitBenJij.tekst().to_owned(),
                Some(t) if mods.room.owner.as_deref() == Some(t.name.as_str()) => {
                    Tekst::EigenaarDezePlek.tekst().to_owned()
                }
                Some(t) if buren.is_blocked(t.user) => Tekst::Geblokkeerd.tekst().to_owned(),
                Some(t) if buren.list.iter().any(|b| b.user == t.user) => {
                    Tekst::JeVriend.tekst().to_owned()
                }
                _ => String::new(),
            },
            Label::Zin => zin.clone(),
            Label::About => about.clone(),
            Label::AskBuur => if ui.asked_buur {
                Tekst::Gevraagd
            } else {
                Tekst::VriendVragen
            }
            .tekst()
            .to_owned(),
            Label::Mute => match target {
                Some(t) if mods.muted.contains(&t.avatar) => Tekst::LaatPraten.tekst().to_owned(),
                _ => Tekst::Demp.tekst().to_owned(),
            },
            Label::Block => match target {
                Some(t) if buren.is_blocked(t.user) => Tekst::Deblokkeer.tekst().to_owned(),
                _ => sure(Confirm::Block, Tekst::Blokkeer),
            },
            Label::Ban => sure(Confirm::Ban, Tekst::BanUitPlek),
            Label::Everywhere => sure(Confirm::Everywhere, Tekst::BanOveral),
            Label::EditZin => if ui.editing {
                Tekst::BewaarZin
            } else {
                Tekst::ZinAanpassen
            }
            .tekst()
            .to_owned(),
            Label::Pluim => ui.pluim_label(),
            Label::Message => ui.message.clone(),
        };
        if text.0 != content {
            text.0 = content;
        }
    }
}

fn colour_buttons(
    ui: Res<KaartjeUi>,
    mut buttons: Query<(
        &KaartjeButton,
        &mut Kit,
        &mut crate::uikit::On,
        &mut crate::uikit::Off,
    )>,
) {
    for (action, mut look, mut on, mut off) in &mut buttons {
        if *action == KaartjeButton::Close {
            continue;
        }
        let warn = match action {
            KaartjeButton::Block => ui.confirm == Some(Confirm::Block),
            KaartjeButton::Ban => ui.confirm == Some(Confirm::Ban),
            KaartjeButton::Everywhere => ui.confirm == Some(Confirm::Everywhere),
            _ => false,
        };
        let active = match action {
            KaartjeButton::Report => ui.reporting,
            KaartjeButton::EditZin => ui.editing,
            _ => false,
        };
        // Een gegeven pluim kleurt groen; zonder pluimen is de knop dof.
        let pluim_klaar =
            *action == KaartjeButton::Pluim && ui.kaartje.as_ref().is_some_and(|k| k.pluim_gegeven);
        let dof = *action == KaartjeButton::Pluim && !ui.pluim_kan() && !pluim_klaar;
        let want = if warn {
            Kit::Danger
        } else if pluim_klaar {
            Kit::Primary
        } else {
            Kit::Button
        };
        if *look != want {
            *look = want;
        }
        if on.0 != active {
            on.0 = active;
        }
        if off.0 != dof {
            off.0 = dof;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{AvatarState, Buur, PROTOCOL_VERSION, RoomId, RoomInfo, UserInfo};

    fn avatar(id: u32, user: u64, name: &str) -> AvatarState {
        AvatarState {
            id: AvatarId(id),
            user: UserId(user),
            name: name.to_owned(),
            pos: pixelplein_protocol::TilePos::new(0, 0),
            z: 0,
            dir: pixelplein_protocol::Direction::default(),
            gesture: None,
            asleep: false,
            appearance: pixelplein_protocol::Appearance::default(),
            bot: None,
        }
    }

    /// Eva (user 1) in her own plek with Pim (2) and Noor (3).
    fn in_plek(admin: bool, is_owner: bool) -> (ModUi, BurenUi) {
        let mut mods = ModUi::default();
        let mut buren = BurenUi::default();
        let welcome = ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(1),
                name: "Eva".into(),
            },
            protocol: PROTOCOL_VERSION,
            admin,
        };
        mods.receive(&welcome);
        buren.receive(&welcome);
        mods.receive(&ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: RoomId(100),
                name: "Eva's kamer".into(),
                owner: Some("Eva".into()),
                is_owner,
                ..RoomInfo::default()
            },
            layout: String::new(),
            avatars: vec![
                avatar(1, 1, "Eva"),
                avatar(2, 2, "Pim"),
                avatar(3, 3, "Noor"),
            ],
            items: Vec::new(),
        });
        (mods, buren)
    }

    fn pim() -> Kaartje {
        Kaartje {
            user: UserId(2),
            name: "Pim".into(),
            zin: "Bouwt graag doolhoven".into(),
            since: 1_796_752_800,
            plekken: 2,
            pluimen_over: 3,
            ..Kaartje::default()
        }
    }

    #[test]
    fn een_pluim_geven_op_het_kaartje_van_een_ander() {
        let (mut mods, mut buren) = in_plek(false, false);
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(2), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::Kaartje { kaartje: pim() });
        assert!(ui.shown(&mods, &buren).pluim);
        assert_eq!(ui.pluim_label(), "Geef een pluim (3 over)");
        assert_eq!(
            ui.press(KaartjeButton::Pluim, &mut mods, &mut buren),
            Some(ClientMsg::GeefPluim { user: UserId(2) })
        );
        // De server stuurt het kaartje terug met de pluim erop.
        ui.receive(&ServerMsg::Kaartje {
            kaartje: Kaartje {
                pluimen: 1,
                pluim_gegeven: true,
                pluimen_over: 2,
                ..pim()
            },
        });
        assert_eq!(ui.pluim_label(), Tekst::PluimGegeven.tekst());
        assert!(ui.lines(&mods).1.ends_with("2 plekken · 1 pluim"));
        // Nog een klik doet niets.
        assert_eq!(ui.press(KaartjeButton::Pluim, &mut mods, &mut buren), None);

        // Op je eigen kaartje geef je geen pluim.
        ui.show(AvatarId(1), Vec2::ZERO, &mods);
        assert!(!ui.shown(&mods, &buren).pluim);
    }

    #[test]
    fn a_click_asks_for_the_card_and_shows_what_comes_back() {
        let (mods, buren) = in_plek(false, false);
        let mut ui = KaartjeUi::default();
        assert_eq!(
            ui.show(AvatarId(2), Vec2::new(100.0, 200.0), &mods),
            Some(ClientMsg::Kaartje { user: UserId(2) })
        );
        assert_eq!(ui.lines(&mods).0, Tekst::EvenKijken.tekst());
        // Before the answer: whisper and report already work.
        let shown = ui.shown(&mods, &buren);
        assert!(shown.whisper && shown.report && !shown.ruil && !shown.ask_buur);

        ui.receive(&ServerMsg::Kaartje { kaartje: pim() });
        let (zin, about) = ui.lines(&mods);
        assert_eq!(zin, "\"Bouwt graag doolhoven\"");
        assert_eq!(
            about,
            "Op Pixelplein sinds 8 december 2026\n2 plekken · Nog geen pluimen"
        );
        let shown = ui.shown(&mods, &buren);
        assert!(shown.ask_buur && shown.ruil && !shown.message);
        // A visitor does not moderate.
        assert!(!shown.mute && !shown.kick && !shown.ban && !shown.everywhere);
        // Nobody else in the plek: no card for an unknown avatar.
        assert_eq!(ui.show(AvatarId(9), Vec2::ZERO, &mods), None);
    }

    /// Een bot staat niet bij Mensen, maar een klik op hem opent een
    /// kaartje waarop je hem kunt melden, en verder niets.
    #[test]
    fn een_bot_kun_je_melden_vanaf_zijn_kaartje() {
        let (mut mods, mut buren) = in_plek(true, true);
        mods.receive(&ServerMsg::AvatarJoined {
            avatar: AvatarState {
                bot: Some(42),
                ..avatar(7, 0, "Bram (bot)")
            },
        });
        assert!(mods.people.iter().all(|p| p.avatar != AvatarId(7)));
        let mut ui = KaartjeUi::default();
        assert_eq!(ui.show(AvatarId(7), Vec2::ZERO, &mods), None);
        assert!(ui.open());
        assert_eq!(ui.lines(&mods).0, Tekst::BotKaartje.tekst());
        assert_eq!(
            ui.shown(&mods, &buren),
            Shown {
                report: true,
                ..Shown::default()
            }
        );
        ui.press(KaartjeButton::Report, &mut mods, &mut buren);
        assert_eq!(
            ui.press(
                KaartjeButton::Reason(ReportReason::Language),
                &mut mods,
                &mut buren
            ),
            Some(ClientMsg::Report {
                avatar: AvatarId(7),
                reason: ReportReason::Language,
            })
        );
        // Weg uit de plek: geen kaartje meer.
        mods.receive(&ServerMsg::AvatarLeft { id: AvatarId(7) });
        assert_eq!(ui.show(AvatarId(7), Vec2::ZERO, &mods), None);
        ui.close();
        assert!(!ui.open());
    }

    #[test]
    fn a_vriend_gets_a_chat_button_that_opens_the_chat_window() {
        let (mut mods, mut buren) = in_plek(false, false);
        buren.receive(&ServerMsg::BuurChanged {
            buur: Buur {
                user: UserId(2),
                name: "Pim".into(),
                online: true,
                place: None,
            },
        });
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(2), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::Kaartje { kaartje: pim() });
        let shown = ui.shown(&mods, &buren);
        assert!(shown.message && !shown.ask_buur);
        assert_eq!(
            ui.press(KaartjeButton::Message, &mut mods, &mut buren),
            None
        );
        assert_eq!(buren.windows, [2]);
        assert!(!ui.open());
    }

    #[test]
    fn blokkeren_vraagt_eerst_zeker_en_verbergt_dan_de_knoppen() {
        let (mut mods, mut buren) = in_plek(false, false);
        buren.receive(&ServerMsg::BuurChanged {
            buur: Buur {
                user: UserId(2),
                name: "Pim".into(),
                online: true,
                place: None,
            },
        });
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(2), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::Kaartje { kaartje: pim() });
        assert!(ui.shown(&mods, &buren).block);
        // De eerste klik vraagt "Zeker?", de tweede blokkeert.
        assert_eq!(ui.press(KaartjeButton::Block, &mut mods, &mut buren), None);
        assert_eq!(ui.confirm, Some(Confirm::Block));
        assert_eq!(
            ui.press(KaartjeButton::Block, &mut mods, &mut buren),
            Some(ClientMsg::Block { user: UserId(2) })
        );
        // De server haalt Pim uit de Vrienden en zet hem op de lijst.
        buren.receive(&ServerMsg::BuurRemoved { user: UserId(2) });
        buren.receive(&ServerMsg::BlockList {
            players: vec![pixelplein_protocol::BlockedPlayer {
                user: UserId(2),
                name: "Pim".into(),
            }],
        });
        let shown = ui.shown(&mods, &buren);
        assert!(!shown.ask_buur && !shown.message && !shown.whisper && !shown.ruil);
        assert!(shown.report && shown.block);
        // Nog een klik deblokkeert meteen.
        assert_eq!(
            ui.press(KaartjeButton::Block, &mut mods, &mut buren),
            Some(ClientMsg::Unblock { user: UserId(2) })
        );
    }

    #[test]
    fn buttons_send_what_they_say() {
        let (mut mods, mut buren) = in_plek(false, false);
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(2), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::Kaartje { kaartje: pim() });
        assert_eq!(
            ui.press(KaartjeButton::AskBuur, &mut mods, &mut buren),
            Some(ClientMsg::AskBuur { name: "Pim".into() })
        );
        // Once is enough.
        assert_eq!(
            ui.press(KaartjeButton::AskBuur, &mut mods, &mut buren),
            None
        );
        assert_eq!(
            ui.press(KaartjeButton::Ruil, &mut mods, &mut buren),
            Some(ClientMsg::RuilAsk { user: UserId(2) })
        );
        assert_eq!(ui.press(KaartjeButton::Report, &mut mods, &mut buren), None);
        assert!(ui.reporting);
        assert_eq!(
            ui.press(
                KaartjeButton::Reason(ReportReason::Spam),
                &mut mods,
                &mut buren
            ),
            Some(ClientMsg::Report {
                avatar: AvatarId(2),
                reason: ReportReason::Spam
            })
        );
        assert_eq!(
            ui.press(KaartjeButton::Whisper, &mut mods, &mut buren),
            None
        );
        assert_eq!(ui.whisper.as_deref(), Some("Pim"));
    }

    #[test]
    fn the_owner_mutes_and_bans_after_a_second_click() {
        let (mut mods, mut buren) = in_plek(true, true);
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(2), Vec2::ZERO, &mods);
        let shown = ui.shown(&mods, &buren);
        assert!(shown.mute && shown.kick && shown.ban && shown.everywhere);
        assert_eq!(
            ui.press(KaartjeButton::Mute, &mut mods, &mut buren),
            Some(ClientMsg::Moderate {
                avatar: AvatarId(2),
                action: ModAction::Mute
            })
        );
        assert!(mods.muted.contains(&AvatarId(2)));
        assert_eq!(ui.press(KaartjeButton::Ban, &mut mods, &mut buren), None);
        assert_eq!(ui.confirm, Some(Confirm::Ban));
        assert_eq!(
            ui.press(KaartjeButton::Ban, &mut mods, &mut buren),
            Some(ClientMsg::Moderate {
                avatar: AvatarId(2),
                action: ModAction::Ban
            })
        );
        assert!(!ui.open());

        // The owner's own card has none of that, but a zin to write and
        // the actions.
        ui.show(AvatarId(1), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::Kaartje {
            kaartje: Kaartje {
                user: UserId(1),
                name: "Eva".into(),
                ..Kaartje::default()
            },
        });
        let shown = ui.shown(&mods, &buren);
        assert_eq!(
            shown,
            Shown {
                edit_zin: true,
                gestures: true,
                ..Shown::default()
            }
        );
        // An action leaves the card open, to pick another.
        assert_eq!(
            ui.press(
                KaartjeButton::Gesture(GestureKind::Wave),
                &mut mods,
                &mut buren
            ),
            None
        );
        assert!(ui.open());
    }

    #[test]
    fn writing_your_own_zin() {
        let (mut mods, mut buren) = in_plek(false, false);
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(1), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::Kaartje {
            kaartje: Kaartje {
                user: UserId(1),
                name: "Eva".into(),
                ..Kaartje::default()
            },
        });
        assert_eq!(ui.lines(&mods).0, "Nog geen eigen zin. Schrijf er een!");
        assert_eq!(
            ui.press(KaartjeButton::EditZin, &mut mods, &mut buren),
            None
        );
        assert!(ui.editing);
        for c in ["H", "o", "i", "!"] {
            ui.key(&Key::Character(c.into()), Some(c));
        }
        ui.key(&Key::Backspace, None);
        assert_eq!(ui.lines(&mods).0, "Hoi|");
        assert_eq!(
            ui.key(&Key::Enter, None),
            Some(ClientMsg::SetZin { zin: "Hoi".into() })
        );
        ui.receive(&ServerMsg::Kaartje {
            kaartje: Kaartje {
                user: UserId(1),
                name: "Eva".into(),
                zin: "Hoi".into(),
                ..Kaartje::default()
            },
        });
        assert!(!ui.editing);
        assert_eq!(ui.lines(&mods).0, "\"Hoi\"");
    }

    #[test]
    fn the_card_goes_when_they_leave() {
        let (mods, _) = in_plek(false, false);
        let mut ui = KaartjeUi::default();
        ui.show(AvatarId(2), Vec2::ZERO, &mods);
        ui.receive(&ServerMsg::AvatarLeft { id: AvatarId(3) });
        assert!(ui.open());
        ui.receive(&ServerMsg::AvatarLeft { id: AvatarId(2) });
        assert!(!ui.open());
    }
}

#[cfg(test)]
mod keyboard {
    use super::*;
    use crate::chat::ChatPlugin;
    use bevy::input::keyboard::KeyCode;

    fn press(app: &mut App, c: &str) {
        let window = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: Key::Character(c.into()),
            state: ButtonState::Pressed,
            text: Some(c.into()),
            repeat: false,
            window,
        });
        app.update();
    }

    #[test]
    fn writing_the_zin_keeps_the_keys_from_the_chat() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins((ChatPlugin, KaartjePlugin));
        app.update();
        {
            let mut ui = app.world_mut().resource_mut::<KaartjeUi>();
            ui.target = Some(Target {
                avatar: AvatarId(1),
                user: UserId(1),
                name: "Eva".into(),
                bot: false,
            });
            ui.editing = true;
        }
        app.update();
        for c in ["H", "o", "i"] {
            press(&mut app, c);
        }
        assert_eq!(app.world().resource::<KaartjeUi>().zin, "Hoi");
        assert_eq!(app.world().resource::<ChatInput>().0, "");
    }
}
