//! The UI kit: every panel, button, tab, tile, field, badge, tooltip and
//! message on screen takes its look from here (design system "Grote
//! koppen", UI style "Blokdoos": cream blocks, a 2 px ink rim and a hard
//! shadow to the bottom right).
//!
//! A node gets a look by carrying a [`Look`]. Each frame [`apply_looks`]
//! gives it the colours, rim, shadow and press offset that belong to its
//! look and state: hovered or pressed (from [`PointerOnUi`]), [`On`]
//! (chosen, open, focused) and [`Off`] (cannot be used now). Modules only
//! say *what* a node is and which state it is in; they never pick colours.
//! To restyle the game, change [`visual`].
//!
//! Text in a button that should follow the button's colours carries
//! [`Label`]; text in the heading font carries [`Heading`]. [`PixelIcon`]s
//! are small pixel pictures drawn from 12×12 grids. [`Tip`] shows a
//! tooltip over whatever it is on. Meldingen (short notes about what just
//! happened) live in [`crate::melding`]; their looks are
//! [`Look::Melding`] and [`Look::MeldingIcoon`].

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::{ComputedNode, UiGlobalTransform, UiSystems};

use crate::ui_hit::{PointerOnUi, Solid};
use pixelplein_tekst::Tekst;

/// The inside of a window: warm pastel yellow.
pub const CREAM: Color = Color::srgb(1.0, 0.957, 0.788);
/// The shadow face at the bottom of a window.
const CREAM_SIDE: Color = Color::srgb(0.945, 0.863, 0.592);
/// The room colour: the floor behind a picture of spul.
pub const ROOM: Color = Color::srgb(0.835, 0.906, 0.929);
/// Ink: rims, shadows and text. Never pure black.
pub const INK: Color = Color::srgb(0.169, 0.137, 0.251);
/// Quiet text: hints and captions.
pub const MUTED: Color = Color::srgb(0.353, 0.329, 0.439);
/// Fields, tiles and quiet buttons.
pub const WHITE: Color = Color::srgb(1.0, 1.0, 1.0);
/// Text on dark blocks.
pub const LIGHT_TEXT: Color = Color::srgb(1.0, 0.976, 0.933);
/// Prices: dark enough to read on white and yellow.
pub const PRICE: Color = INK;

/// A block colour with its three tones: the lit top, the face itself and
/// the shadow side, as on spul in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub light: Color,
    pub base: Color,
    pub dark: Color,
}

impl Tones {
    /// Three tones around one colour, for something whose colour is not
    /// one of the [`Accent`]s (such as [`BarColour`]).
    pub fn from_base(base: Color) -> Self {
        Self {
            light: crate::palette::lighter(base, 0.35),
            base,
            dark: crate::palette::darker(base, 0.25),
        }
    }
}

/// A title bar in a colour of its own instead of its [`Accent`]: the
/// visitekaartje takes the colour of someone's clothes.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct BarColour(pub Color);

const fn tones(light: (f32, f32, f32), base: (f32, f32, f32), dark: (f32, f32, f32)) -> Tones {
    Tones {
        light: Color::srgb(light.0, light.1, light.2),
        base: Color::srgb(base.0, base.1, base.2),
        dark: Color::srgb(dark.0, dark.1, dark.2),
    }
}

/// The colours of the kit, from the palette of the design system.
pub mod colour {
    use super::{Tones, tones};
    /// The Markt, open toggles.
    pub const ORANGE: Tones = tones(
        (0.945, 0.733, 0.412),
        (0.941, 0.627, 0.188),
        (0.694, 0.435, 0.157),
    );
    /// The main button: buy, send, agree.
    pub const GREEN: Tones = tones(
        (0.482, 0.812, 0.565),
        (0.290, 0.753, 0.478),
        (0.216, 0.565, 0.388),
    );
    /// Chosen tabs, the rugzak.
    pub const BLUE: Tones = tones(
        (0.408, 0.671, 0.796),
        (0.227, 0.416, 0.690),
        (0.173, 0.306, 0.529),
    );
    /// Ruilen.
    pub const VIOLET: Tones = tones(
        (0.757, 0.573, 0.949),
        (0.541, 0.416, 0.941),
        (0.392, 0.294, 0.694),
    );
    /// Buren, the close button, counts.
    pub const PINK: Tones = tones(
        (0.992, 0.573, 0.620),
        (1.0, 0.416, 0.541),
        (0.733, 0.294, 0.416),
    );
    /// The balance and prices.
    pub const YELLOW: Tones = tones(
        (0.988, 0.878, 0.482),
        (1.0, 0.847, 0.290),
        (0.733, 0.580, 0.216),
    );
    /// Danger and mistakes.
    pub const TERRA: Tones = tones(
        (0.878, 0.553, 0.455),
        (0.847, 0.353, 0.251),
        (0.631, 0.255, 0.212),
    );
    /// Just so you know.
    pub const SKY: Tones = tones(
        (0.663, 0.949, 0.937),
        (0.541, 0.863, 0.941),
        (0.380, 0.612, 0.694),
    );
    /// Quiet buttons.
    pub const PAPER: Tones = tones(
        (1.0, 1.0, 1.0),
        (0.965, 0.949, 0.918),
        (0.702, 0.655, 0.639),
    );
    /// Things that cannot be used now.
    pub const GREY: Tones = tones(
        (0.902, 0.882, 0.922),
        (0.847, 0.824, 0.871),
        (0.710, 0.678, 0.749),
    );
}

/// Old names, for the accent the game used before the kit.
pub const ORANGE: Color = colour::ORANGE.base;
pub const GREEN: Color = colour::GREEN.base;
pub const PINK: Color = colour::PINK.base;
pub const TERRA: Color = colour::TERRA.base;
pub const YELLOW: Color = colour::YELLOW.base;
/// Rim and text of things that cannot be used now.
pub const DISABLED_INK: Color = Color::srgb(0.549, 0.518, 0.6);

/// The ink rim around every block.
pub const RIM: f32 = 3.0;
/// The lit edge at the top of a block.
const TOP: f32 = 3.0;
/// The shadow side at the bottom of a block.
const SIDE: f32 = 5.0;
/// How far a window's shadow falls.
const DROP: f32 = 6.0;
/// The ring around a chosen tile or a field with the keyboard.
const RING: f32 = 4.0;
/// Height of a normal button.
pub const BUTTON_HEIGHT: f32 = 34.0;
/// Corners.
const ROUND_BUTTON: f32 = 12.0;
const ROUND_WINDOW: f32 = 18.0;
const ROUND_TILE: f32 = 14.0;
const ROUND_PILL: f32 = 99.0;

/// What a node is; [`apply_looks`] styles it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[require(BackgroundColor, BorderColor, BoxShadow, Outline, On, Off)]
pub enum Look {
    /// A window or bar: pastel with an ink rim, a shadow side and a drop shadow.
    Panel,
    /// The coloured bar at the top of a window, in the window's own colour.
    TitleBar(Accent),
    /// A normal, quiet button; [`On`] when what it opens is open.
    Button,
    /// The one main button of a window ("Kopen").
    Primary,
    /// A button that sends away, bans or throws away.
    Danger,
    /// The round close button of a window.
    Close,
    /// A tab or a choice in a row; [`On`] when chosen.
    Tab,
    /// A card in a grid, such as an offer on the Markt.
    Tile,
    /// The square behind a picture of spul.
    Picture,
    /// A field you type in; [`On`] while it has the keyboard.
    Field,
    /// A small block of status, such as the plek you are in.
    Pill,
    /// A part of a [`Look::Pill`] you can click, such as the plek's name
    /// in the status bar; [`On`] while what it opens is open.
    PillDeel,
    /// The balance of Knopen.
    Saldo,
    /// A small count or label on top of something.
    Badge,
    /// The tooltip itself.
    Tip,
    /// A white block inside a window that groups what belongs together,
    /// such as "Wie mag er binnen?" with its choices.
    Section,
    /// A melding: a white card whose shadow side has the colour of its
    /// kind (see [`crate::melding`]).
    Melding(MeldingSoort),
    /// The coloured block with the icon at the start of a melding.
    MeldingIcoon(MeldingSoort),
    /// A square button with only an icon, in a [`Toolbars`] row; its text
    /// becomes the tooltip. [`On`] while what it opens is open.
    Tool,
}

/// The colour of a window's title bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Accent {
    #[default]
    Orange,
    Blue,
    Violet,
    Green,
    Pink,
    Sky,
}

impl Accent {
    pub fn tones(self) -> Tones {
        match self {
            Self::Orange => colour::ORANGE,
            Self::Blue => colour::BLUE,
            Self::Violet => colour::VIOLET,
            Self::Green => colour::GREEN,
            Self::Pink => colour::PINK,
            Self::Sky => colour::SKY,
        }
    }
}

/// The node is chosen, open or focused.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct On(pub bool);

/// The node cannot be used now (too expensive, nothing to send).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off(pub bool);

/// Text that follows the colours of the button or tile it is in, in the
/// round, extra bold letter of buttons.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Label;

/// Text in the heading font (Pixelify Sans).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Heading;

/// A tooltip for this node, shown while the pointer rests on it.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Tip(pub String);

