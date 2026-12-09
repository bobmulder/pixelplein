//! Meldingen: short notes about what just happened ("Je hebt je
//! zwemkleding aan", "Trek eerst je zwemkleding aan", "Kopen lukte niet").
//!
//! The screen has three places for words, each with one job:
//!
//! - the status bar at the top left ([`crate::hud`]) only says where you
//!   are and how many are there, or, without a plek, how the connection
//!   is ([`crate::room::StatusLine`]);
//! - a [`Melding`] shows at the top in the middle (on a phone at the
//!   bottom, above the status bar) and goes by itself; a click takes it
//!   away sooner;
//! - a question that only matters at one thing, such as the springplank,
//!   sits next to that thing and only while you are close.
//!
//! A module writes a [`Melding`] as a message; this module shows it. Each
//! [`Soort`] has its colour and its own icon, so the kind shows without
//! colour too. At most [`MAX_MELDINGEN`] at once, the newest at the
//! bottom; the same text again does not show twice but starts its time
//! over. The design is on the page "Meldingen" of the UI kit
//! (`ui-kit/meldingen-hoekig.png` and `-rond.png` in the project files).

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use pixelplein_protocol::ClientMsg;

use crate::net::Outgoing;
use crate::ui_hit::{ButtonClicked, ClickButton};
use crate::uikit::{self, INK, Label, Look};

pub use crate::uikit::MeldingSoort as Soort;

/// Most meldingen on screen at once; the oldest goes first.
pub const MAX_MELDINGEN: usize = 3;
/// Where the meldingen start on a wide screen, from the top: under the
/// status bar.
pub const MELDING_TOP: f32 = 60.0;
/// Widest a melding gets, in logical pixels.
pub const MELDING_WIDTH: f32 = 440.0;

/// A short note for the player. Write it as a message:
/// `meldingen.write(Melding::let_op(tekst))`.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct Melding {
    pub tekst: String,
    pub soort: Soort,
    /// A button in the melding and what it sends to the server.
    pub knop: Option<Knop>,
}

/// The button of an [`Soort::Actie`] melding.
#[derive(Clone, Debug, PartialEq)]
pub struct Knop {
    pub tekst: String,
    pub doet: Doet,
}

/// What the button of a melding does.
#[derive(Clone, Debug, PartialEq)]
pub enum Doet {
    /// Sends this to the server.
    Stuur(ClientMsg),
    /// Loads the page again, for a new version of Pixelplein.
    Vernieuw,
}

impl Melding {
    fn of(soort: Soort, tekst: impl Into<String>) -> Self {
        Self {
            tekst: tekst.into(),
            soort,
            knop: None,
        }
    }
    /// Just so you know.
    pub fn info(tekst: impl Into<String>) -> Self {
        Self::of(Soort::Info, tekst)
    }
    /// Something went well.
    pub fn gelukt(tekst: impl Into<String>) -> Self {
        Self::of(Soort::Gelukt, tekst)
    }
    /// Something to do first, or that cannot be done like this.
    pub fn let_op(tekst: impl Into<String>) -> Self {
        Self::of(Soort::LetOp, tekst)
    }
    /// Something went wrong.
    pub fn fout(tekst: impl Into<String>) -> Self {
        Self::of(Soort::Fout, tekst)
    }
    /// Asks for something: a click on `knop` sends `stuurt`.
    pub fn actie(tekst: impl Into<String>, knop: impl Into<String>, stuurt: ClientMsg) -> Self {
        Self {
            knop: Some(Knop {
                tekst: knop.into(),
                doet: Doet::Stuur(stuurt),
            }),
            ..Self::of(Soort::Actie, tekst)
        }
    }

    /// A new version is out: a button renews the page. It stays until
    /// then.
    pub fn vernieuwen(tekst: impl Into<String>) -> Self {
        Self {
            knop: Some(Knop {
                tekst: pixelplein_tekst::Tekst::Vernieuwen.tekst().to_owned(),
                doet: Doet::Vernieuw,
            }),
            ..Self::of(Soort::Actie, tekst)
        }
    }

