//! The Markt (design M10): the button "Markt" at the top opens a panel with
//! the spul for sale, by page, and what the player has in Knopen. A click
//! on an offer buys one; it goes into the rugzak. Online only.
//!
//! Under the balance stand today's dagopdrachten: three small things to do
//! for Knopen, with a star for each one done.
//!
//! Elke klik koopt er één, ook als je snel achter elkaar klikt: een klik
//! gaat in een wachtrij en hoeft niet op het antwoord van de vorige te
//! wachten. De wachtrij stuurt de aankopen in het tempo dat de server
//! toelaat ([`STUUR_TUSSEN`]), en het saldo in het paneel telt wat nog
//! onderweg is al mee. Elke aankoop heeft een eigen sleutel; de server
//! rekent dezelfde sleutel nooit twee keer af en controleert zelf het saldo.

use std::collections::VecDeque;
use std::sync::OnceLock;

use bevy::prelude::*;
use pixelplein_protocol::dagopdracht::{ALLES_KLAAR, BELONING, PER_DAG};
use pixelplein_protocol::markt::{DAY_BONUS, PAY, PAY_INTERVAL_SECS, PAYS_PER_DAY};
use pixelplein_protocol::{
    ClientMsg, Dagopdracht, ErrorCode, MAX_COLOURS, Markt, ServerMsg, colour_key,
};

use crate::icoon::{IconPlugin, ItemIcon};
use crate::kleding::MijnKleding;
use crate::melding::Melding;
use crate::net::{Incoming, Outgoing, Session};
use crate::room::{self, MyKnopen, MyRugzak};
use crate::spul::{catalogue, colour_swatch};
use crate::ui_hit::{ButtonClicked, ClickButton, UiHitPlugin};
use crate::uikit::{self, Accent, Look, Off, On, PixelIcon};
use pixelplein_tekst::{Tekst, tekst};

/// The built-in Markt, read once.
pub fn markt() -> &'static Markt {
    static MARKT: OnceLock<Markt> = OnceLock::new();
    MARKT.get_or_init(Markt::builtin)
}

/// The panel and the purchase underway.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct MarktUi {
    pub open: bool,
    /// Index in the Markt's pages.
    pub page: usize,
    /// Aankopen die geklikt zijn maar nog niet naar de server gingen.
    pub wachtrij: VecDeque<Aankoop>,
    /// Aankopen die naar de server gingen en op antwoord wachten, de
    /// oudste voorop: de server antwoordt in volgorde.
    pub onderweg: VecDeque<Aankoop>,
    /// The key for the next purchase.
    pub next_key: u32,
    pub message: String,
    /// Wanneer (in seconden sinds de start) de laatste aankoop verstuurd
    /// is, of mag worden na een "te snel" van de server.
    pub laatst_gestuurd: Option<f64>,
    /// The colour chosen with the swatches; 0 is each item's own.
    pub colour: u8,
    /// De pagina's van Kleding staan open, niet die van spul.
    pub kleding: bool,
}

impl Default for MarktUi {
    fn default() -> Self {
        Self {
            open: false,
            page: 0,
            wachtrij: VecDeque::new(),
            onderweg: VecDeque::new(),
            // Keys must differ from those of earlier visits, which the
            // server remembers: start somewhere random.
            next_key: crate::random_below(u32::MAX),
            message: String::new(),
            laatst_gestuurd: None,
            colour: 0,
            kleding: false,
        }
    }
}

impl MarktUi {
    /// What a card for `def` sells in the chosen colour: `def` itself if it
    /// does not come in that colour.
    pub fn in_colour(&self, def: &str) -> String {
        let has = catalogue()
            .get(def)
            .is_some_and(|d| d.colours >= self.colour);
        if has {
            colour_key(def, self.colour)
        } else {
            def.to_owned()
        }
    }