/// The kinds of melding, each with its colour and icon, so the kind shows
/// without colour too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MeldingSoort {
    /// Just so you know (sky).
    #[default]
    Info,
    /// Something went well (green).
    Gelukt,
    /// Something to do first, or that cannot be done like this (yellow).
    LetOp,
    /// Something went wrong (terra).
    Fout,
    /// Asks for something, with a button (pink).
    Actie,
}

impl MeldingSoort {
    pub fn tones(self) -> Tones {
        match self {
            Self::Info => colour::SKY,
            Self::Gelukt => colour::GREEN,
            Self::LetOp => colour::YELLOW,
            Self::Fout => colour::TERRA,
            Self::Actie => colour::PINK,
        }
    }
}

/// How long the pointer rests on a node before its tooltip shows.
pub const TIP_DELAY: f32 = 0.45;

/// The state a look is drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub hover: bool,
    pub pressed: bool,
    pub on: bool,
    pub off: bool,
}

/// Everything [`apply_looks`] sets on a node.
///
/// A block is drawn as the design system draws spul: the node's own
/// border gives the lit top edge and the shadow side at the bottom, the
/// [`Outline`] is the ink rim around it, and a [`BoxShadow`] without blur
/// is the drop shadow or the ring around something chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Visual {
    pub background: Color,
    /// Widths of the tone edges (top and bottom).
    pub edges: UiRect,
    pub edge_colours: BorderColor,
    /// Width of the ink rim, or zero.
    pub rim: f32,
    pub radius: f32,
    /// A drop shadow straight down, `(distance, colour)`.
    pub drop: Option<(f32, Color)>,
    /// A ring around the rim.
    pub ring: Option<Color>,
    /// Colour of the node's [`Label`]s.
    pub text: Color,
}

impl Visual {
    /// A block of `tones`: lit top, shadow side at the bottom, ink rim.
    fn block(t: Tones, radius: f32) -> Self {
        Self {
            background: t.base,
            edges: UiRect {
                top: Val::Px(TOP),
                bottom: Val::Px(SIDE),
                ..UiRect::ZERO
            },
            edge_colours: BorderColor {
                top: t.light,
                bottom: t.dark,
                ..BorderColor::all(t.base)
            },
            rim: RIM,
            radius,
            drop: None,
            ring: None,
            text: INK,
        }
    }

    /// Flat, without tone edges.
    fn flat(background: Color, radius: f32) -> Self {
        Self {
            edges: UiRect::ZERO,
            edge_colours: BorderColor::all(background),
            background,
            ..Self::block(colour::PAPER, radius)
        }
    }

    /// Pressed: the block is pushed in, its shadow side gone and the top
    /// edge in shadow.
    fn pressed(mut self) -> Self {
        let dark = self.edge_colours.bottom;
        self.background = dark;
        self.edges = UiRect {
            top: Val::Px(TOP),
            bottom: Val::ZERO,
            ..UiRect::ZERO
        };
        self.edge_colours = BorderColor {
            top: darker(dark),
            ..BorderColor::all(dark)
        };
        self
    }

    fn disabled(mut self) -> Self {
        let grey = colour::GREY;
        self.background = grey.base;
        self.edge_colours = BorderColor {
            top: grey.light,
            bottom: grey.dark,
            ..BorderColor::all(grey.base)
        };
        self.ring = None;
        self.text = DISABLED_INK;
        self
    }
}

fn darker(c: Color) -> Color {
    crate::palette::darker(c, 0.3)
}

fn with_text(mut v: Visual, text: Color) -> Visual {
    v.text = text;
    v
}

/// The look of `look` in `state`: the whole style in one place.
pub fn visual(look: Look, state: State) -> Visual {
    let v = match look {
        Look::Panel => Visual {
            background: CREAM,
            edges: UiRect::bottom(Val::Px(8.0)),
            edge_colours: BorderColor {
                bottom: CREAM_SIDE,
                ..BorderColor::all(CREAM)
            },
            drop: Some((DROP, INK)),
            ..Visual::block(colour::PAPER, ROUND_WINDOW)
        },
        Look::TitleBar(accent) => title_bar_visual(accent.tones()),
        Look::Button => {
            let mut v = Visual::block(
                if state.on {
                    colour::ORANGE
                } else {
                    colour::PAPER
                },
                ROUND_BUTTON,
            );
            if state.hover && !state.on {
                v.background = WHITE;
            }
            v
        }
        Look::Primary => {
            let mut v = Visual::block(colour::GREEN, ROUND_BUTTON);
            if state.hover {
                v.background = colour::GREEN.light;
            }
            v
        }
        Look::Danger => {
            let mut v = with_text(Visual::block(colour::TERRA, ROUND_BUTTON), LIGHT_TEXT);
            if state.hover {
                v.background = colour::TERRA.light;
            }
            v
        }
        Look::Close => {
            let mut v = Visual::block(colour::PINK, ROUND_PILL);
            v.edges.bottom = Val::Px(4.0);
            if state.hover {
                v.background = colour::PINK.light;
            }
            v
        }
        Look::Tab => {
            if state.on {
                with_text(Visual::block(colour::BLUE, ROUND_PILL), LIGHT_TEXT)
            } else {
                let mut v = Visual::block(colour::PAPER, ROUND_PILL);
                v.background = WHITE;
                v.edges.top = Val::ZERO;
                v.edges.bottom = Val::Px(4.0);
                v.edge_colours.bottom = colour::GREY.base;
                if state.hover {
                    v.background = colour::PAPER.base;
                }
                v
            }
        }
        Look::Tile => {
            let mut v = Visual::block(colour::PAPER, ROUND_TILE);
            v.background = if state.hover {
                colour::PAPER.base
            } else {
                WHITE
            };
            v.edges.top = Val::ZERO;
            v.edge_colours.bottom = Color::srgb(0.898, 0.863, 0.796);
            if state.on {
                v.edge_colours.bottom = colour::GREEN.base;
                v.ring = Some(colour::GREEN.light);
            }
            v
        }
        Look::Picture => Visual {
            rim: 0.0,
            ..Visual::flat(ROOM, 9.0)
        },
        Look::Field => {
            let mut v = Visual::block(colour::PAPER, ROUND_PILL);
            v.background = WHITE;
            v.edges = UiRect::top(Val::Px(TOP));
            v.edge_colours = BorderColor {
                top: Color::srgb(0.898, 0.863, 0.796),
                ..BorderColor::all(WHITE)
            };
            v.ring = state.on.then_some(colour::SKY.base);
            v
        }
        Look::Pill => {
            let mut v = Visual::block(colour::PAPER, ROUND_PILL);
            v.background = WHITE;
            v.edges.top = Val::ZERO;
            v.edges.bottom = Val::Px(5.0);
            v.edge_colours.bottom = Color::srgb(0.898, 0.863, 0.796);
            v
        }
        Look::PillDeel => {
            let mut v = Visual::flat(Color::NONE, ROUND_PILL);
            v.rim = 0.0;
            if state.on {
                v.background = colour::YELLOW.light;
            } else if state.hover {
                v.background = colour::PAPER.base;
            }
            v
        }
        Look::Saldo => {
            let mut v = Visual::block(colour::YELLOW, ROUND_PILL);
            v.edges.bottom = Val::Px(5.0);
            v
        }
        Look::Section => {
            let mut v = Visual::block(colour::PAPER, ROUND_TILE);
            v.background = WHITE;
            v.edges.top = Val::ZERO;
            v.edge_colours.bottom = Color::srgb(0.898, 0.863, 0.796);
            v
        }
        Look::Badge => {
            let mut v = Visual::block(colour::PINK, ROUND_PILL);
            v.rim = 2.0;
            v.edges = UiRect::bottom(Val::Px(3.0));
            v
        }
        Look::Tip => Visual {
            rim: 0.0,
            text: LIGHT_TEXT,
            ..Visual::flat(INK, 12.0)
        },
        Look::Tool => {
            let mut v = Visual::block(
                if state.on {
                    colour::YELLOW
                } else {
                    colour::PAPER
                },
                ROUND_BUTTON,
            );
            if state.hover && !state.on {
                v.background = WHITE;
            }
            v
        }
        Look::Melding(kind) => {
            let mut v = Visual::block(colour::PAPER, ROUND_TILE);
            v.background = if state.hover {
                colour::PAPER.base
            } else {
                WHITE
            };
            v.edges = UiRect::bottom(Val::Px(SIDE));
            v.edge_colours.bottom = kind.tones().dark;
            v.drop = Some((SIDE, INK));
            v
        }
        Look::MeldingIcoon(kind) => Visual::block(kind.tones(), 9.0),
    };
    let clickable = matches!(
        look,
        Look::Button
            | Look::Primary
            | Look::Danger
            | Look::Close
            | Look::Tab
            | Look::Tile
            | Look::Tool
    );
    if clickable && state.off {
        v.disabled()
    } else if clickable && state.pressed && !matches!(look, Look::Tile) {
        v.pressed()
    } else {
        v
    }
}

/// Sets up the fonts, the icons, and the systems that style, tip and toast.
pub struct UiKitPlugin;

