//! Het venster Dieren en het kaartje van een dier.
//!
//! De knop **Dieren** (een pootje) in de werkbalk opent een venster met
//! twee tabs: **Mijn dieren**, waar je een dier meeneemt of thuislaat en
//! ziet hoe het gaat, en **Kopen**, waar je een hond of kat kiest, een
//! kleur en een naam. Een klik op een dier in de plek opent zijn kaartje:
//! iedereen kan het aaien; de baas voert het en geeft het commando's.
//! Alleen online.

use std::collections::BTreeMap;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pixelplein_protocol::dier::{
    Commando, DIER_KLEUREN, DierLook, DierState, Huisdier, MAX_DIER_NAAM, Soort, VOER_PER_KEER,
    Voer, Voerbak, clean_naam, volgend_niveau,
};
use pixelplein_protocol::{ClientMsg, Direction, ErrorCode, RoomId, ServerMsg, UserId};

use crate::dier::{DierFrame, Kant, dier_shape, vacht};
use crate::dieren::RoomDieren;
use crate::icoon::{paint_window, pixel_image};
use crate::net::{Incoming, Outgoing};
use crate::room::{self, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use crate::uikit::{self, Accent, Look, On, PixelIcon};
use pixelplein_tekst::{Tekst, tekst};

/// Dieren tegelijk in de lijst.
pub const RIJEN: usize = 5;

const BREED: f32 = 470.0;
const KAART_BREED: f32 = 260.0;
const KAART_HOOG: f32 = 300.0;

pub use crate::input::DierClicked;

/// De tabs van het venster.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Mijn,
    Kopen,
}

/// Het venster, het kaartje en wat ze weten.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct DierenUi {
    pub me: Option<UserId>,
    pub open: bool,
    /// Het venster ging deze frame open: sluit de andere.
    pub just_opened: bool,
    pub tab: Tab,
    /// Onze dieren, oudste eerst.
    pub dieren: Vec<Huisdier>,
    pub page: usize,
    /// Wat we willen kopen.
    pub soort: Soort,
    /// Het ras binnen de soort (0 is het gewone).
    pub ras: u8,
    pub kleur: u8,
    pub naam: String,
    /// De aankoop waar we op wachten.
    pub koop: Option<u32>,
    pub next_key: u32,
    pub message: String,
    /// Het dier waarvan het kaartje open is, en waar geklikt werd.
    pub kaart: Option<u64>,
    pub kaart_at: Vec2,
    /// De plek waar we zijn, als die van ons is: daar kan een dier wonen.
    pub eigen_plek: Option<RoomId>,
    /// Wat er in onze voerbak zit.
    pub voerbak: Voerbak,
    /// Of voer te koop is (flag `dierenvoer`); uit is voeren gratis.
    pub voer_aan: bool,
    /// De voeraankoop waar we op wachten.
    pub voer_koop: Option<u32>,
    /// Of paarden aan staan (flag `paarden`).
    pub paarden_aan: bool,
    /// De dieren in de plek waar iemand op rijdt.
    pub bereden: std::collections::BTreeSet<u64>,
}

impl Default for DierenUi {
    fn default() -> Self {
        Self {
            me: None,
            open: false,
            just_opened: false,
            tab: Tab::Mijn,
            dieren: Vec::new(),
            page: 0,
            soort: Soort::Hond,
            ras: 0,
            kleur: 0,
            naam: String::new(),
            koop: None,
            // Elke start andere sleutels, zodat een herstart van de pagina
            // geen oude aankoop terugkrijgt.
            next_key: crate::random_below(1 << 30) << 1,
            message: String::new(),
            kaart: None,
            kaart_at: Vec2::ZERO,
            eigen_plek: None,
            voerbak: Voerbak::default(),
            voer_aan: true,
            voer_koop: None,
            paarden_aan: false,
            bereden: std::collections::BTreeSet::new(),
        }
    }
}

/// De knoppen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DierenButton {
    Toggle,
    Close,
    Tab(Tab),
    Soort(Soort),
    Ras(u8),
    Kleur(u8),
    Koop,
    Mee(usize),
    /// Laat het dier op rij `i` wonen in de eigen plek waar we zijn.
    Zet(usize),
    Previous,
    Next,
    KaartClose,
    Aai,
    Voer,
    /// Geef het dier van het kaartje een lekkernij.
    Lekker,
    /// Koop een paar porties voer.
    KoopVoer(Voer),
    /// Stap op het paard van het kaartje, of eraf.
    Rij,
    Commando(Commando),
}

impl DierenUi {
    /// Het dier op rij `i` van deze bladzijde.
    pub fn rij(&self, i: usize) -> Option<&Huisdier> {
        self.dieren.get(self.page + i)
    }

    /// Wat we nu willen kopen.
    pub fn look(&self) -> DierLook {
        DierLook {
            soort: self.soort,
            kleur: self.kleur,
            ras: self.ras,
        }
    }

    /// Of `dier` (in de plek) van ons is.
    pub fn is_mijn(&self, dier: &DierState) -> bool {
        Some(dier.baas) == self.me
    }

    /// Hoe het met ons dier `id` gaat, als we het hebben.
    pub fn eigen(&self, id: u64) -> Option<&Huisdier> {
        self.dieren.iter().find(|d| d.id == id)
    }