    /// Een klik op `def` voor `price` Knopen: de aankoop gaat achteraan
    /// in de wachtrij. Geeft `false` als de wachtrij al vol is.
    pub fn buy(&mut self, def: &str, price: u32) -> bool {
        if self.wachtend() >= MAX_WACHTEND {
            return false;
        }
        let key = self.next_key;
        self.next_key = self.next_key.wrapping_add(1);
        self.wachtrij.push_back(Aankoop {
            def: def.to_owned(),
            price,
            key,
        });
        let name = catalogue().get(def).map_or(def, |d| d.name.as_str());
        self.message = tekst!(Kopen, name);
        true
    }

    /// De volgende aankoop uit de wachtrij om te versturen, als het tempo
    /// van de server dat op tijdstip `now` toelaat.
    pub fn stuur(&mut self, now: f64) -> Option<ClientMsg> {
        if self.onderweg.len() >= MAX_ONDERWEG
            || self.laatst_gestuurd.is_some_and(|t| now - t < STUUR_TUSSEN)
        {
            return None;
        }
        let aankoop = self.wachtrij.pop_front()?;
        self.laatst_gestuurd = Some(now);
        let msg = ClientMsg::Buy {
            def: aankoop.def.clone(),
            key: aankoop.key,
        };
        self.onderweg.push_back(aankoop);
        Some(msg)
    }

    /// Hoeveel aankopen er geklikt zijn en nog niet bevestigd.
    pub fn wachtend(&self) -> usize {
        self.wachtrij.len() + self.onderweg.len()
    }

    /// Hoeveel van `def` er nog onderweg is.
    pub fn wachtend_van(&self, def: &str) -> usize {
        self.wachtrij
            .iter()
            .chain(&self.onderweg)
            .filter(|a| a.def == def)
            .count()
    }

    /// Het saldo als alles wat nog onderweg is gekocht wordt.
    pub fn saldo(&self, knopen: Option<u32>) -> Option<u32> {
        let gereserveerd: u32 = self
            .wachtrij
            .iter()
            .chain(&self.onderweg)
            .map(|a| a.price)
            .sum();
        knopen.map(|k| k.saturating_sub(gereserveerd))
    }

    /// Niets is meer onderweg (een nieuwe verbinding, of de server zei dat
    /// het niet kan).
    pub fn leeg(&mut self) {
        self.wachtrij.clear();
        self.onderweg.clear();
    }
}

/// Eén geklikte aankoop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aankoop {
    pub def: String,
    pub price: u32,
    pub key: u32,
}

/// What a button of the Markt does.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub enum MarktButton {
    Toggle,
    Close,
    Page(usize),
    /// Offer `n` on the current page.
    Offer(usize),
    /// Colour `n` for what is bought next; 0 is each item's own.
    Colour(u8),
    /// Naar de pagina's van Kleding (`true`) of van spul.
    Soort(bool),
}

/// De uitleg over kleding, boven de pagina's van Kleding.
#[derive(Component)]
struct KledingHint;

/// De eerste pagina van Kleding (`kleding`) of van spul.
pub fn first_page(kleding: bool) -> usize {
    markt()
        .pages()
        .iter()
        .position(|p| p.kleding == kleding)
        .unwrap_or(0)
}

#[derive(Component)]
struct ColourRow;

#[derive(Component)]
struct MarktPanel;

#[derive(Component)]
struct OfferIcon(usize);

#[derive(Component)]
struct OfferName(usize);

#[derive(Component)]
struct OfferPrice(usize);

#[derive(Component)]
struct OwnedBadge(usize);

#[derive(Component)]
struct OwnedLabel(usize);

#[derive(Component)]
struct Balance;

#[derive(Component)]
struct EarnHint;

#[derive(Component)]
struct MarktMessage;

/// Today's dagopdrachten, as the server last sent them.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MijnOpdrachten(pub Vec<Dagopdracht>);

#[derive(Component)]
struct OpdrachtenBlok;

/// The icon before dagopdracht `n`: a Knoop while open, a star when done.
#[derive(Component)]
struct OpdrachtIcoon(usize);

#[derive(Component)]
struct OpdrachtTekst(usize);

/// Zoveel seconden zitten er minstens tussen twee verstuurde aankopen: vier
/// per seconde, ruim onder de limiet van de server ([`MAX_ONDERWEG`] past
/// er ook binnen).
pub const STUUR_TUSSEN: f64 = 0.25;