impl Plugin for UiKitPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<crate::ui_hit::UiHitPlugin>() {
            app.add_plugins(crate::ui_hit::UiHitPlugin);
        }
        if !app.is_plugin_added::<crate::slepen::SlepenPlugin>() {
            app.add_plugins(crate::slepen::SlepenPlugin);
        }
        app.init_resource::<UiFonts>()
            .init_resource::<IconImages>()
            .init_resource::<Corners>()
            .init_resource::<TipState>()
            .add_systems(PreStartup, (load_fonts, spawn_toolbars))
            .add_systems(Startup, spawn_corners_button)
            .add_systems(
                Update,
                (
                    show_tip,
                    place_tip,
                    press_corners_button,
                    order_tools,
                    tool_tips,
                    fit_toolbars,
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    normalize_buttons,
                    apply_looks,
                    apply_fonts,
                    apply_icons,
                    sticky_title_bars,
                )
                    .chain()
                    .before(UiSystems::Prepare),
            );
    }
}

/// A title bar stays at the top of its window while the window scrolls
/// (a window that does not fit on the screen scrolls as a whole, see
/// [`crate::scrollen`]): the layout leaves it out of the window's scroll
/// ([`IgnoreScroll`]) and it is drawn above what scrolls under it.
///
/// The layout itself keeps it in place, with the scroll it really applies:
/// when a window gets shorter (another tab), that scroll is less than its
/// [`ScrollPosition`], so moving the bar down by the `ScrollPosition` made
/// it jump into the middle of the window.
fn sticky_title_bars(
    mut commands: Commands,
    mut bars: Query<(Entity, &Look, &mut ZIndex), Without<IgnoreScroll>>,
) {
    for (bar, look, mut z) in &mut bars {
        if !matches!(look, Look::TitleBar(_)) {
            continue;
        }
        if z.0 < 1 {
            z.0 = 1;
        }
        commands
            .entity(bar)
            .insert(IgnoreScroll(BVec2::new(false, true)));
    }
}

/// The text of the game (Nunito) replaces Bevy's default font, so every
/// text uses it unless it asks for another one.
const BODY_FONT: &[u8] = include_bytes!("../../../assets/fonts/Nunito.ttf");
/// Headings, buttons and tabs.
const HEADING_FONT: &[u8] = include_bytes!("../../../assets/fonts/PixelifySans.ttf");

/// The fonts of the kit.
#[derive(Resource, Default, Clone)]
pub struct UiFonts {
    pub heading: Handle<Font>,
}

fn load_fonts(fonts: Option<ResMut<Assets<Font>>>, mut kit: ResMut<UiFonts>) {
    let Some(mut fonts) = fonts else {
        return;
    };
    let _ = fonts.insert(
        &Handle::<Font>::default(),
        Font::from_bytes(BODY_FONT.to_vec()),
    );
    kit.heading = fonts.add(Font::from_bytes(HEADING_FONT.to_vec()));
}

type NewTexts<'w, 's> =
    Query<'w, 's, (&'static ChildOf, &'static mut TextFont), (Added<Text>, Without<Heading>)>;

fn apply_fonts(
    kit: Res<UiFonts>,
    mut headings: Query<&mut TextFont, Added<Heading>>,
    mut texts: NewTexts,
    looks: Query<&Look>,
) {
    if kit.heading != Handle::default() {
        for mut font in &mut headings {
            font.font = kit.heading.clone().into();
            font.weight = FontWeight(600);
        }
    }
    for (parent, mut font) in &mut texts {
        let Ok(look) = looks.get(parent.parent()) else {
            continue;
        };
        match look {
            // A big text right in a window is its title: the heading font.
            Look::Panel => {
                if matches!(font.font_size, FontSize::Px(px) if px >= TITLE_SIZE)
                    && kit.heading != Handle::default()
                {
                    font.font = kit.heading.clone().into();
                    font.font_size = FontSize::Px(20.0);
                    font.weight = FontWeight(600);
                }
            }
            Look::TitleBar(_) | Look::Field | Look::Picture | Look::Section => {}
            // Text on buttons, tabs, tiles and pills is extra bold.
            _ => {
                if font.weight != BOLD {
                    font.weight = BOLD;
                }
                // Button text is never smaller than the kit's buttons.
                if matches!(
                    look,
                    Look::Button | Look::Primary | Look::Danger | Look::Tab
                ) && matches!(font.font_size, FontSize::Px(px) if px < BUTTON_TEXT)
                {
                    font.font_size = FontSize::Px(BUTTON_TEXT);
                }
            }
        }
    }
}

/// The smallest text on a button.
const BUTTON_TEXT: f32 = 14.0;

/// Round corners (style E) or square ones (style B); everything else is
/// the same. The player can switch; the choice is remembered.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corners {
    pub round: bool,
}

impl Default for Corners {
    fn default() -> Self {
        Self {
            round: crate::storage::load_round_corners(),
        }
    }
}

/// Gives every [`Look`] the colours of its state; only what changed is
/// written, so layout and rendering do not redo work every frame.
#[allow(clippy::type_complexity)]
pub fn apply_looks(
    pointer: Option<Res<PointerOnUi>>,
    corners: Option<Res<Corners>>,
    mut nodes: Query<(
        Entity,
        &Look,
        &On,
        &Off,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &mut BoxShadow,
        &mut Outline,
        Option<&Children>,
        Has<FlushBar>,
        Option<&BarColour>,
    )>,
    mut labels: Query<&mut TextColor, With<Label>>,
) {
    let pointer = pointer.map(|p| *p).unwrap_or_default();
    let round = corners.is_none_or(|c| c.round);
    for (
        entity,
        look,
        on,
        off,
        mut node,
        mut bg,
        mut border,
        mut shadow,
        mut outline,
        children,
        flush,
        bar_colour,
    ) in &mut nodes
    {
        let state = State {
            hover: pointer.button == Some(entity),
            pressed: pointer.pressed == Some(entity) && pointer.button == Some(entity),
            on: on.0,
            off: off.0,
        };
        let v = match (look, bar_colour) {
            (Look::TitleBar(_), Some(c)) => title_bar_visual(Tones::from_base(c.0)),
            _ => visual(*look, state),
        };
        // The ink rim is drawn over the inside of the border, so a block
        // takes no room beyond its own node and neighbours keep their gaps.
        let widths = inset(v.edges, v.rim);
        if node.border != widths {
            node.border = widths;
        }
        let radius = match look {
            // Only the top corners of a title bar follow the window.
            // A drawer at the screen edge is square, also in round mode.
            Look::TitleBar(_) if flush => BorderRadius::ZERO,
            Look::TitleBar(_) if round => BorderRadius::top(Val::Px(v.radius)),
            _ if round => BorderRadius::all(Val::Px(v.radius)),
            _ => BorderRadius::ZERO,
        };
        if node.border_radius != radius {
            node.border_radius = radius;
        }
        bg.set_if_neq(BackgroundColor(v.background));
        border.set_if_neq(v.edge_colours);
        let mut styles = Vec::new();
        let flat = |color, y: f32, spread: f32| ShadowStyle {
            color,
            x_offset: Val::ZERO,
            y_offset: Val::Px(y),
            spread_radius: Val::Px(spread),
            blur_radius: Val::ZERO,
        };
        if let Some((y, colour)) = v.drop {
            styles.push(flat(colour, y, 0.0));
        }
        if let Some(colour) = v.ring {
            styles.push(flat(colour, 0.0, RING));
        }
        shadow.set_if_neq(BoxShadow(styles));
        let rim = if v.rim > 0.0 {
            Outline::new(Val::Px(v.rim), Val::Px(-v.rim), INK)
        } else {
            Outline::new(Val::ZERO, Val::ZERO, Color::NONE)
        };
        outline.set_if_neq(rim);
        for child in children.into_iter().flatten() {
            if let Ok(mut colour) = labels.get_mut(*child) {
                colour.set_if_neq(TextColor(v.text));
            }
        }
    }
}

/// The button that switches between round and square corners.
#[derive(Component)]
struct CornersButton;

fn spawn_corners_button(
    mut commands: Commands,
    corners: Res<Corners>,
    bars: Option<Res<Toolbars>>,
) {
    spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Corner,
        slot::HOEKEN,
        corners_icon(corners.round),
        (CornersButton, Tip(Tekst::HoekenTip.tekst().to_owned())),
    );
}

/// The icon of the corners button: what the corners are now.
fn corners_icon(round: bool) -> PixelIcon {
    if round {
        PixelIcon::Rond
    } else {
        PixelIcon::Hoek
    }
}

fn press_corners_button(
    mut clicked: MessageReader<crate::ui_hit::ButtonClicked>,
    buttons: Query<&Children, With<CornersButton>>,
    mut corners: ResMut<Corners>,
    mut icons: Query<&mut PixelIcon>,
) {
    for crate::ui_hit::ButtonClicked(entity) in clicked.read() {
        let Ok(children) = buttons.get(*entity) else {
            continue;
        };
        corners.round = !corners.round;
        crate::storage::save_round_corners(corners.round);
        for child in children {
            if let Ok(mut icon) = icons.get_mut(*child) {
                *icon = corners_icon(corners.round);
            }
        }
    }
}

// --- Toolbars ---------------------------------------------------------------

/// The two rows of tool buttons: the werkbalk at the bottom left, with
/// everything you open while playing, and a small row at the top right
/// for sound, corners and the account.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Toolbars {
    pub bottom: Entity,
    pub corner: Entity,
}

/// Which row of [`Toolbars`] a tool goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Bottom,
    Corner,
}

/// The place of a tool in its row: lower comes first.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ToolSlot(pub u8);