    /// Of `msg` hier iets verandert.
    pub fn cares(msg: &ServerMsg) -> bool {
        matches!(
            msg,
            ServerMsg::Welcome { .. }
                | ServerMsg::Flags { .. }
                | ServerMsg::RoomSnapshot { .. }
                | ServerMsg::Dieren { .. }
                | ServerMsg::DierBought { .. }
                | ServerMsg::DierUpdated { .. }
                | ServerMsg::DierLeft { .. }
                | ServerMsg::Voerbak { .. }
                | ServerMsg::DierJoined { .. }
                | ServerMsg::DierRijder { .. }
                | ServerMsg::Error { .. }
        )
    }

    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::Welcome { user, .. } => self.me = Some(user.id),
            // Huisdieren uit: venster en kaartje dicht.
            ServerMsg::Flags { aan } => {
                let flags = pixelplein_protocol::ActieveFlags::uit_keys(aan);
                if !flags.aan(pixelplein_protocol::Flag::Huisdieren) {
                    self.open = false;
                    self.kaart = None;
                }
                self.voer_aan = flags.aan(pixelplein_protocol::Flag::Dierenvoer);
                self.paarden_aan = flags.aan(pixelplein_protocol::Flag::Paarden);
            }
            ServerMsg::DierJoined { dier } => {
                if dier.rijder.is_some() {
                    self.bereden.insert(dier.id);
                } else {
                    self.bereden.remove(&dier.id);
                }
            }
            ServerMsg::DierRijder { id, rijder } => {
                if rijder.is_some() {
                    self.bereden.insert(*id);
                } else {
                    self.bereden.remove(id);
                }
            }
            ServerMsg::Voerbak { voerbak } => {
                self.voerbak = *voerbak;
                if self.voer_koop.take().is_some() {
                    self.message = tekst!(
                        VoerGekocht,
                        brokjes = voerbak.brokjes,
                        lekkernij = voerbak.lekkernij
                    );
                }
            }
            ServerMsg::Error { message, .. } if self.voer_koop.is_some() => {
                self.voer_koop = None;
                self.message.clone_from(message);
            }
            ServerMsg::RoomSnapshot { room, .. } => {
                self.kaart = None;
                self.bereden.clear();
                self.eigen_plek = (room.is_owner && room.owner.is_some()).then_some(room.id);
            }
            ServerMsg::DierLeft { id } if self.kaart == Some(*id) => self.kaart = None,
            ServerMsg::Dieren { dieren } => {
                self.dieren.clone_from(dieren);
                if self.page >= self.dieren.len() {
                    self.page = 0;
                }
                if self.koop.is_none() {
                    self.message.clear();
                }
            }
            ServerMsg::DierBought { key, dier } => {
                if !self.dieren.iter().any(|d| d.id == dier.id) {
                    self.dieren.push(dier.clone());
                }
                if self.koop == Some(*key) {
                    self.koop = None;
                    self.naam.clear();
                    self.tab = Tab::Mijn;
                    self.page = self.dieren.len().saturating_sub(1) / RIJEN * RIJEN;
                    self.message = tekst!(DierIsVanJou, name = dier.naam);
                }
            }
            ServerMsg::DierUpdated { dier } => {
                if let Some(d) = self.dieren.iter_mut().find(|d| d.id == dier.id) {
                    *d = dier.clone();
                }
            }
            ServerMsg::Error { code, message } if self.koop.is_some() => {
                if matches!(
                    code,
                    ErrorCode::NotEnoughKnopen
                        | ErrorCode::NotForSale
                        | ErrorCode::BadChat
                        | ErrorCode::RateLimited
                        | ErrorCode::NotLoggedIn
                        | ErrorCode::Internal
                ) {
                    self.koop = None;
                    self.message.clone_from(message);
                }
            }
            _ => {}
        }
    }

    fn kopen(&mut self) -> Option<ClientMsg> {
        if self.koop.is_some() {
            return None;
        }
        let Some(naam) = clean_naam(&self.naam) else {
            self.message = Tekst::DierNaamKan.tekst().to_owned();
            return None;
        };
        let key = self.next_key;
        self.next_key = self.next_key.wrapping_add(1);
        self.koop = Some(key);
        self.message = Tekst::EvenGeduld.tekst().to_owned();
        Some(ClientMsg::BuyDier {
            look: self.look(),
            naam,
            key,
        })
    }

    /// Wat een klik op `action` naar de server stuurt, als er iets is.
    pub fn press(&mut self, action: DierenButton) -> Option<ClientMsg> {
        match action {
            DierenButton::Toggle => {
                self.open = !self.open;
                self.just_opened = self.open;
                if self.open {
                    return Some(ClientMsg::ListDieren);
                }
                None
            }
            DierenButton::Close => {
                self.open = false;
                None
            }
            DierenButton::Tab(tab) => {
                self.tab = tab;
                self.message.clear();
                None
            }
            DierenButton::Soort(soort) => {
                if soort != self.soort {
                    self.ras = 0;
                }
                self.soort = soort;
                None
            }
            DierenButton::Ras(ras) => {
                if ras < self.soort.rassen() {
                    self.ras = ras;
                }
                None
            }
            DierenButton::Kleur(kleur) => {
                self.kleur = kleur.min(DIER_KLEUREN - 1);
                None
            }
            DierenButton::Koop => self.kopen(),
            DierenButton::Mee(i) => {
                let dier = self.rij(i)?;
                let id = (!dier.mee).then_some(dier.id);
                Some(ClientMsg::TakeDier { id })
            }
            DierenButton::Zet(i) => {
                let dier = self.rij(i)?;
                self.eigen_plek?;
                Some(ClientMsg::ZetDier { id: dier.id })
            }
            DierenButton::Previous => {
                self.page = self.page.saturating_sub(RIJEN);
                None
            }
            DierenButton::Next => {
                if self.page + RIJEN < self.dieren.len() {
                    self.page += RIJEN;
                }
                None
            }
            DierenButton::KaartClose => {
                self.kaart = None;
                None
            }
            DierenButton::Aai => Some(ClientMsg::StrokeDier { id: self.kaart? }),
            DierenButton::Voer => Some(ClientMsg::FeedDier {
                id: self.kaart?,
                voer: Voer::Brokjes,
            }),
            DierenButton::Lekker => Some(ClientMsg::FeedDier {
                id: self.kaart?,
                voer: Voer::Lekkernij,
            }),
            DierenButton::Rij => {
                let id = self.kaart?;
                let id = (!self.bereden.contains(&id)).then_some(id);
                Some(ClientMsg::RijDier { id })
            }
            DierenButton::KoopVoer(voer) => {
                if self.voer_koop.is_some() || !self.voer_aan {
                    return None;
                }
                let key = self.next_key;
                self.next_key = self.next_key.wrapping_add(1);
                self.voer_koop = Some(key);
                self.message = Tekst::EvenGeduld.tekst().to_owned();
                Some(ClientMsg::BuyVoer { voer, key })
            }
            DierenButton::Commando(commando) => Some(ClientMsg::CommandDier {
                id: self.kaart?,
                commando,
            }),
        }
    }

    /// Eén toets terwijl we een naam typen.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> Option<ClientMsg> {
        match key {
            Key::Enter => return self.kopen(),
            Key::Escape => self.open = false,
            Key::Backspace => {
                self.naam.pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && self.naam.chars().count() < MAX_DIER_NAAM {
                        self.naam.push(c);
                    }
                }
            }
        }
        None
    }

    /// Of we een naam typen.
    pub fn typing(&self) -> bool {
        self.open && self.tab == Tab::Kopen && self.me.is_some()
    }
}

