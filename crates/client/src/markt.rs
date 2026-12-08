//! The Markt (design M10): the button "Markt" at the top opens a panel with
//! the spul for sale, by page, and what the player has in Knopen. A click
//! on an offer buys one; it goes into the rugzak. Online only.
//!
//! Every click gets its own purchase key, and while a purchase waits for
//! the server, further clicks are ignored: a double click buys once. The
//! server would not charge the same key twice either.

use std::sync::OnceLock;

use bevy::prelude::*;
use pixelplein_protocol::markt::{DAY_BONUS, PAY, PAY_INTERVAL_SECS, PAYS_PER_DAY};
use pixelplein_protocol::{ClientMsg, ErrorCode, MAX_COLOURS, Markt, ServerMsg, colour_key};

use crate::icoon::{IconPlugin, ItemIcon};
use crate::net::{Incoming, Outgoing, Session};
use crate::palette;
use crate::room::{self, MyKnopen, MyRugzak};
use crate::spul::{catalogue, colour_swatch};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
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

/// Clicks on offers closer together than this are one double click.
pub const DOUBLE_CLICK: f64 = 0.45;

/// Most offers on one page.
const MAX_OFFERS: usize = 8;

const BUTTON: Color = Color::srgb(0.27, 0.33, 0.45);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.43, 0.57);
const BUTTON_ACTIVE: Color = Color::srgb(0.96, 0.55, 0.22);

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
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (receive, press_buttons, close_for_other_panels)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panel, colour_buttons).in_set(room::RoomSystems::Views),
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

fn button(label: &str, action: MarktButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(28.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
        children![text(label, 13.0, palette::PANEL_TEXT)],
    )
}

/// Width of the panel.
const PANEL_WIDTH: f32 = 468.0;
/// Width of an offer card: four in a row.
const CARD_WIDTH: f32 = 103.0;
/// Size of the picture on a card.
const ICON: u32 = 80;
/// The light square behind a picture, like a bit of floor.
const ICON_BACK: Color = Color::srgb(0.965, 0.922, 0.847);