/// The places of the tools, so that each module puts its own button in
/// the right spot without knowing the others.
pub mod slot {
    pub const MARKT: u8 = 10;
    pub const BOUWEN: u8 = 20;
    pub const PLATTEGROND: u8 = 30;
    pub const PLEK: u8 = 35;
    pub const VRIENDEN: u8 = 40;
    pub const CHATS: u8 = 50;
    pub const GASTENBOEK: u8 = 55;
    pub const MENSEN: u8 = 60;
    pub const UITERLIJK: u8 = 70;
    pub const DIEREN: u8 = 75;
    pub const ACTIES: u8 = 80;
    pub const NIEUWS: u8 = 5;
    pub const GELUID: u8 = 10;
    pub const HOEKEN: u8 = 20;
    pub const FLAGS: u8 = 25;
    pub const ACCOUNT: u8 = 30;
}

/// Width and height of a tool in the werkbalk and in the corner.
pub const TOOL_SIZE: f32 = 52.0;
pub const CORNER_TOOL_SIZE: f32 = 42.0;
/// Space between tools.
pub const TOOL_GAP: f32 = 8.0;
/// Distance of the werkbalk from the bottom and left of the screen.
pub const TOOLBAR_MARGIN: f32 = 14.0;
/// How high the werkbalk reaches, for windows that sit just above it.
pub const ABOVE_TOOLBAR: f32 = TOOLBAR_MARGIN + TOOL_SIZE + 12.0;

#[derive(Component)]
struct ToolRow(Bar);

fn spawn_toolbars(mut commands: Commands) {
    let bottom = commands
        .spawn((
            ToolRow(Bar::Bottom),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(TOOLBAR_MARGIN),
                bottom: Val::Px(TOOLBAR_MARGIN),
                column_gap: Val::Px(TOOL_GAP),
                row_gap: Val::Px(TOOL_GAP),
                flex_wrap: FlexWrap::WrapReverse,
                align_items: AlignItems::FlexEnd,
                ..default()
            },
        ))
        .id();
    let corner = commands
        .spawn((
            ToolRow(Bar::Corner),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(12.0),
                top: Val::Px(12.0),
                column_gap: Val::Px(TOOL_GAP),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .id();
    commands.insert_resource(Toolbars { bottom, corner });
}

/// A tool: a square button in `bar` at place `slot`.
pub fn tool(bar: Bar, slot: u8) -> impl Bundle {
    (
        crate::ui_hit::ClickButton,
        Look::Tool,
        ToolSlot(slot),
        InBar(bar),
        tool_node(bar),
    )
}

/// The row a tool sits in.
#[derive(Component, Clone, Copy, Debug)]
pub struct InBar(pub Bar);

/// Width and height of a tool in the werkbalk on a phone, so that all of
/// them fit in one row under the chat bar.
pub const COMPACT_TOOL_SIZE: f32 = 36.0;
const COMPACT_TOOL_GAP: f32 = 4.0;

/// The node of a tool in `bar`.
pub fn tool_node(bar: Bar) -> Node {
    let size = Val::Px(match bar {
        Bar::Bottom => TOOL_SIZE,
        Bar::Corner => CORNER_TOOL_SIZE,
    });
    Node {
        width: size,
        height: size,
        flex_shrink: 0.0,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// Spawns a tool with `icon` and `extra` (its own marker, a [`Tip`] or a
/// label) in its row, and returns it so the caller can add children such
/// as a hidden label or a badge. Without toolbars (in tests) it stands
/// alone.
pub fn spawn_tool(
    commands: &mut Commands,
    bars: Option<&Toolbars>,
    bar: Bar,
    slot: u8,
    icon: PixelIcon,
    extra: impl Bundle,
) -> Entity {
    let scale = match bar {
        Bar::Bottom => 3.0,
        Bar::Corner => 2.0,
    };
    let mut entity = commands.spawn((tool(bar, slot), extra));
    entity.with_child(icon_node(icon, scale));
    if let Some(bars) = bars {
        entity.insert(ChildOf(match bar {
            Bar::Bottom => bars.bottom,
            Bar::Corner => bars.corner,
        }));
    }
    entity.id()
}

/// Puts the tools of each row in the order of their [`ToolSlot`].
fn order_tools(
    mut commands: Commands,
    added: Query<(), Added<ToolSlot>>,
    rows: Query<(Entity, &Children), With<ToolRow>>,
    slots: Query<&ToolSlot>,
) {
    if added.is_empty() {
        return;
    }
    for (row, children) in &rows {
        let mut sorted: Vec<Entity> = children.iter().collect();
        sorted.sort_by_key(|child| slots.get(*child).map_or(u8::MAX, |s| s.0));
        if sorted.iter().copied().ne(children.iter()) {
            commands.entity(row).replace_children(&sorted);
        }
    }
}

/// The text of a tool is not shown: it becomes the tooltip, so a module
/// can keep changing it ("Bouwen", "Klaar") as before.
fn tool_tips(
    mut commands: Commands,
    tools: Query<(Entity, &Look, &Children, Option<&Tip>)>,
    mut texts: Query<(&Text, &mut Node), Without<Look>>,
) {
    for (entity, look, children, tip) in &tools {
        if *look != Look::Tool {
            continue;
        }
        for child in children {
            let Ok((text, mut node)) = texts.get_mut(*child) else {
                continue;
            };
            if node.display != Display::None {
                node.display = Display::None;
            }
            if !text.0.is_empty() && tip.is_none_or(|t| t.0 != text.0) {
                commands.entity(entity).insert(Tip(text.0.clone()));
            }
        }
    }
}

/// The smallest a tool in the werkbalk gets on a phone.
const MIN_TOOL_SIZE: f32 = 26.0;

/// Width and height of a tool in the werkbalk on a phone with `room`
/// pixels (of the UI) for `tools` tools: as large as fits in one row, so
/// the werkbalk stays under the chat bar.
pub fn compact_tool_size(room: f32, tools: usize) -> f32 {
    if tools == 0 {
        return COMPACT_TOOL_SIZE;
    }
    let n = tools as f32;
    ((room - (n - 1.0) * COMPACT_TOOL_GAP) / n)
        .floor()
        .clamp(MIN_TOOL_SIZE, COMPACT_TOOL_SIZE)
}

/// On a phone the werkbalk gets smaller tools, so that it stays in one
/// row under the chat bar; only on a very narrow screen with many tools
/// may it still wrap (and the chat bar then goes above it).
#[allow(clippy::type_complexity)]
fn fit_toolbars(
    windows: Query<&Window>,
    compact: Option<Res<crate::mobiel::Compact>>,
    mut rows: Query<(&ToolRow, &mut Node), Without<InBar>>,
    mut tools: Query<(&InBar, &mut Node, &Children), Without<ToolRow>>,
    mut icons: Query<&mut Node, (With<PixelIcon>, Without<InBar>, Without<ToolRow>)>,
) {
    let small = compact.as_ref().is_some_and(|c| c.0);
    let mut room = None;
    if let Some(window) = windows.iter().next() {
        let scale = crate::mobiel::ui_scale(window.width());
        let max = window.width() / scale - 2.0 * TOOLBAR_MARGIN;
        room = Some(max);
        for (row, mut node) in &mut rows {
            if row.0 == Bar::Bottom && node.max_width != Val::Px(max) {
                node.max_width = Val::Px(max);
            }
        }
    }
    let shown = tools
        .iter()
        .filter(|(bar, node, _)| bar.0 == Bar::Bottom && node.display != Display::None)
        .count();
    let (size, gap, icon) = if small {
        let size = compact_tool_size(room.unwrap_or(f32::MAX), shown);
        (
            size,
            COMPACT_TOOL_GAP,
            (size / 36.0 * 2.5 * 2.0).floor() / 2.0,
        )
    } else {
        (TOOL_SIZE, TOOL_GAP, 3.0)
    };
    // On a phone the row is exactly as wide as its tools (and a pixel):
    // made to fit by itself, with a UiScale below 1 the rounding of the
    // layout can push the last tool onto a second row.
    let width = if small && shown > 0 {
        let n = shown as f32;
        Val::Px(n * size + (n - 1.0) * gap + 1.0)
    } else {
        Val::Auto
    };
    for (row, mut node) in &mut rows {
        if row.0 != Bar::Bottom {
            continue;
        }
        if node.column_gap != Val::Px(gap) {
            node.column_gap = Val::Px(gap);
            node.row_gap = Val::Px(gap);
        }
        if node.width != width {
            node.width = width;
        }
    }
    for (bar, mut node, children) in &mut tools {
        if bar.0 != Bar::Bottom {
            continue;
        }
        if node.width != Val::Px(size) {
            node.width = Val::Px(size);
            node.height = Val::Px(size);
        }
        for child in children {
            if let Ok(mut icon_node) = icons.get_mut(*child) {
                let px = Val::Px(ICON_SIZE as f32 * icon);
                if icon_node.width != px {
                    icon_node.width = px;
                    icon_node.height = px;
                }
            }
        }
    }
}

/// The border of a node: its tone edges plus room for the rim all round.
pub fn inset(edges: UiRect, rim: f32) -> UiRect {
    let add = |v: Val| match v {
        Val::Px(px) => Val::Px(px + rim),
        _ => Val::Px(rim),
    };
    UiRect {
        left: add(edges.left),
        right: add(edges.right),
        top: add(edges.top),
        bottom: add(edges.bottom),
    }
}

// ------------------------------------------------------------------ pieces

/// Plain text.
pub fn text(label: impl Into<String>, size: f32, colour: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(colour),
    )
}

/// A heading in the pixel font.
pub fn heading(label: impl Into<String>, size: f32) -> impl Bundle {
    (Heading, text(label, size, INK))
}

/// Text of this size or bigger right in a window is its title.
const TITLE_SIZE: f32 = 16.0;

/// Extra bold: the weight of buttons, tabs and badges.
pub const BOLD: FontWeight = FontWeight(900);

/// Text in the round, extra bold letter of buttons.
pub fn bold(label: impl Into<String>, size: f32, colour: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont {
            weight: BOLD,
            ..TextFont::from_font_size(size)
        },
        TextColor(colour),
    )
}

/// The text on a button or tab, following the button's colours.
pub fn label(label: impl Into<String>) -> impl Bundle {
    (Label, bold(label, 15.0, INK), TextLayout::no_wrap())
}

/// The node of a normal button, `width` wide or as wide as its text.
pub fn button_node(width: Option<f32>) -> Node {
    Node {
        width: width.map_or(Val::Auto, Val::Px),
        height: Val::Px(BUTTON_HEIGHT),
        padding: UiRect::horizontal(Val::Px(12.0)),
        column_gap: Val::Px(6.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A button with a label: add your own action component next to it.
pub fn button(look: Look, text: impl Into<String>, width: Option<f32>) -> impl Bundle {
    (
        crate::ui_hit::ClickButton,
        look,
        button_node(width),
        children![label(text)],
    )
}

/// The node of a window: hidden until opened, [`WINDOW_PADDING`] inside so
/// that [`spawn_window_bar`] reaches the rim, `width` wide.
pub fn window_node(width: f32) -> Node {
    Node {
        display: Display::None,
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(10.0),
        padding: UiRect::all(Val::Px(WINDOW_PADDING)),
        width: Val::Px(width),
        ..default()
    }
}

/// The title bar of a window: `icon`, `title` (with `title_extra`, such as
/// a marker for a title that changes) and a close button that carries
/// `close`, the module's own action. Spawn it first in a [`window_node`].
/// The window can be dragged by this bar ([`crate::slepen`]).
pub fn spawn_window_bar(
    window: &mut ChildSpawnerCommands,
    accent: Accent,
    icon: PixelIcon,
    title: &str,
    title_extra: impl Bundle,
    close: impl Bundle,
) {
    let pad = Val::Px(WINDOW_PADDING);
    spawn_bar(
        window,
        UiRect {
            left: -pad,
            right: -pad,
            top: -pad,
            bottom: Val::ZERO,
        },
        false,
        (accent, icon, title),
        title_extra,
        close,
    );
}

/// The title bar of a drawer at the edge of the screen: like
/// [`spawn_flush_bar`], but square also in round mode, as the drawer is.
pub fn spawn_drawer_bar(
    window: &mut ChildSpawnerCommands,
    accent: Accent,
    icon: PixelIcon,
    title: &str,
    title_extra: impl Bundle,
    close: impl Bundle,
) {
    spawn_bar(
        window,
        UiRect::ZERO,
        true,
        (accent, icon, title),
        title_extra,
        close,
    );
}

/// The same title bar for a window without padding, such as the Chats
/// list: it starts right at the top.
pub fn spawn_flush_bar(
    window: &mut ChildSpawnerCommands,
    accent: Accent,
    icon: PixelIcon,
    title: &str,
    title_extra: impl Bundle,
    close: impl Bundle,
) {
    spawn_bar(
        window,
        UiRect::ZERO,
        false,
        (accent, icon, title),
        title_extra,
        close,
    );
}

fn spawn_bar(
    window: &mut ChildSpawnerCommands,
    margin: UiRect,
    square: bool,
    (accent, icon, title): (Accent, PixelIcon, &str),
    title_extra: impl Bundle,
    close: impl Bundle,
) {
    let pad = Val::Px(WINDOW_PADDING);
    // Een venster versleep je aan zijn balk; een lade aan de rand niet.
    let flush = margin == UiRect::ZERO;
    let mut bar = window.spawn((
        Look::TitleBar(accent),
        Node {
            margin,
            padding: UiRect::new(pad, Val::Px(10.0), Val::Px(6.0), Val::Px(8.0)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            ..default()
        },
    ));
    // Een venster versleep je aan zijn balk; een lade aan de rand niet,
    // en die heeft ook geen ronde hoeken.
    if square {
        bar.insert(FlushBar);
    }
    if !flush {
        bar.insert(crate::slepen::DragBar);
    }
    bar.with_children(|bar| {
        bar.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            flex_shrink: 1.0,
            ..default()
        })
        .with_children(|left| {
            left.spawn(icon_node(icon, 2.0));
            left.spawn((heading(title, 20.0), title_extra));
        });
        bar.spawn((close_button(), close));
    });
}

/// The title bar of a drawer at the screen edge ([`spawn_drawer_bar`]):
/// square corners, also in round mode.
#[derive(Component, Default, Debug, Clone, Copy)]
pub struct FlushBar;

/// A [`Look::Section`]: a white block of things that belong together.
pub fn section() -> impl Bundle {
    (
        Look::Section,
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(12.0)),
            ..default()
        },
    )
}

/// The bold title of a [`section`] or the label above a field.
pub fn field_label(label: impl Into<String>) -> impl Bundle {
    bold(label, 13.0, MUTED)
}

/// A row of choices of which one is chosen ([`Look::Tab`] with [`On`]),
/// such as Open, Op slot, Wachtwoord and Privé; they wrap when needed.
pub fn segment_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(6.0),
        row_gap: Val::Px(6.0),
        ..default()
    }
}

