//! The Markt (design M10): the button "Markt" at the top opens a panel with
//! the spul for sale, by page, and what the player has in Knopen. A click
//! on an offer buys one; it goes into the rugzak. Online only.
//!
//! Under the balance stand today's dagopdrachten: three small things to do
//! for Knopen, with a star for each one done.
//!
//! Every click gets its own purchase key, and while a purchase waits for
//! the server, further clicks are ignored: a double click buys once. The
//! server would not charge the same key twice either.

use std::sync::OnceLock;

use bevy::prelude::*;
use pixelplein_protocol::dagopdracht::{ALLES_KLAAR, BELONING, PER_DAG};
use pixelplein_protocol::markt::{DAY_BONUS, PAY, PAY_INTERVAL_SECS, PAYS_PER_DAY};
use pixelplein_protocol::patroon::{self, Patroon, Soort};
use pixelplein_protocol::{
    ClientMsg, Dagopdracht, ErrorCode, MAX_COLOURS, Markt, ServerMsg, colour_key,
};

use crate::icoon::{IconPlugin, ItemIcon};
use crate::kleding::MijnKleding;
use crate::melding::Melding;
use crate::net::{Incoming, Outgoing, Session};
use crate::room::{self, MijnPatronen, MyKnopen, MyRugzak};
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
    /// The purchase waiting for the server.
    pub pending: Option<u32>,
    /// The key for the next purchase.
    pub next_key: u32,
    pub message: String,
    /// When (in seconds since start) the last offer was clicked: a second
    /// click soon after belongs to the same double click.
    pub last_offer_click: Option<f64>,
    /// The colour chosen with the swatches; 0 is each item's own.
    pub colour: u8,
    /// De pagina's van Kleding staan open, niet die van spul.
    pub kleding: bool,
    /// De pagina's Muur en vloer staan open (behang, vloeren en
    /// uitzichten), niet die van spul of kleding.
    pub plek: bool,
    /// Welke soort patronen daar open staat.
    pub plek_soort: Soort,
}