    /// How long it stays, in seconds.
    pub fn seconden(&self) -> f32 {
        if self.knop.as_ref().is_some_and(|k| k.doet == Doet::Vernieuw) {
            return f32::INFINITY;
        }
        if self.knop.is_some() {
            return 10.0;
        }
        match self.soort {
            Soort::Info | Soort::Gelukt => 4.0,
            Soort::LetOp | Soort::Fout | Soort::Actie => 6.0,
        }
    }
}

/// How strongly a kind asks for attention.
fn rank(soort: Soort) -> u8 {
    match soort {
        Soort::Info => 0,
        Soort::Gelukt => 1,
        Soort::Actie => 2,
        Soort::LetOp => 3,
        Soort::Fout => 4,
    }
}

/// A melding on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Getoond {
    pub id: u64,
    pub melding: Melding,
    /// Seconds until it goes.
    pub over: f32,
}

/// The meldingen on screen, oldest first.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct Meldingen {
    pub lijst: Vec<Getoond>,
    next: u64,
}

impl Meldingen {
    /// Shows `melding`: the same text again only starts its time over.
    pub fn add(&mut self, melding: Melding) {
        if melding.tekst.trim().is_empty() {
            return;
        }
        if let Some(shown) = self
            .lijst
            .iter_mut()
            .find(|g| g.melding.tekst == melding.tekst)
        {
            // The same news from two sides (the server's error and the
            // panel that asked) keeps the stronger kind.
            let soort = if rank(shown.melding.soort) > rank(melding.soort) {
                shown.melding.soort
            } else {
                melding.soort
            };
            shown.melding = Melding { soort, ..melding };
            shown.over = shown.melding.seconden();
            return;
        }
        self.next += 1;
        self.lijst.push(Getoond {
            id: self.next,
            over: melding.seconden(),
            melding,
        });
        if self.lijst.len() > MAX_MELDINGEN {
            self.lijst.remove(0);
        }
    }

    /// `seconds` went by: what has had its time goes.
    pub fn tick(&mut self, seconds: f32) {
        for shown in &mut self.lijst {
            shown.over -= seconds;
        }
        self.lijst.retain(|g| g.over > 0.0);
    }

    /// Takes melding `id` away.
    pub fn remove(&mut self, id: u64) {
        self.lijst.retain(|g| g.id != id);
    }
}

/// Shows [`Melding`]s.
pub struct MeldingPlugin;

impl Plugin for MeldingPlugin {
    fn build(&self, app: &mut App) {
        crate::room::register(app);
        app.add_message::<Outgoing>()
            .init_resource::<Meldingen>()
            .add_systems(Startup, spawn_stack)
            .add_systems(Update, (take_in, press, age, show, place_stack).chain());
    }
}

/// The column that holds the meldingen.
#[derive(Component)]
struct Stack;

/// One melding on screen, by its id, with its kind and whether it has a
/// button.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct Card(u64, Soort, bool);

impl Card {
    fn of(shown: &Getoond) -> Self {
        Self(shown.id, shown.melding.soort, shown.melding.knop.is_some())
    }
}

/// The button in a melding, by the melding's id.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct CardButton(u64);

fn spawn_stack(mut commands: Commands) {
    commands.spawn((
        Stack,
        GlobalZIndex(50),
        // On a phone: at the bottom, above the status bar.
        crate::mobiel::Verschuif::bottom(crate::mobiel::NOTICE_BOTTOM_COMPACT),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(MELDING_TOP),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(12.0),
            padding: UiRect::horizontal(Val::Px(12.0)),
            ..default()
        },
    ));
}

fn take_in(mut new: MessageReader<Melding>, mut meldingen: ResMut<Meldingen>) {
    for melding in new.read() {
        meldingen.add(melding.clone());
    }
}

fn press(
    mut clicked: MessageReader<ButtonClicked>,
    cards: Query<&Card>,
    buttons: Query<&CardButton>,
    mut meldingen: ResMut<Meldingen>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if let Ok(CardButton(id)) = buttons.get(*entity) {
            let knop = meldingen
                .lijst
                .iter()
                .find(|g| g.id == *id)
                .and_then(|g| g.melding.knop.clone());
            match knop.map(|k| k.doet) {
                Some(Doet::Stuur(msg)) => {
                    outgoing.write(Outgoing(msg));
                }
                Some(Doet::Vernieuw) => vernieuw_pagina(),
                None => {}
            }
            meldingen.remove(*id);
        } else if let Ok(card) = cards.get(*entity) {
            meldingen.remove(card.0);
        }
    }
}