/// The row of main buttons at the bottom of a window.
pub fn footer_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(8.0),
        margin: UiRect::top(Val::Px(4.0)),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// Buttons that modules made with a fixed width and height all get the
/// kit's height and room for their text: the width becomes a minimum and
/// there is padding beside the text, so "Wachtwoord" never sticks out.
/// Square buttons (icons, colour swatches) keep their size.
fn normalize_buttons(mut buttons: Query<(&Look, &mut Node), Added<Look>>) {
    for (look, mut node) in &mut buttons {
        if !matches!(
            look,
            Look::Button | Look::Primary | Look::Danger | Look::Tab | Look::Field
        ) {
            continue;
        }
        if node.width != Val::Auto && node.width == node.height {
            continue;
        }
        if matches!(node.height, Val::Px(px) if px < BUTTON_HEIGHT) {
            node.height = Val::Px(BUTTON_HEIGHT);
        }
        if *look == Look::Field {
            continue;
        }
        if let Val::Px(width) = node.width {
            node.min_width = Val::Px(width);
            node.width = Val::Auto;
            node.flex_shrink = 0.0;
            if node.align_self == AlignSelf::Auto {
                node.align_self = AlignSelf::FlexStart;
            }
        }
        if node.padding.left == Val::ZERO && node.padding.right == Val::ZERO {
            node.padding.left = Val::Px(12.0);
            node.padding.right = Val::Px(12.0);
        }
    }
}

/// How a title bar looks in tones `t`.
fn title_bar_visual(t: Tones) -> Visual {
    Visual {
        edges: UiRect {
            top: Val::Px(TOP),
            bottom: Val::Px(RIM),
            ..UiRect::ZERO
        },
        edge_colours: BorderColor {
            top: t.light,
            bottom: INK,
            ..BorderColor::all(t.base)
        },
        rim: 0.0,
        radius: ROUND_WINDOW,
        ..Visual::block(t, 0.0)
    }
}

/// A panel: a window or bar that catches the pointer.
pub fn panel(node: Node) -> impl Bundle {
    (Look::Panel, Solid, node)
}

/// The padding inside a window; the title bar reaches past it to the rim.
pub const WINDOW_PADDING: f32 = 16.0;

/// From the outside of a window to its inside on one side: the padding and
/// the ink rim, which lies inside the node as a border.
pub const WINDOW_EDGE: f32 = WINDOW_PADDING + RIM;