impl Default for MarktUi {
    fn default() -> Self {
        Self {
            open: false,
            page: 0,
            pending: None,
            // Keys must differ from those of earlier visits, which the
            // server remembers: start somewhere random.
            next_key: crate::random_below(u32::MAX),
            message: String::new(),
            last_offer_click: None,
            colour: 0,
            kleding: false,
            plek: false,
            plek_soort: Soort::Behang,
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

    /// Een klik op patroon `patroon`: het bericht om te sturen, tenzij er
    /// nog een aankoop onderweg is.
    pub fn koop_patroon(&mut self, patroon: &Patroon) -> Option<ClientMsg> {
        if self.pending.is_some() {
            return None;
        }
        let key = self.next_key;
        self.next_key = self.next_key.wrapping_add(1);
        self.pending = Some(key);
        self.message = tekst!(Kopen, name = patroon_titel(patroon));
        Some(ClientMsg::KoopPatroon {
            patroon: patroon.key(),
            key,
        })
    }

    /// A click on offer `def`: the message to send, unless a purchase is
    /// still underway.
    pub fn buy(&mut self, def: &str) -> Option<ClientMsg> {
        if self.pending.is_some() {
            return None;
        }
        let key = self.next_key;
        self.next_key = self.next_key.wrapping_add(1);
        self.pending = Some(key);
        let name = catalogue().get(def).map_or(def, |d| d.name.as_str());
        self.message = tekst!(Kopen, name);
        Some(ClientMsg::Buy {
            def: def.to_owned(),
            key,
        })
    }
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
    /// Naar de pagina's Muur en vloer.
    Plek,
    /// De pagina met patronen van deze soort.
    PlekPagina(Soort),
}

/// Wat er van `soort` te koop is, op nummer.
pub fn patroon_aanbod(soort: Soort) -> Vec<&'static Patroon> {
    patroon::van(soort).iter().filter(|p| !p.gratis()).collect()
}

/// De naam van een patroon op een kaart: met een hoofdletter.
pub fn patroon_titel(patroon: &Patroon) -> String {
    let naam = patroon.naam.tekst();
    let mut chars = naam.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// De naam van een tab van Muur en vloer.
fn plek_tab(soort: Soort) -> &'static str {
    match soort {
        Soort::Behang => Tekst::MarktBehang.tekst(),
        Soort::Vloer => Tekst::MarktVloeren.tekst(),
        Soort::Uitzicht => Tekst::MarktUitzicht.tekst(),
    }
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

/// Clicks on offers closer together than this are one double click.
pub const DOUBLE_CLICK: f64 = 0.45;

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
                        row.spawn((
                            MarktButton::Plek,
                            uikit::button(Look::Tab, Tekst::MuurEnVloer.tekst(), Some(140.0)),
                        ));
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
                        for soort in Soort::ALL {
                            tabs.spawn((
                                MarktButton::PlekPagina(soort),
                                uikit::tab(plek_tab(soort).to_owned()),
                            ));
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
    mut ui: ResMut<MarktUi>,
    mut opdrachten: ResMut<MijnOpdrachten>,
    mut patronen: ResMut<MijnPatronen>,
    mut meldingen: MessageWriter<Melding>,
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Patronen { patronen: lijst } => {
                patronen.set_if_neq(MijnPatronen(lijst.clone()));
            }
            ServerMsg::PatroonGekocht {
                key,
                patroon: sleutel,
            } => {
                if !patronen.0.contains(sleutel) {
                    patronen.0.push(sleutel.clone());
                }
                if ui.pending == Some(*key) {
                    ui.pending = None;
                    let name = patroon::met_key(sleutel)
                        .map(patroon_titel)
                        .unwrap_or_default();
                    ui.message = tekst!(PatroonGekocht, name);
                    meldingen.write(Melding::gelukt(ui.message.clone()));
                }
            }
            ServerMsg::Dagopdrachten { opdrachten: lijst } => {
                opdrachten.set_if_neq(MijnOpdrachten(lijst.clone()));
            }
            ServerMsg::Bought { key, item } if ui.pending == Some(*key) => {
                ui.pending = None;
                let name = catalogue()
                    .get(&item.def)
                    .map_or(item.def.as_str(), |d| d.name.as_str());
                ui.message = match markt().price(&item.def) {
                    Some(price) => tekst!(GekochtVoorZitRugzak, name, price),
                    None => tekst!(GekochtZitRugzak, name),
                };
                meldingen.write(Melding::gelukt(ui.message.clone()));
            }
            ServerMsg::Error { code, message }
                if ui.pending.is_some()
                    && matches!(
                        code,
                        ErrorCode::NotEnoughKnopen
                            | ErrorCode::NotForSale
                            | ErrorCode::NotLoggedIn
                            | ErrorCode::RateLimited
                            | ErrorCode::Internal
                    ) =>
            {
                ui.pending = None;
                ui.message.clone_from(message);
                meldingen.write(Melding::fout(message.clone()));
            }
            // A new connection: nothing is underway any more.
            ServerMsg::Welcome { .. } => ui.pending = None,
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&MarktButton>,
    mut ui: ResMut<MarktUi>,
    session: Option<Res<Session>>,
    knopen: Res<MyKnopen>,
    patronen: Res<MijnPatronen>,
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
                if ui.pending.is_none() {
                    ui.message.clear();
                }
            }
            MarktButton::Close => ui.open = false,
            MarktButton::Page(i) => ui.page = i.min(markt().pages().len().saturating_sub(1)),
            MarktButton::Soort(kleding) => {
                if ui.kleding != kleding || ui.plek {
                    ui.kleding = kleding;
                    ui.plek = false;
                    ui.page = first_page(kleding);
                }
            }
            MarktButton::Plek => ui.plek = true,
            MarktButton::PlekPagina(soort) => ui.plek_soort = soort,
            MarktButton::Colour(n) => ui.colour = n.min(MAX_COLOURS),
            MarktButton::Offer(i) => {
                let double = ui.last_offer_click.is_some_and(|t| now - t < DOUBLE_CLICK);
                ui.last_offer_click = Some(now);
                if double {
                    continue;
                }
                if ui.plek {
                    let Some(&patroon) = patroon_aanbod(ui.plek_soort).get(i) else {
                        continue;
                    };
                    if !is_member(session.as_deref()) {
                        ui.message = Tekst::LogKnopInloggenKnopen.tekst().to_owned();
                    } else if patronen.heeft(patroon) {
                        ui.message = Tekst::PatroonHebJeAl.tekst().to_owned();
                    } else if let Some(missing) = shortfall(patroon.prijs, knopen.0) {
                        ui.message = tekst!(NogKnopenTeWeinig, missing);
                    } else if let Some(msg) = ui.koop_patroon(patroon) {
                        outgoing.write(Outgoing(msg));
                    }
                    continue;
                }
                let Some(offer) = markt().pages().get(ui.page).and_then(|p| p.offers.get(i)) else {
                    continue;
                };
                if !is_member(session.as_deref()) {
                    ui.message = Tekst::LogKnopInloggenKnopen.tekst().to_owned();
                    continue;
                }
                if let Some(missing) = shortfall(offer.price, knopen.0) {
                    ui.message = tekst!(NogKnopenTeWeinig, missing);
                    continue;
                }
                let def = ui.in_colour(&offer.def);
                if let Some(msg) = ui.buy(&def) {
                    outgoing.write(Outgoing(msg));
                }
            }
        }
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
    patronen: Res<MijnPatronen>,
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
        && !patronen.is_changed()
    {
        return;
    }
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = show(ui.open);
    }
    let page = markt().pages().get(ui.page).filter(|_| !ui.plek);
    let aanbod = if ui.plek {
        patroon_aanbod(ui.plek_soort)
    } else {
        Vec::new()
    };
    // Kleding telt ook als hij al in je kledingkast hangt.
    let in_kast = |def: &str| {
        let stuk = pixelplein_protocol::kleding::kleding().van_spul(def);
        usize::from(stuk.is_some_and(|(_, s)| kast.as_ref().is_some_and(|k| k.heeft(s))))
    };
    let cards: Vec<Kaart> = if ui.plek {
        aanbod
            .iter()
            .map(|p| {
                let van_jou = patronen.heeft(p);
                Kaart {
                    icon: p.key(),
                    name: patroon_titel(p),
                    price: p.prijs,
                    badge: van_jou.then(|| Tekst::PatroonVanJou.tekst().to_owned()),
                    owned: van_jou,
                }
            })
            .collect()
    } else {
        page.map_or_else(Vec::new, |p| {
            p.offers
                .iter()
                .map(|o| {
                    let def = ui.in_colour(&o.def);
                    let n = rugzak.count(&def) + in_kast(&def);
                    Kaart {
                        name: catalogue()
                            .get(&o.def)
                            .map_or(o.def.clone(), |d| d.name.clone()),
                        icon: def,
                        price: o.price,
                        badge: owned_text(n),
                        owned: false,
                    }
                })
                .collect()
        })
    };
    for (mut node, action) in &mut nodes.p1() {
        match action {
            MarktButton::Offer(i) => node.display = show(cards.get(*i).is_some()),
            MarktButton::Page(i) => {
                let here = markt()
                    .pages()
                    .get(*i)
                    .is_some_and(|p| p.kleding == ui.kleding && !ui.plek);
                node.display = show(here);
            }
            MarktButton::PlekPagina(_) => node.display = show(ui.plek),
            _ => {}
        }
    }
    for mut node in &mut nodes.p4() {
        node.display = show(ui.kleding && !ui.plek);
    }
    let colourful = page.is_some_and(|p| {
        p.offers
            .iter()
            .any(|o| catalogue().get(&o.def).is_some_and(|d| d.colours > 0))
    });
    for mut node in &mut nodes.p3() {
        node.display = show(colourful);
    }
    for (mut node, OwnedBadge(i)) in &mut nodes.p2() {
        node.display = show(cards.get(*i).is_some_and(|c| c.badge.is_some()));
    }
    for (mut icon, OfferIcon(i)) in &mut icons {
        let def = cards.get(*i).map(|c| c.icon.clone());
        if icon.def != def {
            icon.def = def;
        }
    }
    for (mut text, OfferName(i)) in &mut texts.p0() {
        if let Some(c) = cards.get(*i) {
            c.name.clone_into(&mut text.0);
        }
    }
    let member = is_member(session.as_deref());
    for (mut text, OfferPrice(i)) in &mut texts.p1() {
        if let Some(c) = cards.get(*i) {
            text.0 = price_text(c.price);
        }
    }
    // Spul you cannot pay for yet looks grey, but can still be clicked
    // to hear how many Knopen are missing. Een patroon dat al van je is,
    // ook.
    for (action, mut off) in &mut tiles {
        if let MarktButton::Offer(i) = action {
            let affordable = cards
                .get(*i)
                .is_none_or(|c| !c.owned && (!member || knopen.0.is_some_and(|k| k >= c.price)));
            off.set_if_neq(Off(!affordable));
        }
    }
    for (mut text, OwnedLabel(i)) in &mut texts.p2() {
        text.0 = cards
            .get(*i)
            .and_then(|c| c.badge.clone())
            .unwrap_or_default();
    }
    let balance = match knopen.0 {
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

/// Een kaart in de Markt, van spul, kleding of een patroon.
struct Kaart {
    /// Wat [`ItemIcon`] tekent: een sleutel uit de catalogus of een patroon.
    icon: String,
    name: String,
    price: u32,
    /// Het labeltje rechtsboven, zoals "2x" of "van jou".
    badge: Option<String>,
    /// Een patroon dat al van je is.
    owned: bool,
}

fn colour_buttons(ui: Res<MarktUi>, mut buttons: Query<(&MarktButton, &mut On)>) {
    for (action, mut on) in &mut buttons {
        let active = match action {
            MarktButton::Page(i) => *i == ui.page,
            MarktButton::Colour(n) => *n == ui.colour,
            MarktButton::Soort(kleding) => *kleding == ui.kleding && !ui.plek,
            MarktButton::Plek => ui.plek,
            MarktButton::PlekPagina(soort) => *soort == ui.plek_soort,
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
    fn a_second_click_waits_for_the_first_purchase() {
        let mut ui = MarktUi::default();
        let first = ui.buy("stoel").expect("buys");
        assert!(ui.buy("stoel").is_none(), "the double click is ignored");
        let ClientMsg::Buy { key, .. } = first else {
            panic!("a purchase");
        };
        ui.pending = None;
        let ClientMsg::Buy { key: next, .. } = ui.buy("stoel").expect("buys again") else {
            panic!("a purchase");
        };
        assert_ne!(key, next, "every purchase has its own key");
    }

    #[test]
    fn the_chosen_colour_is_bought_where_the_item_has_it() {
        let mut ui = MarktUi::default();
        assert_eq!(ui.in_colour("stoel"), "stoel");
        ui.colour = 2;
        assert_eq!(ui.in_colour("stoel"), "stoel#2");
        assert_eq!(ui.in_colour("piano"), "piano", "a piano has one colour");
        let Some(ClientMsg::Buy { def, .. }) = ui.buy(&ui.in_colour("bank")) else {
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
