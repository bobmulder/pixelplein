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
use pixelplein_protocol::{ClientMsg, ErrorCode, Markt, ServerMsg};

use crate::net::{Incoming, Outgoing, Session};
use crate::palette;
use crate::room::{self, MyKnopen, MyRugzak};
use crate::spul::catalogue;
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};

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
        }
    }
}

impl MarktUi {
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
        self.message = format!("{name} kopen...");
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
}

#[derive(Component)]
struct MarktPanel;

#[derive(Component)]
struct OfferLabel(usize);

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
            corner.spawn(button("Markt", MarktButton::Toggle, 76.0));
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
                        width: Val::Px(440.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    panel.spawn(text("Markt", 16.0, palette::PANEL_TEXT));
                    panel.spawn((Balance, text("", 14.0, palette::PANEL_TEXT)));
                    panel.spawn((
                        EarnHint,
                        text(&earn_hint(), 12.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(410.0),
                            ..default()
                        },
                    ));
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|tabs| {
                            for (i, page) in markt().pages().iter().enumerate() {
                                tabs.spawn(button(&page.name, MarktButton::Page(i), 98.0));
                            }
                        });
                    for i in 0..MAX_OFFERS {
                        panel
                            .spawn((
                                ClickButton,
                                MarktButton::Offer(i),
                                Node {
                                    width: Val::Px(412.0),
                                    height: Val::Px(28.0),
                                    padding: UiRect::horizontal(Val::Px(10.0)),
                                    align_items: AlignItems::Center,
                                    border_radius: BorderRadius::all(Val::Px(8.0)),
                                    ..default()
                                },
                                BackgroundColor(BUTTON),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    OfferLabel(i),
                                    text("", 13.0, palette::PANEL_TEXT),
                                    TextLayout::no_wrap(),
                                ));
                            });
                    }
                    panel.spawn((
                        MarktMessage,
                        text("", 13.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(410.0),
                            ..default()
                        },
                    ));
                    panel.spawn(button("Sluit", MarktButton::Close, 74.0));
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
    format!(
        "Meer Knopen: {DAY_BONUS} per dag dat je langskomt, {PAY} per {minutes} minuten in \
         een plek (tot {} per dag) en {} als je team Kleurvlak wint.",
        PAY * PAYS_PER_DAY,
        pixelplein_protocol::kleurvlak::REWARD,
    )
}

/// The label of an offer: its name, its price and how many the player has.
pub fn offer_text(def: &str, price: u32, owned: usize) -> String {
    let name = catalogue().get(def).map_or(def, |d| d.name.as_str());
    if owned > 0 {
        format!("{name} | {price} Knopen | {owned} in je rugzak")
    } else {
        format!("{name} | {price} Knopen")
    }
}

fn is_member(session: Option<&Session>) -> bool {
    session
        .and_then(|s| s.user.as_ref())
        .is_some_and(|u| !u.guest)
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
                    Some(price) => {
                        format!("{name} gekocht voor {price} Knopen! Het zit in je rugzak.")
                    }
                    None => format!("{name} gekocht! Het zit in je rugzak."),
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
                    ui.message = "Log in (knop Inloggen) om met Knopen te kopen.".to_owned();
                    continue;
                }
                if let Some(missing) = shortfall(offer.price, knopen.0) {
                    ui.message = format!(
                        "Daarvoor heb je nog {missing} Knopen te weinig. Kom morgen terug of \
                         blijf wat langer: dan verdien je er meer."
                    );
                    continue;
                }
                if let Some(msg) = ui.buy(&offer.def) {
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
    mut panels: Query<&mut Node, With<MarktPanel>>,
    mut offers: Query<(&mut Node, &MarktButton), Without<MarktPanel>>,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor, &OfferLabel)>,
        Query<&mut Text, With<Balance>>,
        Query<&mut Text, With<MarktMessage>>,
    )>,
) {
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    if !ui.is_changed() && !knopen.is_changed() && !rugzak.is_changed() && !session_changed {
        return;
    }
    for mut node in &mut panels {
        node.display = if ui.open {
            Display::Flex
        } else {
            Display::None
        };
    }
    let page = markt().pages().get(ui.page);
    let count = page.map_or(0, |p| p.offers.len());
    for (mut node, action) in &mut offers {
        if let MarktButton::Offer(i) = action {
            node.display = if *i < count {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
    let member = is_member(session.as_deref());
    for (mut text, mut colour, OfferLabel(i)) in &mut texts.p0() {
        if let Some(offer) = page.and_then(|p| p.offers.get(*i)) {
            let label = offer_text(&offer.def, offer.price, rugzak.count(&offer.def));
            // Too dear: dimmed, with what is missing.
            let missing = shortfall(offer.price, knopen.0.filter(|_| member));
            text.0 = match missing {
                Some(n) => format!("{label} | nog {n} nodig"),
                None => label,
            };
            colour.0 = if missing.is_some() {
                palette::PANEL_HINT
            } else {
                palette::PANEL_TEXT
            };
        }
    }
    let balance = match knopen.0 {
        Some(k) if is_member(session.as_deref()) => format!("Je hebt {k} Knopen."),
        _ => "Met een account krijg je Knopen om spul te kopen.".to_owned(),
    };
    for mut text in &mut texts.p1() {
        text.0.clone_from(&balance);
    }
    for mut text in &mut texts.p2() {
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
    fn offers_show_name_price_and_how_many_you_have() {
        assert_eq!(offer_text("stoel", 10, 0), "Stoel | 10 Knopen");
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
        assert_eq!(
            offer_text("lamp", 12, 2),
            "Lamp | 12 Knopen | 2 in je rugzak"
        );
        assert!(markt().pages().iter().all(|p| p.offers.len() <= MAX_OFFERS));
    }
}