/// The bar at the top of a window: an icon, the title, and on the right
/// whatever `right` spawns (a close button, a balance). Spawn it as the
/// first child of a [`panel`] with [`WINDOW_PADDING`].
pub fn spawn_title_bar(
    window: &mut ChildSpawnerCommands,
    accent: Accent,
    icon: Option<PixelIcon>,
    title: &str,
    right: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let pad = Val::Px(WINDOW_PADDING);
    window
        .spawn((
            Look::TitleBar(accent),
            crate::slepen::DragBar,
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
        .with_children(|bar| {
            bar.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|left| {
                if let Some(icon) = icon {
                    left.spawn(icon_node(icon, 2.0));
                }
                left.spawn(heading(title, 20.0));
            });
            bar.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(right);
        });
}

/// The close button of a title bar.
pub fn close_button() -> impl Bundle {
    (
        crate::ui_hit::ClickButton,
        Look::Close,
        Node {
            width: Val::Px(34.0),
            height: Val::Px(34.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![icon_node(PixelIcon::Close, 1.5)],
    )
}

/// A row of tabs; spawn [`tab`]s in it.
pub fn tab_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(10.0),
        row_gap: Val::Px(10.0),
        ..default()
    }
}

/// A tab with a label; set [`On`] on the chosen one.
pub fn tab(text: impl Into<String>) -> impl Bundle {
    (
        crate::ui_hit::ClickButton,
        Look::Tab,
        Node {
            height: Val::Px(36.0),
            padding: UiRect::horizontal(Val::Px(14.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![label(text)],
    )
}

/// A badge with a number or a word.
pub fn badge(text: impl Into<String>) -> impl Bundle {
    (
        Look::Badge,
        Node {
            min_width: Val::Px(24.0),
            height: Val::Px(24.0),
            padding: UiRect::horizontal(Val::Px(6.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![(Label, bold(text, 12.0, INK), TextLayout::no_wrap())],
    )
}

// ------------------------------------------------------------------ icons

/// The pixel icons of the kit: 12×12, ink with one accent colour.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelIcon {
    Markt,
    Rugzak,
    Ruil,
    Buren,
    Kaart,
    Knoop,
    Close,
    Praat,
    Bouw,
    Geluid,
    Mensen,
    Uiterlijk,
    Sleutel,
    Ster,
    Chats,
    Potlood,
    GeluidUit,
    Rond,
    Hoek,
    DraaiLinks,
    DraaiRechts,
    Dobbel,
    Boek,
    Cadeau,
    Poot,
    Schakelaar,
}

impl PixelIcon {
    pub const ALL: [PixelIcon; 26] = [
        Self::Markt,
        Self::Rugzak,
        Self::Ruil,
        Self::Buren,
        Self::Kaart,
        Self::Knoop,
        Self::Close,
        Self::Praat,
        Self::Bouw,
        Self::Geluid,
        Self::Mensen,
        Self::Uiterlijk,
        Self::Sleutel,
        Self::Ster,
        Self::Chats,
        Self::Potlood,
        Self::GeluidUit,
        Self::Rond,
        Self::Hoek,
        Self::DraaiLinks,
        Self::DraaiRechts,
        Self::Dobbel,
        Self::Boek,
        Self::Cadeau,
        Self::Poot,
        Self::Schakelaar,
    ];

    /// The grid: `#` ink, `a` accent, `l` light accent, `w` white.
    pub fn grid(self) -> [&'static str; 12] {
        match self {
            Self::Markt => [
                "............",
                ".##########.",
                "#aawwaawwaa#",
                "#aawwaawwaa#",
                ".##########.",
                ".#........#.",
                ".#.####...#.",
                ".#.#ll#...#.",
                ".#.#ll#.###.",
                ".#.#ll#.#l#.",
                ".##########.",
                "............",
            ],
            Self::Rugzak => [
                "....####....",
                "...#....#...",
                ".##########.",
                "#aaaaaaaaaa#",
                "#alllllllla#",
                "#a########a#",
                "#a#aaaaaa#a#",
                "#a#aa##aa#a#",
                "#a#aaaaaa#a#",
                "#a########a#",
                ".##########.",
                "............",
            ],
            Self::Ruil => [
                "............",
                "......#.....",
                "......##....",
                ".#######a#..",
                ".#aaaaaaaa#.",
                ".#######a#..",
                "..#a#######.",
                ".#llllllll#.",
                "..#l#######.",
                "....##......",
                ".....#......",
                "............",
            ],
            Self::Buren => [
                "............",
                "..####......",
                ".#llll#.###.",
                ".#l#l##a#a#.",
                ".#llll#aaa#.",
                "..####.###..",
                ".#aaaa#lll#.",
                "#aaaaaa#lll#",
                "#aaaaaa#lll#",
                "#aaaaaa#lll#",
                "############",
                "............",
            ],
            Self::Kaart => [
                "............",
                "############",
                "#llll#aaaaa#",
                "#llll#aa#aa#",
                "#ll#l#a###a#",
                "#llll#aa#aa#",
                "#llll#aaaaa#",
                "#l#ll#aaaaa#",
                "#llll#aa#aa#",
                "#llll#aaaaa#",
                "############",
                "............",
            ],
            Self::Knoop => [
                "....####....",
                "..##aaaa##..",
                ".#aallllaa#.",
                ".#alllllla#.",
                "#all#ll#lla#",
                "#allllllla#.",
                "#allllllla#.",
                "#all#ll#lla#",
                ".#alllllla#.",
                ".#aallllaa#.",
                "..##aaaa##..",
                "....####....",
            ],
            Self::Close => [
                "............",
                ".##......##.",
                ".###....###.",
                "..###..###..",
                "...######...",
                "....####....",
                "....####....",
                "...######...",
                "..###..###..",
                ".###....###.",
                ".##......##.",
                "............",
            ],
            Self::Praat => [
                "............",
                ".##########.",
                "#wwwwwwwwww#",
                "#ww#w#w#www#",
                "#wwwwwwwwww#",
                "#ww######ww#",
                "#wwwwwwwwww#",
                ".####.####..",
                "....#.#.....",
                "....##......",
                "............",
                "............",
            ],
            Self::Bouw => [
                "............",
                "..#######...",
                ".#aaaaaaa#..",
                ".#allllla##.",
                ".#aaaaaaa#..",
                "..###l###...",
                "....#l#.....",
                "....#l#.....",
                "....#l#.....",
                "....#l#.....",
                "....###.....",
                "............",
            ],
            Self::Geluid => [
                "............",
                ".....#......",
                "....##...#..",
                "...#a#.#..#.",
                "####a#..#.#.",
                "#lllla#.#..#",
                "#lllla#.#..#",
                "####a#..#.#.",
                "...#a#.#..#.",
                "....##...#..",
                ".....#......",
                "............",
            ],
            Self::Mensen => [
                "............",
                "....####....",
                "...#llll#...",
                "...#l##l#...",
                "...#llll#...",
                "....####....",
                "..#aaaaaa#..",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".##########.",
                "............",
            ],
            Self::Uiterlijk => [
                "............",
                "...######...",
                "..#aaaaaa#..",
                ".#aaaaaaaa#.",
                ".#llllllll#.",
                ".#l#ll#lll#.",
                ".#llllllll#.",
                ".#ll####ll#.",
                "..#llllll#..",
                "...######...",
                "............",
                "............",
            ],
            Self::Sleutel => [
                "............",
                "..####......",
                ".#llll#.....",
                "#ll##ll#....",
                "#l#..#l#....",
                "#ll##ll#####",
                ".#llll#aaaa#",
                "..####.####.",
                "........#a#.",
                "........###.",
                "............",
                "............",
            ],
            Self::Ster => [
                "............",
                ".....##.....",
                ".....##.....",
                "....#ll#....",
                "#####ll#####",
                "#llllllllll#",
                ".#llllllll#.",
                "..#llllll#..",
                "..#ll##ll#..",
                ".#ll#..#ll#.",
                ".###....###.",
                "............",
            ],
            Self::Chats => [
                "............",
                "#######.....",
                "#aaaaa#.....",
                "#aaaa#######",
                "#aaaa#wwwww#",
                "##.###w#w#w#",
                "#....#wwwww#",
                ".....#######",
                "........##..",
                ".........#..",
                "............",
                "............",
            ],
            Self::Potlood => [
                ".........##.",
                "........#ww#",
                ".......#a#w#",
                "......#aaa#.",
                ".....#aaa#..",
                "....#aaa#...",
                "...#aaa#....",
                "..#aaa#.....",
                ".#lla#......",
                ".#ll#.......",
                ".###........",
                "............",
            ],
            Self::GeluidUit => [
                "............",
                ".....#......",
                "....##......",
                "...#a#......",
                "####a#..#..#",
                "#lllla#..##.",
                "#lllla#..##.",
                "####a#..#..#",
                "...#a#......",
                "....##......",
                ".....#......",
                "............",
            ],
            Self::Rond => [
                "............",
                "...######...",
                "..#aaaaaa#..",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                "..#aaaaaa#..",
                "...######...",
                "............",
            ],
            Self::Hoek => [
                "............",
                ".##########.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".#aaaaaaaa#.",
                ".##########.",
                "............",
            ],
            Self::DraaiLinks => [
                "............",
                ".##.####....",
                ".#a#aaaa#...",
                ".#aaa##aa#..",
                ".#aa#...#a#.",
                ".#aaa#..#a#.",
                ".#####...#a#",
                ".........#a#",
                ".#a#.....#a#",
                "..#a#...#a#.",
                "...#aaaaa#..",
                "....#####...",
            ],
            Self::DraaiRechts => [
                "............",
                "....####.##.",
                "...#aaaa#a#.",
                "..#aa##aaa#.",
                ".#a#...#aa#.",
                ".#a#..#aaa#.",
                "#a#...#####.",
                "#a#.........",
                "#a#.....#a#.",
                ".#a#...#a#..",
                "..#aaaaa#...",
                "...#####....",
            ],
            Self::Dobbel => [
                "............",
                ".##########.",
                "#wwwwwwwwww#",
                "#w##wwwwwww#",
                "#w##wwwwwww#",
                "#wwww##wwww#",
                "#wwww##wwww#",
                "#wwwwwww##w#",
                "#wwwwwww##w#",
                "#aaaaaaaaaa#",
                ".##########.",
                "............",
            ],
            // Een open boek met regels op beide bladzijden.
            Self::Cadeau => [
                "...##..##...",
                "..#ll##ll#..",
                "...#l##l#...",
                "############",
                "#aaaawwaaaa#",
                "############",
                ".#lllwwlll#.",
                ".#lllwwlll#.",
                ".#lllwwlll#.",
                ".#lllwwlll#.",
                ".##########.",
                "............",
            ],
            Self::Boek => [
                "............",
                ".####..####.",
                "#wwww##wwww#",
                "#w##w##w##w#",
                "#wwww##wwww#",
                "#w##w##w##w#",
                "#wwww##wwww#",
                "#w##w##w##w#",
                "#wwww##wwww#",
                "#aaaa##aaaa#",
                ".####aa####.",
                ".....##.....",
            ],
            // Een pootafdruk: vier teentjes boven een kussen.
            Self::Poot => [
                "...##..##...",
                "..#aa##aa#..",
                "..#aa##aa#..",
                ".##.####.##.",
                "#aa#....#aa#",
                "#aa#....#aa#",
                ".##..##..##.",
                "....#ll#....",
                "...#laal#...",
                "..#aaaaaa#..",
                "..#aaaaaa#..",
                "...######...",
            ],
            // Een schakelaar die aan staat: links groen, rechts het knopje.
            Self::Schakelaar => [
                "............",
                "............",
                "............",
                "..########..",
                ".#aaaaa#ww#.",
                "#aaaaa#wwww#",
                "#alaaa#wwww#",
                ".#aaaaa#ww#.",
                "..########..",
                "............",
                "............",
                "............",
            ],
        }
    }

    /// The accent and light accent colours.
    fn accents(self) -> (Color, Color) {
        let hex = |h: &str| Color::Srgba(Srgba::hex(h).unwrap_or(Srgba::WHITE));
        match self {
            Self::Markt => (ORANGE, hex("FCE07B")),
            Self::Rugzak => (hex("3A6AB0"), hex("68ABCB")),
            Self::Ruil => (hex("8A6AF0"), hex("C192F2")),
            Self::Buren => (PINK, hex("FCE0C4")),
            Self::Kaart => (GREEN, hex("C8D8E8")),
            Self::Knoop => (hex("E0B040"), hex("FCE07B")),
            Self::Close => (INK, INK),
            Self::Praat => (WHITE, WHITE),
            Self::Bouw => (hex("B07A50"), hex("C39F80")),
            Self::Geluid => (TERRA, hex("E08D74")),
            Self::Mensen => (hex("3A6AB0"), hex("F2C29A")),
            Self::Uiterlijk => (hex("5A3722"), hex("F2C29A")),
            Self::Sleutel => (hex("B07A50"), hex("FCE07B")),
            Self::Ster => (hex("E0B040"), hex("FFD84A")),
            Self::Chats => (hex("68ABCB"), hex("C8D8E8")),
            Self::Potlood => (hex("FFD84A"), hex("F2C29A")),
            Self::GeluidUit => (TERRA, hex("E08D74")),
            Self::Rond => (hex("8A6AF0"), hex("C192F2")),
            Self::Hoek => (hex("8A6AF0"), hex("C192F2")),
            Self::DraaiLinks | Self::DraaiRechts => (hex("3A6AB0"), hex("68ABCB")),
            Self::Dobbel => (hex("B3A7A3"), hex("F6F2EA")),
            Self::Boek => (hex("B07A50"), hex("C39F80")),
            Self::Cadeau => (hex("D04A5A"), hex("F29AA0")),
            Self::Poot => (hex("C9905A"), hex("F2C29A")),
            Self::Schakelaar => (hex("4FA866"), hex("8FD3A5")),
        }
    }

    /// The icon as RGBA bytes, 12×12, transparent where the grid is empty.
    pub fn pixels(self) -> Vec<u8> {
        let (accent, light) = self.accents();
        let mut bytes = Vec::with_capacity(ICON_SIZE * ICON_SIZE * 4);
        for row in self.grid() {
            let row = row.as_bytes();
            for x in 0..ICON_SIZE {
                let colour = match row.get(x) {
                    Some(b'#') => Some(INK),
                    Some(b'a') => Some(accent),
                    Some(b'l') => Some(light),
                    Some(b'w') => Some(WHITE),
                    _ => None,
                };
                bytes.extend_from_slice(&colour.map_or([0; 4], |c| c.to_srgba().to_u8_array()));
            }
        }
        bytes
    }
}

/// Width and height of an icon's grid.
pub const ICON_SIZE: usize = 12;

/// A node showing `icon`, `scale` screen pixels per icon pixel.
pub fn icon_node(icon: PixelIcon, scale: f32) -> impl Bundle {
    let size = Val::Px(ICON_SIZE as f32 * scale);
    (
        icon,
        Node {
            width: size,
            height: size,
            flex_shrink: 0.0,
            ..default()
        },
    )
}

#[derive(Resource, Default)]
struct IconImages(HashMap<PixelIcon, Handle<Image>>);

fn apply_icons(
    mut commands: Commands,
    mut cache: ResMut<IconImages>,
    images: Option<ResMut<Assets<Image>>>,
    icons: Query<(Entity, &PixelIcon), Changed<PixelIcon>>,
) {
    let Some(mut images) = images else {
        return;
    };
    for (entity, icon) in &icons {
        let handle = cache
            .0
            .entry(*icon)
            .or_insert_with(|| {
                let mut image = Image::new(
                    Extent3d {
                        width: ICON_SIZE as u32,
                        height: ICON_SIZE as u32,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    icon.pixels(),
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::default(),
                );
                image.sampler = ImageSampler::nearest();
                images.add(image)
            })
            .clone();
        commands.entity(entity).insert(ImageNode::new(handle));
    }
}

// ------------------------------------------------------------------ tooltips

#[derive(Resource, Default)]
struct TipState {
    /// The node the pointer rests on, and since when.
    over: Option<(Entity, f32)>,
    shown: Option<Entity>,
}

/// The tooltip on screen. It is spawned hidden; [`place_tip`] puts it
/// in place once its size is known, and only then shows it.
#[derive(Component)]
struct TipNode {
    /// The node it belongs to: centre and upper and lower edge, in
    /// physical pixels.
    centre_x: f32,
    top: f32,
    bottom: f32,
}

/// How far a tooltip stays from the edge of the screen.
const TIP_MARGIN: f32 = 8.0;
/// The gap between a tooltip and its node.
const TIP_GAP: f32 = 6.0;

/// Where the upper left corner of a tooltip of `size` goes, for a node
/// with its centre at `centre_x` and `top` and `bottom` its upper and
/// lower edge, on a screen of `screen` (all in the same pixels).
///
/// It sits centred above the node, but never past an edge of the
/// screen: at the side it slides inward, and with no room above it goes
/// below the node. Wider or higher than the screen, it starts at the
/// margin.
pub fn tip_position(centre_x: f32, top: f32, bottom: f32, size: Vec2, screen: Vec2) -> Vec2 {
    let m = TIP_MARGIN;
    let x = (centre_x - size.x / 2.0).min(screen.x - m - size.x).max(m);
    let above = top - TIP_GAP - size.y;
    let y = if above >= m {
        above
    } else {
        (bottom + TIP_GAP).min(screen.y - m - size.y).max(m)
    };
    Vec2::new(x, y)
}

/// Whether a tooltip may show: always with a mouse; with a finger
/// (`touching`: the pointer is a finger) only while it is down.
pub fn tip_allowed(touching: bool, finger_down: bool) -> bool {
    !touching || finger_down
}

#[allow(clippy::type_complexity)]
fn show_tip(
    mut commands: Commands,
    time: Res<Time>,
    pointer: Option<Res<PointerOnUi>>,
    touch: (
        Option<Res<crate::touch::TouchPointer>>,
        Option<Res<bevy::input::touch::Touches>>,
    ),
    mut state: ResMut<TipState>,
    windows: Query<&Window>,
    tipped: Query<(
        &Tip,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
) {
    // Op een touchscherm blijft de vinger na een tik 'boven' de knop
    // hangen; daar is er alleen een tip zolang de vinger erop ligt (lang
    // drukken), en gaat hij weg zodra de vinger loslaat.
    let (touch_pointer, touches) = touch;
    let allowed = tip_allowed(
        touch_pointer.is_some_and(|t| t.0.is_some()),
        touches.is_some_and(|t| t.iter().next().is_some()),
    );
    let over = pointer
        .and_then(|p| p.button)
        .filter(|e| tipped.contains(*e))
        .filter(|_| allowed);
    let now = time.elapsed_secs();
    if state.over.map(|(e, _)| e) != over {
        state.over = over.map(|e| (e, now));
        if let Some(shown) = state.shown.take() {
            commands.entity(shown).despawn();
        }
    }
    let Some((entity, since)) = state.over else {
        return;
    };
    if state.shown.is_some() || now - since < TIP_DELAY {
        return;
    }
    let Ok((tip, node, transform, visible)) = tipped.get(entity) else {
        return;
    };
    if !visible.get() {
        return;
    }
    // In physical pixels, like the screen below.
    let centre = transform.translation;
    let half = node.size().y / 2.0;
    // A long tip wraps rather than running off a narrow screen.
    let max_width = windows.iter().next().map_or(Val::Auto, |w| {
        Val::Px(
            (w.physical_width() as f32 * node.inverse_scale_factor() - 2.0 * TIP_MARGIN).max(40.0),
        )
    });
    let id = commands
        .spawn((
            TipNode {
                centre_x: centre.x,
                top: centre.y - half,
                bottom: centre.y + half,
            },
            Look::Tip,
            GlobalZIndex(60),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                max_width,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                ..default()
            },
            children![(Label, bold(tip.0.clone(), 14.0, LIGHT_TEXT))],
        ))
        .id();
    state.shown = Some(id);
}

/// Puts a tooltip in place once the layout knows how big it is, and
/// shows it.
fn place_tip(
    windows: Query<&Window>,
    mut tips: Query<(&TipNode, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let screen = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    for (tip, computed, mut node, mut visibility) in &mut tips {
        let size = computed.size();
        if *visibility != Visibility::Hidden || size.x <= 0.0 {
            continue;
        }
        let scale = computed.inverse_scale_factor();
        let at = tip_position(tip.centre_x, tip.top, tip.bottom, size, screen);
        node.left = Val::Px(at.x * scale);
        node.top = Val::Px(at.y * scale);
        *visibility = Visibility::Inherited;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_full_grid() {
        for icon in PixelIcon::ALL {
            let grid = icon.grid();
            for row in grid {
                assert_eq!(row.len(), ICON_SIZE, "{icon:?}: {row}");
                assert!(
                    row.bytes().all(|b| b".#alw".contains(&b)),
                    "{icon:?}: {row}"
                );
            }
            assert_eq!(icon.pixels().len(), ICON_SIZE * ICON_SIZE * 4);
            assert!(
                icon.pixels().chunks(4).any(|p| p[3] == 255),
                "{icon:?} is empty"
            );
        }
    }

    #[test]
    fn a_pressed_button_is_pushed_in() {
        let rest = visual(Look::Button, State::default());
        let pressed = visual(
            Look::Button,
            State {
                hover: true,
                pressed: true,
                ..default()
            },
        );
        assert_eq!(rest.edges.bottom, Val::Px(SIDE), "a shadow side at rest");
        assert_eq!(
            pressed.edges.bottom,
            Val::ZERO,
            "no shadow side when pushed in"
        );
        assert_eq!(pressed.background, colour::PAPER.dark);
    }

    #[test]
    fn chosen_and_disabled_differ_from_rest() {
        let rest = visual(Look::Tab, State::default());
        let on = visual(
            Look::Tab,
            State {
                on: true,
                ..default()
            },
        );
        let off = visual(
            Look::Tile,
            State {
                off: true,
                hover: true,
                ..default()
            },
        );
        assert_ne!(rest.background, on.background);
        assert_eq!(on.background, colour::BLUE.base);
        assert_eq!(on.text, LIGHT_TEXT);
        assert_eq!(off.background, colour::GREY.base);
        assert_eq!(off.text, DISABLED_INK);
        assert!(
            visual(
                Look::Tile,
                State {
                    on: true,
                    ..default()
                }
            )
            .ring
            .is_some()
        );
        assert_eq!(
            visual(
                Look::Button,
                State {
                    on: true,
                    ..default()
                }
            )
            .background,
            ORANGE
        );
    }

    #[test]
    fn every_block_has_an_ink_rim_and_three_tones() {
        for look in [
            Look::Panel,
            Look::Button,
            Look::Primary,
            Look::Danger,
            Look::Tile,
            Look::Field,
            Look::Pill,
            Look::Saldo,
        ] {
            let v = visual(look, State::default());
            assert_eq!(v.rim, RIM, "{look:?}");
            assert_ne!(v.edges, UiRect::ZERO, "{look:?} has a tone edge");
        }
        let primary = visual(Look::Primary, State::default());
        assert_eq!(primary.edge_colours.top, colour::GREEN.light);
        assert_eq!(primary.edge_colours.bottom, colour::GREEN.dark);
        let bar = visual(Look::TitleBar(Accent::Violet), State::default());
        assert_eq!(bar.background, colour::VIOLET.base);
        assert_eq!(bar.edge_colours.bottom, INK);
    }

    #[test]
    fn a_tip_goes_away_when_the_finger_lifts() {
        assert!(tip_allowed(false, false), "muis");
        assert!(tip_allowed(true, true), "vinger ligt op de knop");
        assert!(!tip_allowed(true, false), "vinger is los");
    }

    #[test]
    fn tips_stay_on_screen() {
        let screen = Vec2::new(800.0, 600.0);
        let size = Vec2::new(100.0, 20.0);
        // Room enough: centred above the node.
        assert_eq!(
            tip_position(400.0, 300.0, 340.0, size, screen),
            Vec2::new(350.0, 274.0)
        );
        // At the left and right edge it slides inward.
        assert_eq!(tip_position(2.0, 100.0, 140.0, size, screen).x, TIP_MARGIN);
        assert_eq!(
            tip_position(790.0, 100.0, 140.0, size, screen).x,
            800.0 - TIP_MARGIN - 100.0
        );
        // No room above (a button at the top): below the node.
        assert_eq!(
            tip_position(790.0, 3.0, 50.0, size, screen),
            Vec2::new(692.0, 56.0)
        );
        // Wider than the screen: it starts at the margin.
        let wide = tip_position(50.0, 300.0, 340.0, Vec2::new(900.0, 20.0), screen);
        assert_eq!(wide.x, TIP_MARGIN);
    }

    #[test]
    fn looks_are_applied_and_follow_the_pointer_and_corners() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<PointerOnUi>()
            .insert_resource(Corners { round: true })
            .add_systems(Update, apply_looks);
        let button = app
            .world_mut()
            .spawn((
                Look::Button,
                Node::default(),
                children![(Label, Text::new("x"), TextColor(WHITE))],
            ))
            .id();
        app.update();
        let world = app.world();
        assert_eq!(
            world.get::<BackgroundColor>(button).expect("there").0,
            colour::PAPER.base
        );
        assert_eq!(
            world.get::<Outline>(button).expect("there").width,
            Val::Px(RIM)
        );
        assert_eq!(
            world.get::<Node>(button).expect("there").border.left,
            Val::Px(RIM),
            "room for the rim"
        );
        assert_eq!(
            world.get::<Node>(button).expect("there").border_radius,
            BorderRadius::all(Val::Px(ROUND_BUTTON))
        );
        let label = world.get::<Children>(button).expect("there")[0];
        assert_eq!(world.get::<TextColor>(label).expect("there").0, INK);

        app.world_mut().get_mut::<On>(button).expect("there").0 = true;
        app.update();
        assert_eq!(
            app.world().get::<BackgroundColor>(button).expect("there").0,
            ORANGE
        );

        app.world_mut().resource_mut::<PointerOnUi>().button = Some(button);
        app.world_mut().resource_mut::<PointerOnUi>().pressed = Some(button);
        app.world_mut().get_mut::<On>(button).expect("there").0 = false;
        app.world_mut().resource_mut::<Corners>().round = false;
        app.update();
        let node = app.world().get::<Node>(button).expect("there");
        assert_eq!(node.border.bottom, Val::Px(RIM), "pushed in: only the rim");
        assert_eq!(node.border_radius, BorderRadius::ZERO, "square corners");
    }

    #[test]
    fn on_a_phone_the_werkbalk_fits_in_one_row() {
        // 390 wide, 14 from both edges: nine tools fit at full size.
        let room = 390.0 - 2.0 * TOOLBAR_MARGIN;
        assert_eq!(compact_tool_size(room, 9), COMPACT_TOOL_SIZE);
        // 320 wide (and the UI at 0.84): the tools shrink until they fit.
        let room = 320.0 / crate::mobiel::ui_scale(320.0) - 2.0 * TOOLBAR_MARGIN;
        let size = compact_tool_size(room, 11);
        assert!(size < COMPACT_TOOL_SIZE);
        assert!(11.0 * size + 10.0 * COMPACT_TOOL_GAP <= room);
        // No tools yet: the usual size.
        assert_eq!(compact_tool_size(room, 0), COMPACT_TOOL_SIZE);
    }

    #[test]
    fn tools_line_up_by_slot_and_their_text_becomes_the_tip() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_systems(Startup, spawn_toolbars)
            .add_systems(Update, (order_tools, tool_tips));
        app.update();
        let bars = *app.world().resource::<Toolbars>();
        let mut spawn = |slot: u8, label: &str| {
            let world = app.world_mut();
            let mut commands = world.commands();
            let tool = spawn_tool(
                &mut commands,
                Some(&bars),
                Bar::Bottom,
                slot,
                PixelIcon::Markt,
                (),
            );
            commands.entity(tool).with_child(Text::new(label));
            world.flush();
            tool
        };
        let late = spawn(slot::UITERLIJK, "Uiterlijk");
        let early = spawn(slot::MARKT, "Markt");
        app.update();
        app.update();
        let world = app.world();
        let row: Vec<Entity> = world
            .get::<Children>(bars.bottom)
            .expect("tools")
            .iter()
            .collect();
        assert_eq!(
            row,
            vec![early, late],
            "Markt first, whatever spawned first"
        );
        assert_eq!(world.get::<Tip>(early).expect("a tip").0, "Markt");
        let text = world.get::<Children>(early).expect("children")[1];
        assert_eq!(
            world.get::<Node>(text).expect("a node").display,
            Display::None,
            "the label only shows as tip"
        );
    }
}