/// De naam van een soort.
pub fn soort_naam(soort: Soort) -> &'static str {
    match soort {
        Soort::Hond => Tekst::Hond.tekst(),
        Soort::Kat => Tekst::Kat.tekst(),
        Soort::Konijn => Tekst::Konijn.tekst(),
        Soort::Paard => Tekst::Paard.tekst(),
    }
}

/// De naam van een ras; `None` voor een nummer dat de soort niet heeft.
pub fn ras_naam(soort: Soort, ras: u8) -> Option<&'static str> {
    let t = match (soort, ras) {
        (Soort::Hond, 0) => Tekst::RasStraathond,
        (Soort::Hond, 1) => Tekst::RasTekkel,
        (Soort::Hond, 2) => Tekst::RasHerder,
        (Soort::Hond, 3) => Tekst::RasPoedel,
        (Soort::Hond, 4) => Tekst::RasMopshond,
        (Soort::Kat, 0) => Tekst::RasHuiskat,
        (Soort::Kat, 1) => Tekst::RasLanghaar,
        (Soort::Kat, 2) => Tekst::RasSiamees,
        (Soort::Kat, 3) => Tekst::RasLynx,
        (Soort::Konijn, 0) => Tekst::RasStaoor,
        (Soort::Konijn, 1) => Tekst::RasHangoor,
        (Soort::Paard, 0) => Tekst::RasRijpaard,
        (Soort::Paard, 1) => Tekst::RasPony,
        (Soort::Paard, 2) => Tekst::RasTrekpaard,
        _ => return None,
    };
    Some(t.tekst())
}

/// Wat voor dier het is: het ras, of de soort bij het gewone ras.
pub fn wat_voor(look: DierLook) -> &'static str {
    match look.ras {
        0 => soort_naam(look.soort),
        ras => ras_naam(look.soort, ras).unwrap_or(soort_naam(look.soort)),
    }
}

/// Het meeste rassen van één soort: zoveel knoppen staan er klaar.
const MEESTE_RASSEN: u8 = 5;

/// "Hond, niveau 2" en hoe het met het dier gaat.
pub fn over(dier: &Huisdier) -> String {
    tekst!(
        DierOver,
        soort = wat_voor(dier.look),
        niveau = dier.niveau(),
        vol = dier.vol,
        energie = dier.energie
    )
}

/// De ervaring naar het volgende niveau.
pub fn ervaring(dier: &Huisdier) -> String {
    match volgend_niveau(dier.niveau()) {
        Some(nodig) => tekst!(DierErvaring, ervaring = dier.ervaring, nodig),
        None => tekst!(DierErvaringMax, ervaring = dier.ervaring),
    }
}

/// Plaatjes van dieren voor het venster: het voorbeeld bij Kopen en een
/// klein plaatje op elke rij.
#[derive(Resource, Default)]
struct Plaatjes {
    voorbeeld: Handle<Image>,
    rijen: Vec<Handle<Image>>,
    /// Wat er nu op staat.
    getekend: Option<(DierLook, Vec<Option<DierLook>>)>,
}

const VOORBEELD: UVec2 = UVec2::new(56, 44);
const KLEIN: UVec2 = UVec2::new(40, 32);

fn paint_dier(look: DierLook, size: UVec2) -> Vec<u8> {
    let frame = DierFrame {
        kant: Kant::van(Direction::SouthWest),
        ..DierFrame::default()
    };
    let midden = Vec2::new(0.0, size.y as f32 / 2.0 - 8.0);
    paint_window(&dier_shape(look, frame), size, midden, 1.0)
}

fn blank(size: UVec2) -> Image {
    pixel_image(size, vec![0; (size.x * size.y * 4) as usize])
}

/// De delen die verschijnen en verdwijnen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Tool,
    Panel,
    Mijn,
    Kopen,
    Rij(usize),
    Zet(usize),
    Pagina,
    Kaart,
    Baas,
    /// De voerbak in Mijn dieren, en de knop Lekker op het kaartje.
    Voerbak,
    Lekker,
    /// De knop Rijden op het kaartje van een eigen paard.
    RijKnop,
    /// De knop voor ras `r`: alleen als de soort dat ras heeft.
    Ras(u8),
}

/// Teksten die veranderen.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    Leeg,
    Naam(usize),
    Over(usize),
    Mee(usize),
    Zet,
    Page,
    Naamveld,
    Prijs,
    Ras(u8),
    Voerbak,
    VoerUitleg,
    Rij,
    KoopVoer(Voer),
    Message,
    KaartNaam,
    KaartOver,
    KaartStaat,
    KaartTip,
}

pub struct HuisdierenPlugin;