/// Loads the page again (in the browser; natively there is no page).
fn vernieuw_pagina() {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}

fn age(time: Res<Time>, mut meldingen: ResMut<Meldingen>) {
    if meldingen.lijst.is_empty() {
        return;
    }
    meldingen.tick(time.delta_secs());
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    meldingen: Res<Meldingen>,
    stack: Query<Entity, With<Stack>>,
    cards: Query<(Entity, &Card)>,
    images: Option<ResMut<Assets<Image>>>,
    mut icons: Local<Vec<(Soort, Handle<Image>)>>,
) {
    if !meldingen.is_changed() {
        return;
    }
    let Ok(stack) = stack.single() else {
        return;
    };
    // Gone, or changed in kind: drawn again below.
    let mut kept = Vec::new();
    for (entity, card) in &cards {
        if meldingen.lijst.iter().any(|g| Card::of(g) == *card) {
            kept.push((entity, *card));
        } else {
            commands.entity(entity).despawn();
        }
    }
    let mut images = images;
    for shown in &meldingen.lijst {
        if kept.iter().any(|(_, c)| *c == Card::of(shown)) {
            continue;
        }
        let soort = shown.melding.soort;
        let icon = images.as_mut().map(|images| {
            if let Some((_, handle)) = icons.iter().find(|(s, _)| *s == soort) {
                return handle.clone();
            }
            let handle = images.add(icon_image(soort));
            icons.push((soort, handle.clone()));
            handle
        });
        let card = commands
            .spawn((
                Card::of(shown),
                ClickButton,
                Look::Melding(soort),
                uikit::Tip(pixelplein_tekst::Tekst::KlikWeg.tekst().to_owned()),
                Node {
                    width: Val::Percent(100.0),
                    max_width: Val::Px(MELDING_WIDTH),
                    padding: UiRect::new(Val::Px(9.0), Val::Px(12.0), Val::Px(9.0), Val::Px(9.0)),
                    column_gap: Val::Px(12.0),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|card| {
                let mut block = card.spawn((
                    Look::MeldingIcoon(soort),
                    Node {
                        width: Val::Px(32.0),
                        height: Val::Px(32.0),
                        flex_shrink: 0.0,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ));
                if let Some(icon) = icon {
                    block.with_child((
                        ImageNode::new(icon),
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                    ));
                }
                card.spawn((
                    Label,
                    uikit::bold(shown.melding.tekst.clone(), 15.0, INK),
                    Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        ..default()
                    },
                ));
                if let Some(knop) = &shown.melding.knop {
                    card.spawn((
                        CardButton(shown.id),
                        uikit::button(Look::Primary, knop.tekst.clone(), None),
                    ));
                }
            })
            .id();
        commands.entity(stack).add_child(card);
    }
}

/// On a phone the stack sits at the bottom and grows upward; the newest
/// stays nearest the status bar either way.
fn place_stack(
    compact: Option<Res<crate::mobiel::Compact>>,
    mut stack: Query<&mut Node, With<Stack>>,
) {
    let Some(compact) = compact else {
        return;
    };
    if !compact.is_changed() {
        return;
    }
    for mut node in &mut stack {
        let direction = if compact.0 {
            FlexDirection::ColumnReverse
        } else {
            FlexDirection::Column
        };
        if node.flex_direction != direction {
            node.flex_direction = direction;
        }
    }
}

/// The icon of each kind, 10×10: `#` ink.
pub fn icon_grid(soort: Soort) -> [&'static str; 10] {
    match soort {
        Soort::Info => [
            "....##....",
            "....##....",
            "..........",
            "...###....",
            "....##....",
            "....##....",
            "....##....",
            "....##....",
            "...####...",
            "..........",
        ],
        Soort::Gelukt => [
            "..........",
            "........##",
            ".......##.",
            "......##..",
            "##...##...",
            ".##.##....",
            "..###.....",
            "...#......",
            "..........",
            "..........",
        ],
        Soort::LetOp => [
            "....##....",
            "....##....",
            "....##....",
            "....##....",
            "....##....",
            "....##....",
            "..........",
            "....##....",
            "....##....",
            "..........",
        ],
        Soort::Fout => [
            "..........",
            ".##....##.",
            "..##..##..",
            "...####...",
            "....##....",
            "...####...",
            "..##..##..",
            ".##....##.",
            "..........",
            "..........",
        ],
        Soort::Actie => [
            "..........",
            ".....#....",
            ".....##...",
            "#########.",
            "##########",
            "#########.",
            ".....##...",
            ".....#....",
            "..........",
            "..........",
        ],
    }
}

fn icon_image(soort: Soort) -> Image {
    let grid = icon_grid(soort);
    let ink = INK.to_srgba().to_u8_array();
    let mut bytes = Vec::with_capacity(10 * 10 * 4);
    for row in grid {
        for b in row.bytes() {
            bytes.extend_from_slice(if b == b'#' { &ink } else { &[0; 4] });
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: 10,
            height: 10,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_text_again_starts_over_instead_of_showing_twice() {
        let mut m = Meldingen::default();
        m.add(Melding::let_op("Trek eerst je zwemkleding aan."));
        m.tick(5.0);
        m.add(Melding::let_op("Trek eerst je zwemkleding aan."));
        assert_eq!(m.lijst.len(), 1);
        assert_eq!(m.lijst[0].over, 6.0);
        // Told again as plain news, it stays a "let op".
        m.add(Melding::info("Trek eerst je zwemkleding aan."));
        assert_eq!(m.lijst[0].melding.soort, Soort::LetOp);
    }

    #[test]
    fn at_most_three_and_the_oldest_goes_first() {
        let mut m = Meldingen::default();
        for t in ["een", "twee", "drie", "vier"] {
            m.add(Melding::info(t));
        }
        let texts: Vec<_> = m.lijst.iter().map(|g| g.melding.tekst.as_str()).collect();
        assert_eq!(texts, ["twee", "drie", "vier"]);
    }

    #[test]
    fn meldingen_go_by_themselves_each_after_its_time() {
        let mut m = Meldingen::default();
        m.add(Melding::gelukt("Gekocht"));
        m.add(Melding::fout("Mislukt"));
        m.tick(4.5);
        assert_eq!(m.lijst.len(), 1);
        assert_eq!(m.lijst[0].melding.soort, Soort::Fout);
        m.tick(2.0);
        assert!(m.lijst.is_empty());
        // Nothing to say, nothing shown.
        m.add(Melding::info("  "));
        assert!(m.lijst.is_empty());
    }

    #[test]
    fn a_melding_with_a_button_stays_longer() {
        let m = Melding::actie(
            "Noor nodigt je uit",
            "Ga erheen",
            ClientMsg::JoinRoom {
                room_id: pixelplein_protocol::RoomId(7),
                password: None,
            },
        );
        assert_eq!(m.soort, Soort::Actie);
        assert_eq!(m.seconden(), 10.0);
    }

    #[test]
    fn a_new_version_stays_until_the_page_is_renewed() {
        let mut m = Meldingen::default();
        m.add(Melding::vernieuwen(
            "Er is een nieuwe versie van Pixelplein.",
        ));
        m.tick(3600.0);
        assert_eq!(m.lijst.len(), 1);
        assert_eq!(
            m.lijst[0].melding.knop.as_ref().map(|k| &k.doet),
            Some(&Doet::Vernieuw)
        );
    }

    #[test]
    fn every_icon_is_square_and_has_ink() {
        for soort in [
            Soort::Info,
            Soort::Gelukt,
            Soort::LetOp,
            Soort::Fout,
            Soort::Actie,
        ] {
            let grid = icon_grid(soort);
            assert!(grid.iter().all(|row| row.len() == 10));
            assert!(grid.iter().any(|row| row.contains('#')));
        }
    }
}