fn spawn_card(grid: &mut ChildSpawnerCommands, i: usize) {
    grid.spawn((
        ClickButton,
        MarktButton::Offer(i),
        Node {
            width: Val::Px(CARD_WIDTH),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            padding: UiRect::all(Val::Px(6.0)),
            overflow: Overflow::clip(),
            border_radius: BorderRadius::all(Val::Px(10.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
    ))
    .with_children(|card| {
        card.spawn((
            Node {
                width: Val::Px(ICON as f32 + 6.0),
                height: Val::Px(ICON as f32 + 6.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(ICON_BACK),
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
                    Node {
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        top: Val::Px(3.0),
                        right: Val::Px(3.0),
                        padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(BUTTON_ACTIVE),
                ))
                .with_children(|badge| {
                    badge.spawn((OwnedLabel(i), text("", 11.0, palette::PANEL_TEXT)));
                });
        });
        card.spawn((
            OfferName(i),
            text("", 12.0, palette::PANEL_TEXT),
            TextLayout::no_wrap(),
        ));
        card.spawn((
            OfferPrice(i),
            text("", 12.0, palette::GOLD),
            TextLayout::no_wrap(),
        ));
    });
}

fn spawn_panel(mut commands: Commands) {
    // The button, left of the account button in the top right corner.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            right: Val::Px(290.0),
            ..default()
        })
        .with_children(|corner| {
            corner.spawn(button(Tekst::Markt.tekst(), MarktButton::Toggle, 76.0));
        });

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
                    Solid,
                    Node {
                        display: Display::None,
                        width: Val::Px(PANEL_WIDTH),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        padding: UiRect::all(Val::Px(16.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    panel
                        .spawn(Node {
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Baseline,
                            ..default()
                        })
                        .with_children(|top| {
                            top.spawn(text(Tekst::Markt.tekst(), 18.0, palette::PANEL_TEXT));
                            top.spawn((Balance, text("", 14.0, palette::GOLD)));
                        });
                    panel.spawn((EarnHint, text(&earn_hint(), 12.0, palette::PANEL_HINT)));
                    // Tabs fill the row and wrap onto a next row when
                    // there are many pages.
                    panel
                        .spawn(Node {
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|tabs| {
                            for (i, page) in markt().pages().iter().enumerate() {
                                tabs.spawn((
                                    ClickButton,
                                    MarktButton::Page(i),
                                    Node {
                                        flex_grow: 1.0,
                                        height: Val::Px(28.0),
                                        padding: UiRect::horizontal(Val::Px(8.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        border_radius: BorderRadius::all(Val::Px(8.0)),
                                        ..default()
                                    },
                                    BackgroundColor(BUTTON),
                                    children![(
                                        text(&page.name, 13.0, palette::PANEL_TEXT),
                                        TextLayout::no_wrap(),
                                    )],
                                ));
                            }
                        });
                    panel
                        .spawn((
                            ColourRow,
                            Node {
                                column_gap: Val::Px(6.0),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            row.spawn(text(Tekst::Kleur.tekst(), 13.0, palette::PANEL_HINT));
                            for n in 0..=MAX_COLOURS {
                                row.spawn((
                                    ClickButton,
                                    MarktButton::Colour(n),
                                    Node {
                                        width: Val::Px(26.0),
                                        height: Val::Px(26.0),
                                        padding: UiRect::all(Val::Px(3.0)),
                                        border_radius: BorderRadius::all(Val::Px(13.0)),
                                        ..default()
                                    },
                                    BackgroundColor(BUTTON),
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
                            column_gap: Val::Px(8.0),
                            row_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|grid| {
                            for i in 0..MAX_OFFERS {
                                spawn_card(grid, i);
                            }
                        });
                    panel.spawn((
                        MarktMessage,
                        text("", 13.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(PANEL_WIDTH - 32.0),
                            ..default()
                        },
                    ));
                    panel.spawn(button(Tekst::Sluit.tekst(), MarktButton::Close, 74.0));
                });
        });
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

fn receive(mut incoming: MessageReader<Incoming>, mut ui: ResMut<MarktUi>) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Bought { key, item } if ui.pending == Some(*key) => {
                ui.pending = None;
                let name = catalogue()
                    .get(&item.def)
                    .map_or(item.def.as_str(), |d| d.name.as_str());
                ui.message = match markt().price(&item.def) {
                    Some(price) => tekst!(GekochtVoorZitRugzak, name, price),
                    None => tekst!(GekochtZitRugzak, name),
                };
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
            }
            // A new connection: nothing is underway any more.
            ServerMsg::Welcome { .. } => ui.pending = None,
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
                if ui.pending.is_none() {
                    ui.message.clear();
                }
            }
            MarktButton::Close => ui.open = false,
            MarktButton::Page(i) => ui.page = i.min(markt().pages().len().saturating_sub(1)),
            MarktButton::Colour(n) => ui.colour = n.min(MAX_COLOURS),
            MarktButton::Offer(i) => {
                let double = ui.last_offer_click.is_some_and(|t| now - t < DOUBLE_CLICK);
                ui.last_offer_click = Some(now);
                if double {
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

#[allow(clippy::type_complexity)]
fn show_panel(
    ui: Res<MarktUi>,
    knopen: Res<MyKnopen>,
    rugzak: Res<MyRugzak>,
    session: Option<Res<Session>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<MarktPanel>>,
        Query<(&mut Node, &MarktButton)>,
        Query<(&mut Node, &OwnedBadge)>,
        Query<&mut Node, With<ColourRow>>,
    )>,
    mut icons: Query<(&mut ItemIcon, &OfferIcon)>,
    mut texts: ParamSet<(
        Query<(&mut Text, &OfferName)>,
        Query<(&mut Text, &mut TextColor, &OfferPrice)>,
        Query<(&mut Text, &OwnedLabel)>,
        Query<&mut Text, With<Balance>>,
        Query<&mut Text, With<MarktMessage>>,
    )>,
) {
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    if !ui.is_changed() && !knopen.is_changed() && !rugzak.is_changed() && !session_changed {
        return;
    }
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = show(ui.open);
    }
    let page = markt().pages().get(ui.page);
    let offer = |i: usize| page.and_then(|p| p.offers.get(i));
    for (mut node, action) in &mut nodes.p1() {
        if let MarktButton::Offer(i) = action {
            node.display = show(offer(*i).is_some());
        }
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
    let owned = |i: usize| shown(i).map_or(0, |def| rugzak.count(&def));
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
    for (mut text, mut colour, OfferPrice(i)) in &mut texts.p1() {
        if let Some(o) = offer(*i) {
            text.0 = price_text(o.price);
            let affordable = !member || knopen.0.is_some_and(|k| k >= o.price);
            colour.0 = if affordable {
                palette::GOLD
            } else {
                palette::PANEL_HINT
            };
        }
    }
    for (mut text, OwnedLabel(i)) in &mut texts.p2() {
        text.0 = owned_text(owned(*i)).unwrap_or_default();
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

fn colour_buttons(
    pointer: Res<PointerOnUi>,
    ui: Res<MarktUi>,
    mut buttons: Query<(Entity, &MarktButton, &mut BackgroundColor)>,
) {
    for (entity, action, mut background) in &mut buttons {
        let active = match action {
            MarktButton::Page(i) => *i == ui.page,
            MarktButton::Colour(n) => *n == ui.colour,
            MarktButton::Toggle => ui.open,
            _ => false,
        };
        let colour = if active || pointer.pressed == Some(entity) {
            BUTTON_ACTIVE
        } else if pointer.button == Some(entity) {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        if background.0 != colour {
            background.0 = colour;
        }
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
}