impl Plugin for HuisdierenPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        if !app.is_plugin_added::<crate::dieren::DierenPlugin>() {
            app.add_plugins(crate::dieren::DierenPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<KeyboardInput>()
            .add_message::<DierClicked>()
            .init_resource::<DierenUi>()
            .init_resource::<Plaatjes>()
            .add_systems(Startup, spawn_ui)
            .add_systems(
                Update,
                (
                    receive,
                    open_kaart,
                    press_buttons,
                    type_naam,
                    close_for_other_panels,
                )
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(Update, (show, paint).in_set(room::RoomSystems::Views));
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    uikit::text(label, size, color)
}

fn knop(label: &str, action: DierenButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(30.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        Look::Button,
        children![text(label, 13.0, uikit::INK)],
    )
}

fn label_knop(action: DierenButton, label: Label, width: f32, look: Look) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(30.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        look,
        children![(label, text("", 13.0, uikit::INK))],
    )
}

fn wrapped(label: Label, size: f32, color: Color, width: f32) -> impl Bundle {
    (
        label,
        text("", size, color),
        Node {
            max_width: Val::Px(width),
            ..default()
        },
    )
}

fn plaatje_node(size: UVec2, scale: f32) -> Node {
    Node {
        width: Val::Px(size.x as f32 * scale),
        height: Val::Px(size.y as f32 * scale),
        flex_shrink: 0.0,
        ..default()
    }
}

fn spawn_ui(
    mut commands: Commands,
    bars: Option<Res<uikit::Toolbars>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut plaatjes: ResMut<Plaatjes>,
) {
    use crate::uikit::{Bar, slot, spawn_tool};
    let tool = spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Bottom,
        slot::DIEREN,
        PixelIcon::Poot,
        DierenButton::Toggle,
    );
    commands
        .entity(tool)
        .insert((
            Part::Tool,
            crate::net::FlagKnop(pixelplein_protocol::Flag::Huisdieren),
        ))
        .with_child(text(Tekst::Dieren.tekst(), 13.0, uikit::INK));
    if let Some(images) = images.as_mut() {
        plaatjes.voorbeeld = images.add(blank(VOORBEELD));
        plaatjes.rijen = (0..RIJEN).map(|_| images.add(blank(KLEIN))).collect();
    }