/// Zoveel aankopen mogen tegelijk op antwoord van de server wachten.
pub const MAX_ONDERWEG: usize = 4;

/// Zoveel klikken mogen er hooguit klaarstaan of onderweg zijn.
pub const MAX_WACHTEND: usize = 20;

/// Na een "te snel" van de server wacht de wachtrij zo lang.
const NA_TE_SNEL: f64 = 1.0;

/// Most offers on one page.
const MAX_OFFERS: usize = 8;

/// The Markt panel. Online only.
pub struct MarktPlugin;

impl Plugin for MarktPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        if !app.is_plugin_added::<IconPlugin>() {
            app.add_plugins(IconPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .init_resource::<MarktUi>()
            .init_resource::<MijnOpdrachten>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (
                    receive,
                    press_buttons,
                    stuur_wachtrij,
                    close_for_other_panels,
                    close_when_off,
                )
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panel, colour_buttons, show_opdrachten).in_set(room::RoomSystems::Views),
            );
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    uikit::text(label, size, color)
}

/// Width of the panel.
const PANEL_WIDTH: f32 = 536.0;
/// Width of an offer card: four in a row.
const CARD_WIDTH: f32 = 110.0;
/// Size of the picture on a card.
const ICON: u32 = 80;

fn spawn_card(grid: &mut ChildSpawnerCommands, i: usize) {
    grid.spawn((
        ClickButton,
        MarktButton::Offer(i),
        Look::Tile,
        Node {
            width: Val::Px(CARD_WIDTH),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            padding: UiRect::all(Val::Px(6.0)),
            ..default()
        },
    ))
    .with_children(|card| {
        card.spawn((
            Look::Picture,
            Node {
                width: Val::Px(ICON as f32 + 10.0),
                height: Val::Px(ICON as f32 + 6.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|frame| {
            frame.spawn((
                OfferIcon(i),
                ItemIcon::new(None, ICON),
                Node {
                    width: Val::Px(ICON as f32),
                    height: Val::Px(ICON as f32),
                    ..default()
                },
            ));
            frame
                .spawn((
                    OwnedBadge(i),
                    Look::Badge,
                    Node {
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        top: Val::Px(-6.0),
                        right: Val::Px(-6.0),
                        height: Val::Px(22.0),
                        padding: UiRect::horizontal(Val::Px(6.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .with_children(|badge| {
                    badge.spawn((
                        OwnedLabel(i),
                        uikit::Label,
                        uikit::bold("", 11.0, uikit::INK),
                    ));
                });
        });
        card.spawn((
            OfferName(i),
            uikit::Label,
            uikit::bold("", 13.0, uikit::INK),
            TextLayout::no_wrap(),
        ));
        card.spawn((
            OfferPrice(i),
            uikit::Label,
            uikit::bold("", 13.0, uikit::PRICE),
            TextLayout::no_wrap(),
        ));
    });
}

/// Sluit de Markt als een beheerder hem uitzet.
fn close_when_off(flags: Option<Res<crate::net::ServerFlags>>, mut ui: ResMut<MarktUi>) {
    if ui.open && flags.is_some_and(|f| !f.aan(pixelplein_protocol::Flag::Markt)) {
        ui.open = false;
    }
}

fn spawn_panel(mut commands: Commands, bars: Option<Res<uikit::Toolbars>>) {
    // The button, first in the werkbalk.
    let toggle = uikit::spawn_tool(
        &mut commands,
        bars.as_deref(),
        uikit::Bar::Bottom,
        uikit::slot::MARKT,
        PixelIcon::Markt,
        MarktButton::Toggle,
    );
    commands
        .entity(toggle)
        .insert(crate::net::FlagKnop(pixelplein_protocol::Flag::Markt))
        .with_child(uikit::label(Tekst::Markt.tekst()));

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|centre| {
            centre
                .spawn((
                    MarktPanel,
                    uikit::panel(Node {
                        display: Display::None,
                        width: Val::Px(PANEL_WIDTH),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(12.0),
                        padding: UiRect::all(Val::Px(uikit::WINDOW_PADDING)),
                        ..default()
                    }),
                ))
                .with_children(|panel| {
                    uikit::spawn_title_bar(
                        panel,
                        Accent::Orange,
                        Some(PixelIcon::Markt),
                        Tekst::Markt.tekst(),
                        |right| {
                            right
                                .spawn((
                                    Look::Saldo,
                                    Node {
                                        height: Val::Px(32.0),
                                        padding: UiRect::new(
                                            Val::Px(6.0),
                                            Val::Px(12.0),
                                            Val::ZERO,
                                            Val::ZERO,
                                        ),
                                        column_gap: Val::Px(6.0),
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                ))
                                .with_children(|saldo| {
                                    saldo.spawn(uikit::icon_node(PixelIcon::Knoop, 1.5));
                                    saldo.spawn((Balance, uikit::bold("", 14.0, uikit::INK)));
                                });
                            right.spawn((MarktButton::Close, uikit::close_button()));
                        },
                    );
                    panel.spawn((EarnHint, text(&earn_hint(), 13.0, uikit::MUTED)));
                    spawn_opdrachten(panel);
                    panel.spawn(uikit::segment_row()).with_children(|row| {
                        for (kleding, label) in
                            [(false, Tekst::Spul.tekst()), (true, Tekst::Kleding.tekst())]
                        {
                            row.spawn((
                                MarktButton::Soort(kleding),
                                uikit::button(Look::Tab, label, Some(120.0)),
                            ));
                        }
                    });
                    panel.spawn((
                        KledingHint,
                        text(Tekst::KledingUitleg.tekst(), 13.0, uikit::MUTED),
                        Node {
                            display: Display::None,
                            max_width: Val::Px(PANEL_WIDTH - 32.0),
                            ..default()
                        },
                    ));
                    // Tabs wrap onto a next row when there are many pages.
                    panel.spawn(uikit::tab_row()).with_children(|tabs| {
                        for (i, page) in markt().pages().iter().enumerate() {
                            tabs.spawn((MarktButton::Page(i), uikit::tab(page.name.clone())));
                        }
                    });
                    panel
                        .spawn((
                            ColourRow,
                            Node {
                                column_gap: Val::Px(6.0),
                                row_gap: Val::Px(6.0),
                                flex_wrap: FlexWrap::Wrap,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            row.spawn(text(Tekst::Kleur.tekst(), 13.0, uikit::MUTED));
                            for n in 0..=MAX_COLOURS {
                                row.spawn((
                                    ClickButton,
                                    MarktButton::Colour(n),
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
                                        BackgroundColor(colour_swatch(n)),
                                    )],
                                ));
                            }
                        });
                    panel
                        .spawn(Node {
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(12.0),
                            row_gap: Val::Px(12.0),
                            ..default()
                        })
                        .with_children(|grid| {
                            for i in 0..MAX_OFFERS {
                                spawn_card(grid, i);
                            }
                        });
                    panel.spawn((
                        MarktMessage,
                        text("", 14.0, uikit::MUTED),
                        Node {
                            max_width: Val::Px(PANEL_WIDTH - 32.0),
                            ..default()
                        },
                    ));
                });
        });
}

fn spawn_opdrachten(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            OpdrachtenBlok,
            Look::Tile,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(10.0)),
                ..default()
            },
        ))
        .with_children(|blok| {
            blok.spawn(uikit::bold(Tekst::Dagopdrachten.tekst(), 14.0, uikit::INK));
            blok.spawn(text(&opdrachten_uitleg(), 12.0, uikit::MUTED));
            for i in 0..PER_DAG {
                blok.spawn(Node {
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|rij| {
                    rij.spawn((OpdrachtIcoon(i), uikit::icon_node(PixelIcon::Knoop, 1.5)));
                    rij.spawn((OpdrachtTekst(i), text("", 13.0, uikit::INK)));
                });
            }
        });
}

/// What dagopdrachten are worth, under their heading.
pub fn opdrachten_uitleg() -> String {
    tekst!(
        DagopdrachtenUitleg,
        beloning = BELONING,
        alles = ALLES_KLAAR
    )
}

#[allow(clippy::type_complexity)]
fn show_opdrachten(
    opdrachten: Res<MijnOpdrachten>,
    mut blok: Query<&mut Node, With<OpdrachtenBlok>>,
    mut icons: Query<(&mut PixelIcon, &OpdrachtIcoon)>,
    mut texts: Query<(&mut Text, &mut TextColor, &OpdrachtTekst)>,
) {
    if !opdrachten.is_changed() {
        return;
    }
    for mut node in &mut blok {
        node.display = if opdrachten.0.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
    }
    for (mut icon, OpdrachtIcoon(i)) in &mut icons {
        let done = opdrachten.0.get(*i).is_some_and(|o| o.done);
        icon.set_if_neq(if done {
            PixelIcon::Ster
        } else {
            PixelIcon::Knoop
        });
    }
    for (mut text, mut colour, OpdrachtTekst(i)) in &mut texts {
        let Some(o) = opdrachten.0.get(*i) else {
            text.0.clear();
            continue;
        };
        o.kind.tekst().clone_into(&mut text.0);
        colour.set_if_neq(TextColor(if o.done { uikit::MUTED } else { uikit::INK }));
    }
}

/// How many Knopen the player still needs for `price`; `None` if they can
/// pay it, or if we do not know their balance (guests).
pub fn shortfall(price: u32, knopen: Option<u32>) -> Option<u32> {
    knopen.and_then(|k| price.checked_sub(k)).filter(|&n| n > 0)
}

/// How to earn Knopen, under the balance in the Markt.
pub fn earn_hint() -> String {
    let minutes = PAY_INTERVAL_SECS / 60;
    let day = DAY_BONUS;
    let most = PAY * PAYS_PER_DAY;
    let win = pixelplein_protocol::kleurvlak::REWARD;
    let wins = pixelplein_protocol::kleurvlak::REWARDS_PER_DAY;
    tekst!(
        MeerKnopenVerdienen,
        day,
        pay = PAY,
        minutes,
        most,
        win,
        wins
    )
}

/// The price on a card.
pub fn price_text(price: u32) -> String {
    tekst!(PrijsKnopen, price)
}

/// The badge on a card: how many the player has already, if any.
pub fn owned_text(owned: usize) -> Option<String> {
    (owned > 0).then(|| tekst!(AantalKeer, n = owned))
}

fn is_member(session: Option<&Session>) -> bool {
    session.and_then(|s| s.user.as_ref()).is_some()
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    time: Res<Time>,
    mut ui: ResMut<MarktUi>,
    mut opdrachten: ResMut<MijnOpdrachten>,
    mut meldingen: MessageWriter<Melding>,
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Dagopdrachten { opdrachten: lijst } => {
                opdrachten.set_if_neq(MijnOpdrachten(lijst.clone()));
            }
            ServerMsg::Bought { key, item } if ui.onderweg.iter().any(|a| a.key == *key) => {
                ui.onderweg.retain(|a| a.key != *key);
                let name = catalogue()
                    .get(&item.def)
                    .map_or(item.def.as_str(), |d| d.name.as_str());
                ui.message = match markt().price(&item.def) {
                    Some(price) => tekst!(GekochtVoorZitRugzak, name, price),
                    None => tekst!(GekochtZitRugzak, name),
                };
                meldingen.write(Melding::gelukt(ui.message.clone()));
            }
            // De server antwoordt in volgorde: een fout hoort bij de oudste
            // aankoop die onderweg is.
            ServerMsg::Error { code, message }
                if !ui.onderweg.is_empty()
                    && matches!(
                        code,
                        ErrorCode::NotEnoughKnopen
                            | ErrorCode::NotForSale
                            | ErrorCode::NotLoggedIn
                            | ErrorCode::RateLimited
                            | ErrorCode::Internal
                    ) =>
            {
                if *code == ErrorCode::RateLimited {
                    // Even te snel: probeer het straks opnieuw, met een
                    // nieuwe sleutel (de oude is niet afgerekend).
                    if let Some(mut aankoop) = ui.onderweg.pop_front() {
                        aankoop.key = ui.next_key;
                        ui.next_key = ui.next_key.wrapping_add(1);
                        ui.wachtrij.push_front(aankoop);
                    }
                    ui.laatst_gestuurd = Some(time.elapsed_secs_f64() + NA_TE_SNEL);
                    continue;
                }
                // Geen Knopen meer, rugzak vol: de rest lukt ook niet.
                ui.leeg();
                ui.message.clone_from(message);
                meldingen.write(Melding::fout(message.clone()));
            }
            // A new connection: nothing is underway any more.
            ServerMsg::Welcome { .. } => ui.leeg(),
            _ => {}
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&MarktButton>,
    mut ui: ResMut<MarktUi>,
    session: Option<Res<Session>>,
    knopen: Res<MyKnopen>,
    time: Res<Time>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let now = time.elapsed_secs_f64();
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        match *action {
            MarktButton::Toggle => {
                ui.open = !ui.open;
                // A new day may have begun since the list came.
                if ui.open && is_member(session.as_deref()) {
                    outgoing.write(Outgoing(ClientMsg::ListDagopdrachten));
                }
                if ui.wachtend() == 0 {
                    ui.message.clear();
                }
            }
            MarktButton::Close => ui.open = false,
            MarktButton::Page(i) => ui.page = i.min(markt().pages().len().saturating_sub(1)),
            MarktButton::Soort(kleding) => {
                if ui.kleding != kleding {
                    ui.kleding = kleding;
                    ui.page = first_page(kleding);
                }
            }
            MarktButton::Colour(n) => ui.colour = n.min(MAX_COLOURS),
            MarktButton::Offer(i) => {
                let Some(offer) = markt().pages().get(ui.page).and_then(|p| p.offers.get(i)) else {
                    continue;
                };
                if !is_member(session.as_deref()) {
                    ui.message = Tekst::LogKnopInloggenKnopen.tekst().to_owned();
                    continue;
                }
                // Wat al geklikt is telt mee: zo klik je niet meer weg dan
                // je hebt.
                if let Some(missing) = shortfall(offer.price, ui.saldo(knopen.0)) {
                    ui.message = tekst!(NogKnopenTeWeinig, missing);
                    continue;
                }
                let def = ui.in_colour(&offer.def);
                ui.buy(&def, offer.price);
            }
        }
    }
    if let Some(msg) = ui.stuur(now) {
        outgoing.write(Outgoing(msg));
    }
}

/// Stuurt de wachtrij leeg in het tempo van de server, ook als er even niet
/// geklikt wordt.
fn stuur_wachtrij(time: Res<Time>, mut ui: ResMut<MarktUi>, mut outgoing: MessageWriter<Outgoing>) {
    if ui.wachtrij.is_empty() {
        return;
    }
    if let Some(msg) = ui.stuur(time.elapsed_secs_f64()) {
        outgoing.write(Outgoing(msg));
    }
}

/// The Plattegrond and the plek settings take the same place on screen.
fn close_for_other_panels(plekken: Option<Res<crate::plekken::Plekken>>, mut ui: ResMut<MarktUi>) {
    if let Some(plekken) = plekken
        && plekken.is_changed()
        && (plekken.map_open || plekken.settings_open)
        && ui.open
    {
        ui.open = false;
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show_panel(
    ui: Res<MarktUi>,
    knopen: Res<MyKnopen>,
    rugzak: Res<MyRugzak>,
    kast: Option<Res<MijnKleding>>,
    session: Option<Res<Session>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<MarktPanel>>,
        Query<(&mut Node, &MarktButton)>,
        Query<(&mut Node, &OwnedBadge)>,
        Query<&mut Node, With<ColourRow>>,
        Query<&mut Node, With<KledingHint>>,
    )>,
    mut icons: Query<(&mut ItemIcon, &OfferIcon)>,
    mut tiles: Query<(&MarktButton, &mut Off)>,
    mut texts: ParamSet<(
        Query<(&mut Text, &OfferName)>,
        Query<(&mut Text, &OfferPrice)>,
        Query<(&mut Text, &OwnedLabel)>,
        Query<&mut Text, With<Balance>>,
        Query<&mut Text, With<MarktMessage>>,
    )>,
) {
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    let kast_changed = kast.as_ref().is_some_and(|k| k.is_changed());
    if !ui.is_changed()
        && !knopen.is_changed()
        && !rugzak.is_changed()
        && !session_changed
        && !kast_changed
    {
        return;
    }
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = show(ui.open);
    }
    let page = markt().pages().get(ui.page);
    let offer = |i: usize| page.and_then(|p| p.offers.get(i));
    for (mut node, action) in &mut nodes.p1() {
        match action {
            MarktButton::Offer(i) => node.display = show(offer(*i).is_some()),
            MarktButton::Page(i) => {
                let here = markt()
                    .pages()
                    .get(*i)
                    .is_some_and(|p| p.kleding == ui.kleding);
                node.display = show(here);
            }
            _ => {}
        }
    }
    for mut node in &mut nodes.p4() {
        node.display = show(ui.kleding);
    }
    let shown = |i: usize| offer(i).map(|o| ui.in_colour(&o.def));
    let colourful = page.is_some_and(|p| {
        p.offers
            .iter()
            .any(|o| catalogue().get(&o.def).is_some_and(|d| d.colours > 0))
    });
    for mut node in &mut nodes.p3() {
        node.display = show(colourful);
    }
    // Kleding telt ook als hij al in je kledingkast hangt.
    let in_kast = |def: &str| {
        let stuk = pixelplein_protocol::kleding::kleding().van_spul(def);
        usize::from(stuk.is_some_and(|(_, s)| kast.as_ref().is_some_and(|k| k.heeft(s))))
    };
    // Wat nog onderweg is telt al mee.
    let owned = |i: usize| {
        shown(i).map_or(0, |def| {
            rugzak.count(&def) + in_kast(&def) + ui.wachtend_van(&def)
        })
    };
    for (mut node, OwnedBadge(i)) in &mut nodes.p2() {
        node.display = show(owned(*i) > 0);
    }
    for (mut icon, OfferIcon(i)) in &mut icons {
        let def = shown(*i);
        if icon.def != def {
            icon.def = def;
        }
    }
    for (mut text, OfferName(i)) in &mut texts.p0() {
        if let Some(o) = offer(*i) {
            let name = catalogue()
                .get(&o.def)
                .map_or(o.def.as_str(), |d| d.name.as_str());
            name.clone_into(&mut text.0);
        }
    }
    let member = is_member(session.as_deref());
    for (mut text, OfferPrice(i)) in &mut texts.p1() {
        if let Some(o) = offer(*i) {
            text.0 = price_text(o.price);
        }
    }
    // Spul you cannot pay for yet looks grey, but can still be clicked
    // to hear how many Knopen are missing.
    for (action, mut off) in &mut tiles {
        if let MarktButton::Offer(i) = action {
            let affordable = offer(*i)
                .is_none_or(|o| !member || ui.saldo(knopen.0).is_some_and(|k| k >= o.price));
            off.set_if_neq(Off(!affordable));
        }
    }
    for (mut text, OwnedLabel(i)) in &mut texts.p2() {
        text.0 = owned_text(owned(*i)).unwrap_or_default();
    }
    let balance = match ui.saldo(knopen.0) {
        Some(k) if member => tekst!(HebtKnopen, k),
        _ => Tekst::LogInVoorKnopen.tekst().to_owned(),
    };
    for mut text in &mut texts.p3() {
        text.0.clone_from(&balance);
    }
    for mut text in &mut texts.p4() {
        text.0.clone_from(&ui.message);
    }
}

fn colour_buttons(ui: Res<MarktUi>, mut buttons: Query<(&MarktButton, &mut On)>) {
    for (action, mut on) in &mut buttons {
        let active = match action {
            MarktButton::Page(i) => *i == ui.page,
            MarktButton::Colour(n) => *n == ui.colour,
            MarktButton::Soort(kleding) => *kleding == ui.kleding,
            MarktButton::Toggle => ui.open,
            _ => false,
        };
        on.set_if_neq(On(active));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snelle_klikken_gaan_in_de_wachtrij_in_het_tempo_van_de_server() {
        let mut ui = MarktUi::default();
        assert!(ui.buy("stoel", 10));
        assert!(
            ui.buy("stoel", 10),
            "een tweede klik wacht niet op de eerste"
        );
        assert!(ui.buy("bank", 25));
        assert_eq!(ui.wachtend(), 3);
        assert_eq!(ui.wachtend_van("stoel"), 2);
        assert_eq!(ui.saldo(Some(100)), Some(55), "het saldo telt alles mee");
        assert_eq!(ui.saldo(Some(30)), Some(0));
        assert_eq!(ui.saldo(None), None);

        let Some(ClientMsg::Buy { key, .. }) = ui.stuur(1.0) else {
            panic!("de eerste gaat meteen");
        };
        assert!(ui.stuur(1.1).is_none(), "de volgende wacht even");
        let Some(ClientMsg::Buy { key: next, .. }) = ui.stuur(1.0 + STUUR_TUSSEN) else {
            panic!("en gaat daarna");
        };
        assert_ne!(key, next, "every purchase has its own key");
        assert_eq!(ui.onderweg.len(), 2);
        assert_eq!(
            ui.wachtend(),
            3,
            "onderweg telt mee tot de server antwoordt"
        );

        // Niet meer dan MAX_ONDERWEG tegelijk zonder antwoord.
        let mut ui = MarktUi::default();
        for _ in 0..MAX_WACHTEND {
            assert!(ui.buy("stoel", 1));
        }
        assert!(!ui.buy("stoel", 1), "de wachtrij is vol");
        let mut t = 0.0;
        let mut gestuurd = 0;
        for _ in 0..100 {
            t += STUUR_TUSSEN;
            gestuurd += usize::from(ui.stuur(t).is_some());
        }
        assert_eq!(gestuurd, MAX_ONDERWEG);
        ui.leeg();
        assert_eq!(ui.wachtend(), 0);
    }

    #[test]
    fn the_chosen_colour_is_bought_where_the_item_has_it() {
        let mut ui = MarktUi::default();
        assert_eq!(ui.in_colour("stoel"), "stoel");
        ui.colour = 2;
        assert_eq!(ui.in_colour("stoel"), "stoel#2");
        assert_eq!(ui.in_colour("piano"), "piano", "a piano has one colour");
        let bank = ui.in_colour("bank");
        assert!(ui.buy(&bank, 10));
        let Some(ClientMsg::Buy { def, .. }) = ui.stuur(0.0) else {
            panic!("a purchase");
        };
        assert_eq!(def, "bank#2");
        assert!(
            markt().pages().iter().flat_map(|p| &p.offers).any(|o| {
                catalogue()
                    .get(&o.def)
                    .is_some_and(|d| d.colours == MAX_COLOURS)
            }),
            "the Markt sells spul in colours"
        );
    }

    #[test]
    fn cards_show_the_price_and_how_many_you_have() {
        assert_eq!(price_text(10), "10 Knopen");
        assert_eq!(owned_text(0), None);
        assert_eq!(owned_text(2).as_deref(), Some("2x"));
        assert_eq!(shortfall(10, Some(200)), None);
        assert_eq!(shortfall(10, Some(10)), None, "exactly enough");
        assert_eq!(shortfall(30, Some(12)), Some(18));
        assert_eq!(
            shortfall(30, None),
            None,
            "guests are told to log in instead"
        );
        assert!(earn_hint().contains("25 per dag"), "{}", earn_hint());
        assert!(earn_hint().contains("5 per 10 minuten"), "{}", earn_hint());
        assert!(markt().pages().iter().all(|p| p.offers.len() <= MAX_OFFERS));
    }

    #[test]
    fn dagopdrachten_say_what_they_are_worth() {
        let uitleg = opdrachten_uitleg();
        assert!(uitleg.contains(&format!("{BELONING} Knopen")), "{uitleg}");
        assert!(uitleg.contains(&format!("{ALLES_KLAAR} extra")), "{uitleg}");
    }
}