    // Het venster, midden bovenin zoals het gastenboek.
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
    let voorbeeld = plaatjes.voorbeeld.clone();
    let rijen = plaatjes.rijen.clone();
    commands
        .spawn((
            Part::Panel,
            Solid,
            ChildOf(centre),
            Look::Panel,
            Node {
                max_width: Val::Percent(96.0),
                ..uikit::window_node(BREED)
            },
        ))
        .with_children(|w| {
            uikit::spawn_window_bar(
                w,
                Accent::Orange,
                PixelIcon::Poot,
                Tekst::Dieren.tekst(),
                (),
                DierenButton::Close,
            );
            w.spawn(uikit::tab_row()).with_children(|tabs| {
                tabs.spawn((
                    uikit::tab(Tekst::MijnDieren.tekst()),
                    DierenButton::Tab(Tab::Mijn),
                ));
                tabs.spawn((
                    uikit::tab(Tekst::DierKopen.tekst()),
                    DierenButton::Tab(Tab::Kopen),
                ));
            });
            // Mijn dieren.
            w.spawn((Part::Mijn, uikit::section())).with_children(|s| {
                s.spawn(wrapped(Label::Leeg, 13.0, uikit::MUTED, BREED - 60.0));
                for (i, plaatje) in rijen.iter().enumerate() {
                    s.spawn((
                        Part::Rij(i),
                        Node {
                            column_gap: Val::Px(10.0),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_children(|r| {
                        r.spawn((
                            Look::Picture,
                            plaatje_node(KLEIN, 1.0),
                            ImageNode::new(plaatje.clone()),
                        ));
                        r.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.0,
                            ..default()
                        })
                        .with_children(|c| {
                            c.spawn((Label::Naam(i), uikit::bold("", 14.0, uikit::INK)));
                            c.spawn((Label::Over(i), text("", 12.0, uikit::MUTED)));
                        });
                        r.spawn((
                            Part::Zet(i),
                            label_knop(DierenButton::Zet(i), Label::Zet, 78.0, Look::Button),
                        ));
                        r.spawn(label_knop(
                            DierenButton::Mee(i),
                            Label::Mee(i),
                            96.0,
                            Look::Button,
                        ));
                    });
                }
                s.spawn((
                    Part::Pagina,
                    Node {
                        column_gap: Val::Px(6.0),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .with_children(|r| {
                    r.spawn(knop("<", DierenButton::Previous, 30.0));
                    r.spawn((
                        Label::Page,
                        text("", 13.0, uikit::MUTED),
                        Node {
                            width: Val::Px(60.0),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        TextLayout::justify(Justify::Center),
                    ));
                    r.spawn(knop(">", DierenButton::Next, 30.0));
                });
                s.spawn((
                    Part::Voerbak,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        margin: UiRect::top(Val::Px(6.0)),
                        ..default()
                    },
                ))
                .with_children(|v| {
                    v.spawn((Label::Voerbak, uikit::bold("", 13.0, uikit::INK)));
                    v.spawn(wrapped(Label::VoerUitleg, 12.0, uikit::MUTED, BREED - 60.0));
                    v.spawn(uikit::segment_row()).with_children(|r| {
                        for voer in Voer::ALL {
                            r.spawn(label_knop(
                                DierenButton::KoopVoer(voer),
                                Label::KoopVoer(voer),
                                140.0,
                                Look::Button,
                            ));
                        }
                    });
                });
            });
            // Kopen.
            w.spawn((Part::Kopen, uikit::section())).with_children(|s| {
                s.spawn(Node {
                    column_gap: Val::Px(14.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn((
                        Look::Picture,
                        plaatje_node(VOORBEELD, 2.0),
                        ImageNode::new(voorbeeld.clone()),
                    ));
                    r.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn(uikit::field_label(Tekst::Soort.tekst()));
                        c.spawn(uikit::segment_row()).with_children(|seg| {
                            for soort in Soort::ALL {
                                let mut knop = seg.spawn((
                                    uikit::tab(soort_naam(soort)),
                                    DierenButton::Soort(soort),
                                ));
                                if soort.rijdbaar() {
                                    knop.insert(crate::net::FlagKnop(
                                        pixelplein_protocol::Flag::Paarden,
                                    ));
                                }
                            }
                        });
                        c.spawn(uikit::field_label(Tekst::Ras.tekst()));
                        c.spawn(uikit::segment_row()).with_children(|seg| {
                            for r in 0..MEESTE_RASSEN {
                                seg.spawn((
                                    ClickButton,
                                    Look::Tab,
                                    DierenButton::Ras(r),
                                    Part::Ras(r),
                                    Node {
                                        height: Val::Px(36.0),
                                        padding: UiRect::horizontal(Val::Px(12.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    children![(Label::Ras(r), uikit::label(""))],
                                ));
                            }
                        });
                        c.spawn((Label::Prijs, uikit::bold("", 14.0, uikit::INK)));
                    });
                });
                s.spawn(uikit::field_label(Tekst::Kleur.tekst()));
                s.spawn(Node {
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|row| {
                    for k in 0..DIER_KLEUREN {
                        row.spawn((
                            ClickButton,
                            DierenButton::Kleur(k),
                            Look::Tab,
                            Node {
                                width: Val::Px(34.0),
                                height: Val::Px(34.0),
                                padding: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            children![(
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(100.0),
                                    border_radius: BorderRadius::all(Val::Px(10.0)),
                                    ..default()
                                },
                                BackgroundColor(vacht(k)),
                            )],
                        ));
                    }
                });
                s.spawn(uikit::field_label(Tekst::Naam.tekst()));
                s.spawn(Node {
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn((
                        Look::Field,
                        On(true),
                        Node {
                            flex_grow: 1.0,
                            min_height: Val::Px(34.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                            align_items: AlignItems::Center,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        children![(Label::Naamveld, text("", 14.0, uikit::INK))],
                    ));
                    r.spawn((
                        ClickButton,
                        DierenButton::Koop,
                        Look::Primary,
                        Node {
                            width: Val::Px(90.0),
                            height: Val::Px(34.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        children![text(Tekst::Koop.tekst(), 14.0, uikit::LIGHT_TEXT)],
                    ));
                });
            });
            w.spawn(wrapped(Label::Message, 13.0, uikit::MUTED, BREED - 40.0));
        });

    // Het kaartje van een dier, naast de klik.
    commands
        .spawn((
            Part::Kaart,
            Look::Panel,
            Solid,
            Node {
                position_type: PositionType::Absolute,
                ..uikit::window_node(KAART_BREED)
            },
        ))
        .with_children(|k| {
            uikit::spawn_window_bar(
                k,
                Accent::Orange,
                PixelIcon::Poot,
                "",
                Label::KaartNaam,
                DierenButton::KaartClose,
            );
            k.spawn(wrapped(
                Label::KaartOver,
                12.0,
                uikit::MUTED,
                KAART_BREED - 32.0,
            ));
            k.spawn(wrapped(
                Label::KaartStaat,
                12.0,
                uikit::INK,
                KAART_BREED - 32.0,
            ));
            k.spawn(uikit::segment_row()).with_children(|r| {
                r.spawn(knop(Tekst::Aai.tekst(), DierenButton::Aai, 60.0));
                r.spawn((
                    Part::Baas,
                    knop(Tekst::Voer.tekst(), DierenButton::Voer, 60.0),
                ));
                r.spawn((
                    Part::Lekker,
                    knop(Tekst::Lekker.tekst(), DierenButton::Lekker, 60.0),
                ));
                r.spawn((
                    Part::RijKnop,
                    label_knop(DierenButton::Rij, Label::Rij, 84.0, Look::Primary),
                ));
            });
            k.spawn((Part::Baas, uikit::segment_row()))
                .with_children(|r| {
                    for c in Commando::ALL {
                        r.spawn(knop(commando_naam(c), DierenButton::Commando(c), 54.0));
                    }
                });
            k.spawn((
                Part::Baas,
                wrapped(Label::KaartTip, 11.0, uikit::MUTED, KAART_BREED - 32.0),
            ));
        });
}

/// Het woord op de knop van een commando.
pub fn commando_naam(c: Commando) -> &'static str {
    match c {
        Commando::Kom => Tekst::DierKom,
        Commando::Blijf => Tekst::DierBlijf,
        Commando::Zit => Tekst::Zit,
        Commando::Lig => Tekst::DierLig,
        Commando::Slaap => Tekst::Slaap,
        Commando::Spring => Tekst::Spring,
        Commando::Draai => Tekst::Draai,
    }
    .tekst()
}

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<DierenUi>) {
    for Incoming(msg) in incoming.read() {
        if DierenUi::cares(msg) {
            ui.receive(msg);
        }
    }
}

fn open_kaart(
    mut clicks: MessageReader<DierClicked>,
    mut floor: MessageReader<crate::input::TileClicked>,
    mut ui: ResMut<DierenUi>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    // Ergens anders heen lopen legt het kaartje weg.
    if floor.read().count() > 0 && ui.kaart.is_some() {
        ui.kaart = None;
    }
    for click in clicks.read() {
        ui.kaart = Some(click.id);
        ui.kaart_at = click.cursor;
        // Voor het eigen dier: hoe het er nu bij staat.
        outgoing.write(Outgoing(ClientMsg::ListDieren));
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&DierenButton>,
    mut ui: ResMut<DierenUi>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        if let Some(msg) = ui.press(*action) {
            outgoing.write(Outgoing(msg));
        }
    }
}

/// Typen gaat naar de naam zolang Kopen open is.
fn type_naam(
    mut keys: MessageReader<KeyboardInput>,
    mut ui: ResMut<DierenUi>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let typing = ui.typing();
    if taken.dieren != typing {
        taken.dieren = typing;
    }
    if !typing {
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

/// Eén venster in het midden tegelijk.
#[allow(clippy::type_complexity)]
fn close_for_other_panels(
    mut ui: ResMut<DierenUi>,
    mut others: ParamSet<(
        Option<ResMut<crate::markt::MarktUi>>,
        Option<ResMut<crate::plekken::Plekken>>,
        Option<ResMut<crate::account::AccountForm>>,
        Option<ResMut<crate::buren::BurenUi>>,
        Option<ResMut<crate::moderatie::ModUi>>,
        Option<ResMut<crate::gastenboek::GastenboekUi>>,
    )>,
) {
    if ui.just_opened {
        ui.just_opened = false;
        if let Some(mut m) = others.p0().filter(|m| m.open) {
            m.open = false;
        }
        if let Some(mut p) = others.p1().filter(|p| p.map_open || p.settings_open) {
            p.map_open = false;
            p.settings_open = false;
        }
        if let Some(mut a) = others.p2().filter(|a| a.open) {
            a.open = false;
        }
        if let Some(mut b) = others.p3().filter(|b| b.open) {
            b.open = false;
        }
        if let Some(mut m) = others.p4().filter(|m| m.open) {
            m.open = false;
        }
        if let Some(mut g) = others.p5().filter(|g| g.open) {
            g.open = false;
        }
        return;
    }
    if !ui.open {
        return;
    }
    let opened = others.p0().is_some_and(|m| m.is_changed() && m.open)
        || others
            .p1()
            .is_some_and(|p| p.is_changed() && (p.map_open || p.settings_open))
        || others.p2().is_some_and(|a| a.is_changed() && a.open)
        || others.p3().is_some_and(|b| b.is_changed() && b.open)
        || others.p4().is_some_and(|m| m.is_changed() && m.open)
        || others.p5().is_some_and(|g| g.is_changed() && g.open);
    if opened {
        ui.open = false;
    }
}

fn displayed(on: bool) -> Display {
    if on { Display::Flex } else { Display::None }
}

#[allow(clippy::type_complexity)]
fn show(
    ui: Res<DierenUi>,
    dieren: Res<RoomDieren>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut nodes: Query<
        (
            &mut Node,
            Option<&Part>,
            Option<&DierenButton>,
            Option<&mut On>,
        ),
        Or<(With<Part>, With<DierenButton>)>,
    >,
    mut labels: Query<(&Label, &mut Text)>,
) {
    if !ui.is_changed() && !dieren.is_changed() {
        return;
    }
    let kaart = ui.kaart.and_then(|id| dieren.0.get(&id));
    let mijn = kaart.is_some_and(|d| ui.is_mijn(d));
    let window = windows
        .single()
        .map_or(Vec2::new(1280.0, 720.0), |w| w.size());
    let left = (ui.kaart_at.x + 22.0)
        .min(window.x - KAART_BREED - 12.0)
        .max(8.0);
    let top = (ui.kaart_at.y - 70.0)
        .min(window.y - KAART_HOOG - 64.0)
        .max(52.0);
    for (mut node, part, action, on) in &mut nodes {
        if let (Some(mut on), Some(action)) = (on, action) {
            let chosen = match action {
                DierenButton::Tab(t) => *t == ui.tab,
                DierenButton::Soort(s) => *s == ui.soort,
                DierenButton::Ras(r) => *r == ui.ras,
                DierenButton::Kleur(k) => *k == ui.kleur,
                DierenButton::Mee(i) => ui.rij(*i).is_some_and(|d| d.mee),
                _ => on.0,
            };
            on.set_if_neq(On(chosen));
        }
        let display = match (part, action) {
            (Some(Part::Tool), _) => displayed(ui.me.is_some()),
            (Some(Part::Panel), _) => displayed(ui.open),
            (Some(Part::Mijn), _) => displayed(ui.tab == Tab::Mijn),
            (Some(Part::Kopen), _) => displayed(ui.tab == Tab::Kopen),
            (Some(Part::Rij(i)), _) => displayed(ui.rij(*i).is_some()),
            (Some(Part::Zet(i)), _) => displayed(
                ui.eigen_plek
                    .is_some_and(|plek| ui.rij(*i).is_some_and(|d| d.plek != Some(plek))),
            ),
            (Some(Part::Pagina), _) => displayed(ui.dieren.len() > RIJEN),
            (Some(Part::Kaart), _) => {
                node.left = Val::Px(left);
                node.top = Val::Px(top);
                displayed(kaart.is_some())
            }
            (Some(Part::Baas), _) => displayed(mijn),
            (Some(Part::Voerbak), _) => displayed(ui.voer_aan),
            (Some(Part::Lekker), _) => displayed(mijn && ui.voer_aan),
            (Some(Part::RijKnop), _) => {
                displayed(mijn && ui.paarden_aan && kaart.is_some_and(|d| d.look.soort.rijdbaar()))
            }
            (Some(Part::Ras(r)), _) => displayed(*r < ui.soort.rassen()),
            _ => continue,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (label, mut text) in &mut labels {
        let content = match *label {
            Label::Leeg => {
                if ui.dieren.is_empty() {
                    Tekst::NogGeenDier.tekst().to_owned()
                } else {
                    Tekst::DierMeeUitleg.tekst().to_owned()
                }
            }
            Label::Naam(i) => ui.rij(i).map(|d| d.naam.clone()).unwrap_or_default(),
            Label::Over(i) => ui
                .rij(i)
                .map(|d| match &d.plek_naam {
                    Some(plek) => format!("{}, {}", over(d), tekst!(DierWoontIn, room = plek)),
                    None => over(d),
                })
                .unwrap_or_default(),
            Label::Zet => Tekst::ZetHier.tekst().to_owned(),
            Label::Mee(i) => match ui.rij(i) {
                Some(d) if d.mee => Tekst::LaatThuis.tekst().to_owned(),
                _ => Tekst::NeemMee.tekst().to_owned(),
            },
            Label::Page => {
                let pages = ui.dieren.len().div_ceil(RIJEN).max(1);
                format!("{} / {pages}", ui.page / RIJEN + 1)
            }
            Label::Naamveld => {
                if ui.naam.is_empty() {
                    Tekst::DierNaamTyp.tekst().to_owned()
                } else {
                    format!("{}|", ui.naam)
                }
            }
            Label::Prijs => tekst!(DierPrijs, prijs = ui.soort.prijs()),
            Label::Ras(r) => ras_naam(ui.soort, r).unwrap_or_default().to_owned(),
            Label::Message => ui.message.clone(),
            Label::KaartNaam => kaart.map(|d| d.naam.clone()).unwrap_or_default(),
            Label::KaartOver => kaart
                .map(|d| {
                    tekst!(
                        DierVan,
                        soort = wat_voor(d.look),
                        name = d.baas_naam,
                        niveau = d.niveau
                    )
                })
                .unwrap_or_default(),
            Label::KaartStaat => match kaart.and_then(|d| ui.eigen(d.id)) {
                Some(d) if mijn => format!(
                    "{}\n{}",
                    tekst!(DierStaat, vol = d.vol, energie = d.energie),
                    ervaring(d)
                ),
                _ => String::new(),
            },
            Label::VoerUitleg => Tekst::VoerUitleg.tekst().to_owned(),
            Label::Rij => {
                if ui.kaart.is_some_and(|id| ui.bereden.contains(&id)) {
                    Tekst::Afstappen.tekst().to_owned()
                } else {
                    Tekst::Rijden.tekst().to_owned()
                }
            }
            Label::Voerbak => tekst!(
                DierVoerbak,
                brokjes = ui.voerbak.brokjes,
                lekkernij = ui.voerbak.lekkernij
            ),
            Label::KoopVoer(Voer::Brokjes) => {
                tekst!(
                    KoopBrokjes,
                    aantal = VOER_PER_KEER,
                    prijs = Voer::Brokjes.prijs()
                )
            }
            Label::KoopVoer(Voer::Lekkernij) => tekst!(
                KoopLekkernij,
                aantal = VOER_PER_KEER,
                prijs = Voer::Lekkernij.prijs()
            ),
            Label::KaartTip => kaart
                .map(|d| {
                    if d.look.soort.rijdbaar() && ui.paarden_aan {
                        tekst!(PaardTip, name = d.naam)
                    } else {
                        tekst!(DierTip, name = d.naam)
                    }
                })
                .unwrap_or_default(),
        };
        if text.0 != content {
            text.0 = content;
        }
    }
}

/// Tekent de plaatjes opnieuw als er iets aan veranderde.
fn paint(ui: Res<DierenUi>, mut plaatjes: ResMut<Plaatjes>, images: Option<ResMut<Assets<Image>>>) {
    if !ui.is_changed() {
        return;
    }
    let Some(mut images) = images else {
        return;
    };
    let rijen: Vec<Option<DierLook>> = (0..RIJEN).map(|i| ui.rij(i).map(|d| d.look)).collect();
    let want = (ui.look(), rijen);
    if plaatjes.getekend.as_ref() == Some(&want) {
        return;
    }
    let before = plaatjes.getekend.take();
    if before.as_ref().is_none_or(|(look, _)| *look != want.0)
        && let Some(mut image) = images.get_mut(&plaatjes.voorbeeld)
    {
        image.data = Some(paint_dier(want.0, VOORBEELD));
    }
    let oud: BTreeMap<usize, Option<DierLook>> = before
        .map(|(_, r)| r.into_iter().enumerate().collect())
        .unwrap_or_default();
    for (i, look) in want.1.iter().enumerate() {
        if oud.get(&i) == Some(look) {
            continue;
        }
        let Some(handle) = plaatjes.rijen.get(i) else {
            continue;
        };
        if let Some(mut image) = images.get_mut(handle) {
            image.data = Some(match look {
                Some(look) => paint_dier(*look, KLEIN),
                None => vec![0; (KLEIN.x * KLEIN.y * 4) as usize],
            });
        }
    }
    plaatjes.getekend = Some(want);
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{PROTOCOL_VERSION, UserInfo};

    fn huisdier(id: u64, naam: &str, mee: bool) -> Huisdier {
        Huisdier {
            id,
            naam: naam.into(),
            look: DierLook {
                soort: Soort::Kat,
                kleur: 2,
                ras: 0,
            },
            ervaring: 6,
            vol: 90,
            energie: 80,
            mee,
            plek: None,
            plek_naam: None,
        }
    }

    fn ingelogd() -> DierenUi {
        let mut ui = DierenUi::default();
        ui.receive(&ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(5),
                name: "Noor".into(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        });
        ui
    }

    #[test]
    fn neerzetten_kan_alleen_in_een_eigen_plek() {
        let mut ui = ingelogd();
        ui.receive(&ServerMsg::Dieren {
            dieren: vec![huisdier(1, "Minoes", false)],
        });
        assert_eq!(ui.press(DierenButton::Zet(0)), None);
        ui.eigen_plek = Some(RoomId(40));
        assert_eq!(
            ui.press(DierenButton::Zet(0)),
            Some(ClientMsg::ZetDier { id: 1 })
        );
    }

    #[test]
    fn openen_vraagt_de_dieren_en_meenemen_wisselt() {
        let mut ui = ingelogd();
        assert_eq!(ui.press(DierenButton::Toggle), Some(ClientMsg::ListDieren));
        ui.receive(&ServerMsg::Dieren {
            dieren: vec![huisdier(1, "Minoes", false), huisdier(2, "Bello", true)],
        });
        assert_eq!(
            ui.press(DierenButton::Mee(0)),
            Some(ClientMsg::TakeDier { id: Some(1) })
        );
        assert_eq!(
            ui.press(DierenButton::Mee(1)),
            Some(ClientMsg::TakeDier { id: None })
        );
        assert_eq!(ui.press(DierenButton::Mee(4)), None);
    }

    #[test]
    fn kopen_met_een_naam_en_een_sleutel() {
        let mut ui = ingelogd();
        ui.press(DierenButton::Toggle);
        ui.press(DierenButton::Tab(Tab::Kopen));
        assert!(ui.typing());
        // Zonder naam gaat er niets weg.
        assert_eq!(ui.press(DierenButton::Koop), None);
        assert_eq!(ui.message, Tekst::DierNaamKan.tekst());
        ui.press(DierenButton::Ras(3));
        ui.press(DierenButton::Soort(Soort::Kat));
        assert_eq!(ui.ras, 0, "een andere soort begint bij het gewone ras");
        ui.press(DierenButton::Ras(9));
        assert_eq!(ui.ras, 0, "een ras dat de kat niet heeft");
        ui.press(DierenButton::Ras(2));
        ui.press(DierenButton::Kleur(7));
        for c in ["S", "n", "u", "f"] {
            ui.key(&Key::Character(c.into()), Some(c));
        }
        let Some(ClientMsg::BuyDier { look, naam, key }) = ui.key(&Key::Enter, None) else {
            panic!("geen aankoop");
        };
        assert_eq!(
            look,
            DierLook {
                soort: Soort::Kat,
                kleur: 7,
                ras: 2,
            }
        );
        assert_eq!(naam, "Snuf");
        // Twee keer drukken koopt er niet twee.
        assert_eq!(ui.press(DierenButton::Koop), None);
        let mut dier = huisdier(9, "Snuf", false);
        dier.look = look;
        ui.receive(&ServerMsg::DierBought { key, dier });
        assert_eq!(ui.tab, Tab::Mijn);
        assert!(ui.naam.is_empty() && ui.koop.is_none());
        assert_eq!(ui.dieren.len(), 1);
    }

    #[test]
    fn een_fout_bij_kopen_staat_in_het_venster() {
        let mut ui = ingelogd();
        ui.naam = "Bello".into();
        assert!(ui.press(DierenButton::Koop).is_some());
        ui.receive(&ServerMsg::Error {
            code: ErrorCode::NotEnoughKnopen,
            message: "Te weinig".into(),
        });
        assert!(ui.koop.is_none());
        assert_eq!(ui.message, "Te weinig");
    }

    #[test]
    fn het_kaartje_geeft_commandos_aan_het_dier() {
        let mut ui = ingelogd();
        assert_eq!(ui.press(DierenButton::Aai), None);
        ui.kaart = Some(4);
        assert_eq!(
            ui.press(DierenButton::Aai),
            Some(ClientMsg::StrokeDier { id: 4 })
        );
        assert_eq!(
            ui.press(DierenButton::Commando(Commando::Zit)),
            Some(ClientMsg::CommandDier {
                id: 4,
                commando: Commando::Zit
            })
        );
        assert_eq!(
            ui.press(DierenButton::Voer),
            Some(ClientMsg::FeedDier {
                id: 4,
                voer: Voer::Brokjes
            })
        );
        assert_eq!(
            ui.press(DierenButton::Lekker),
            Some(ClientMsg::FeedDier {
                id: 4,
                voer: Voer::Lekkernij
            })
        );
        ui.receive(&ServerMsg::DierLeft { id: 4 });
        assert_eq!(ui.kaart, None);
    }

    #[test]
    fn plaatjes_van_dieren_zijn_niet_leeg() {
        for soort in Soort::ALL {
            let px = paint_dier(
                DierLook {
                    soort,
                    kleur: 0,
                    ras: 0,
                },
                VOORBEELD,
            );
            let gevuld = px.chunks(4).filter(|p| p[3] > 0).count();
            assert!(gevuld > 200, "{soort:?}: {gevuld}");
            // Er valt niets van het plaatje af: de randen zijn leeg.
            let w = VOORBEELD.x as usize;
            assert!((0..w).all(|x| px[x * 4 + 3] == 0), "bovenrand");
        }
    }

    #[test]
    fn elk_ras_heeft_een_naam_en_een_knop() {
        for soort in Soort::ALL {
            assert!(soort.rassen() <= MEESTE_RASSEN, "{soort:?}");
            for ras in 0..soort.rassen() {
                assert!(ras_naam(soort, ras).is_some(), "{soort:?} {ras}");
            }
            assert_eq!(ras_naam(soort, soort.rassen()), None);
        }
    }

    #[test]
    fn voer_kopen_met_een_sleutel() {
        let mut ui = ingelogd();
        let Some(ClientMsg::BuyVoer { voer, key }) =
            ui.press(DierenButton::KoopVoer(Voer::Lekkernij))
        else {
            panic!("geen aankoop");
        };
        assert_eq!(voer, Voer::Lekkernij);
        // Twee keer drukken koopt niet twee keer.
        assert_eq!(ui.press(DierenButton::KoopVoer(Voer::Brokjes)), None);
        let voerbak = Voerbak {
            brokjes: 3,
            lekkernij: 5,
        };
        ui.receive(&ServerMsg::Voerbak { voerbak });
        assert_eq!(ui.voerbak, voerbak);
        assert_eq!(ui.message, tekst!(VoerGekocht, brokjes = 3, lekkernij = 5));
        let Some(ClientMsg::BuyVoer { key: tweede, .. }) =
            ui.press(DierenButton::KoopVoer(Voer::Brokjes))
        else {
            panic!("geen tweede aankoop");
        };
        assert_ne!(key, tweede);
        ui.receive(&ServerMsg::Error {
            code: ErrorCode::NotEnoughKnopen,
            message: "te duur".into(),
        });
        assert_eq!(ui.message, "te duur");
        assert_eq!(ui.voer_koop, None);
        // Met de flag uit is er geen voer te koop.
        use pixelplein_protocol::Flag;
        let aan = Flag::ALLE
            .into_iter()
            .filter(|&f| f != Flag::Dierenvoer)
            .map(|f| f.key().to_owned())
            .collect();
        ui.receive(&ServerMsg::Flags { aan });
        assert!(!ui.voer_aan);
        assert_eq!(ui.press(DierenButton::KoopVoer(Voer::Brokjes)), None);
    }

    #[test]
    fn opstappen_en_afstappen() {
        let mut ui = ingelogd();
        ui.kaart = Some(4);
        assert_eq!(
            ui.press(DierenButton::Rij),
            Some(ClientMsg::RijDier { id: Some(4) })
        );
        ui.receive(&ServerMsg::DierRijder {
            id: 4,
            rijder: Some(pixelplein_protocol::AvatarId(1)),
        });
        assert_eq!(
            ui.press(DierenButton::Rij),
            Some(ClientMsg::RijDier { id: None })
        );
        ui.receive(&ServerMsg::DierRijder {
            id: 4,
            rijder: None,
        });
        assert!(ui.bereden.is_empty());
    }
}
