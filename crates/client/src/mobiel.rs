//! The layout on a small screen, such as a phone held upright.
//!
//! Below [`COMPACT_WIDTH`] logical pixels the screen is *compact*:
//!
//! - the chat bar moves up, above the buttons in the bottom corners
//!   (**Uiterlijk**, **Bouwen**);
//! - the status line (and the notices under it) move to the bottom, above
//!   the chat bar: at the top the two rows of buttons on the right would
//!   lie on top of it, and the panels that open under those buttons too;
//! - the Kleurvlak scoreboard moves to the top, under the buttons;
//! - a panel that opens over the chat bar (**Uiterlijk** and the rugzak
//!   grow up from the bottom corners) hides the bar and the status line
//!   until it closes, so taps reach the panel ([`ChatBarAside`]);
//! - on very narrow screens the whole UI shrinks a little ([`ui_scale`]).
//!
//! On every screen the chat bar keeps clear of the werkbalk at the bottom
//! left ([`chat_spot`]): in the middle where it fits, otherwise moved to
//! the right of the werkbalk, and on a screen too narrow for that above it.
//!
//! Parts that move carry a [`Verschuif`] with their compact place. And on
//! every screen a node of a fixed width is never wider than the node it
//! sits in, so panels fit on a phone and their text wraps.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use crate::ui_hit::Solid;

/// Screens narrower than this (in logical pixels) are compact.
pub const COMPACT_WIDTH: f32 = 700.0;
/// The UI shrinks on screens narrower than this…
const SHRINK_BELOW: f32 = 380.0;
/// …but never below this factor.
const MIN_UI_SCALE: f32 = 0.8;
/// Where the chat bar sits on a compact screen, from the bottom: above the
/// corner buttons. The phone's text field in `web/index.html` follows the
/// bar wherever it goes (`toetsenbord.rs`).
pub const CHAT_BOTTOM_COMPACT: f32 = 60.0;
/// Where the status line sits on a compact screen, from the bottom: above
/// the chat bar, whose hint takes two lines on a phone.
pub const STATUS_BOTTOM_COMPACT: f32 = 124.0;
/// Where notices sit on a compact screen, from the bottom: above the
/// status line, which may take two lines.
pub const NOTICE_BOTTOM_COMPACT: f32 = 176.0;

/// Where the chat bar sits on a wide screen, from the bottom.
pub const CHAT_BOTTOM: f32 = 16.0;
/// The chat bar is at most this wide…
pub const CHAT_WIDTH: f32 = 520.0;
/// …and at most this part of the screen, in the middle.
pub const CHAT_SHARE: f32 = 0.92;
/// Space between the chat bar and the werkbalk.
const CHAT_GAP: f32 = 12.0;
/// Distance of the chat bar from the right edge when it moves aside.
const CHAT_EDGE: f32 = 14.0;
/// The chat bar goes next to the werkbalk only if this much room is left
/// there; with less it goes above the werkbalk.
const CHAT_MIN_ROOM: f32 = 340.0;

/// Whether the screen is compact.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compact(pub bool);

/// A part of the screen that takes another place on a compact screen:
/// its `top`, `bottom`, `left` and `right` there, where given.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct Verschuif {
    pub top: Option<Val>,
    pub bottom: Option<Val>,
    pub left: Option<Val>,
    pub right: Option<Val>,
}

impl Verschuif {
    /// `top` logical pixels from the top on a compact screen.
    pub fn top(top: f32) -> Self {
        Self {
            top: Some(Val::Px(top)),
            bottom: Some(Val::Auto),
            ..default()
        }
    }

    /// In the top right corner on a compact screen: `top` and `right`
    /// logical pixels from the edges.
    pub fn top_right(top: f32, right: f32) -> Self {
        Self {
            top: Some(Val::Px(top)),
            bottom: Some(Val::Auto),
            left: Some(Val::Auto),
            right: Some(Val::Px(right)),
        }
    }

    /// `bottom` logical pixels from the bottom on a compact screen.
    pub fn bottom(bottom: f32) -> Self {
        Self {
            top: Some(Val::Auto),
            bottom: Some(Val::Px(bottom)),
            ..default()
        }
    }
}

/// The chat bar itself (the rounded bar, not its row).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ChatBar;

/// The row the chat bar sits in: [`keep_chat_clear`] places it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ChatRow;

/// The place of the chat bar's row (in pixels of the UI): its distance
/// from the left, right and bottom edge. The bar sits in the middle of it.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct ChatSpot {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    /// Above the werkbalk, where the panels that grow up from the bottom
    /// left lie too.
    pub lifted: bool,
}

impl Default for ChatSpot {
    fn default() -> Self {
        Self {
            left: 0.0,
            right: 0.0,
            bottom: CHAT_BOTTOM,
            lifted: false,
        }
    }
}

/// Where the chat bar goes on a screen `width` wide, with the werkbalk
/// reaching `tools_right` from the left and `tools_top` from the bottom
/// (zero when it is empty), all in pixels of the UI.
///
/// In the middle at its usual height if it does not touch the werkbalk
/// there; else to the right of the werkbalk if there is room; else in the
/// middle above it.
pub fn chat_spot(width: f32, tools_right: f32, tools_top: f32, compact: bool) -> ChatSpot {
    let bottom = if compact {
        CHAT_BOTTOM_COMPACT
    } else {
        CHAT_BOTTOM
    };
    let middle = ChatSpot {
        bottom,
        ..default()
    };
    if tools_right <= 0.0 || tools_top <= 0.0 || tools_top <= bottom {
        return middle;
    }
    let bar = CHAT_WIDTH.min(width * CHAT_SHARE);
    let clear = tools_right + CHAT_GAP;
    if (width - bar) / 2.0 >= clear {
        return middle;
    }
    if width - CHAT_EDGE - clear >= CHAT_MIN_ROOM {
        return ChatSpot {
            left: clear,
            right: CHAT_EDGE,
            bottom,
            lifted: false,
        };
    }
    ChatSpot {
        bottom: tools_top + CHAT_GAP,
        lifted: true,
        ..middle
    }
}

/// Hidden while the chat bar is aside: the bar's row, and the status line
/// above it, which the same panels cover.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StepsAside;

/// A panel covers the chat bar on a compact screen: the bar is hidden, and
/// so is the phone's text field over it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatBarAside(pub bool);

/// Whether two screen rectangles overlap by more than an edge.
pub fn overlaps(a: Rect, b: Rect) -> bool {
    let both = a.intersect(b);
    both.width() > 0.0 && both.height() > 0.0
}

/// The place a [`Verschuif`] part has on a wide screen.
#[derive(Component, Debug, Clone, Copy)]
struct Wide {
    top: Val,
    bottom: Val,
    left: Val,
    right: Val,
}

/// Whether a window `width` logical pixels wide is compact.
pub fn is_compact(width: f32) -> bool {
    width > 0.0 && width < COMPACT_WIDTH
}

/// How large the UI is drawn on a screen `width` logical pixels wide.
pub fn ui_scale(width: f32) -> f32 {
    if width <= 0.0 {
        return 1.0;
    }
    (width / SHRINK_BELOW).clamp(MIN_UI_SCALE, 1.0)
}

/// The compact layout.
pub struct MobielPlugin;

impl Plugin for MobielPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Compact>()
            .init_resource::<ChatBarAside>()
            .init_resource::<ChatSpot>()
            .add_systems(
                PostUpdate,
                (
                    follow_window,
                    fit_in_parent,
                    place,
                    keep_chat_clear,
                    chat_bar_aside,
                )
                    .chain()
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

fn follow_window(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut compact: ResMut<Compact>,
    scale: Option<ResMut<UiScale>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let width = window.width();
    compact.set_if_neq(Compact(is_compact(width)));
    if let Some(mut scale) = scale {
        let wanted = ui_scale(width);
        if scale.0 != wanted {
            scale.0 = wanted;
        }
    }
}

/// A node of a fixed width is never wider than its parent.
fn fit_in_parent(mut nodes: Query<&mut Node, Added<Node>>) {
    for mut node in &mut nodes {
        if matches!(node.width, Val::Px(_)) && node.max_width == Val::Auto {
            node.max_width = Val::Percent(100.0);
        }
    }
}

fn place(
    mut commands: Commands,
    compact: Res<Compact>,
    mut parts: Query<(Entity, &Verschuif, &mut Node, Option<&Wide>)>,
    added: Query<(), Added<Verschuif>>,
) {
    if !compact.is_changed() && added.is_empty() {
        return;
    }
    for (entity, shift, mut node, wide) in &mut parts {
        let wide = match wide {
            Some(wide) => *wide,
            None => {
                let wide = Wide {
                    top: node.top,
                    bottom: node.bottom,
                    left: node.left,
                    right: node.right,
                };
                commands.entity(entity).insert(wide);
                wide
            }
        };
        let place = if compact.0 {
            Wide {
                top: shift.top.unwrap_or(wide.top),
                bottom: shift.bottom.unwrap_or(wide.bottom),
                left: shift.left.unwrap_or(wide.left),
                right: shift.right.unwrap_or(wide.right),
            }
        } else {
            wide
        };
        if (node.top, node.bottom, node.left, node.right)
            != (place.top, place.bottom, place.left, place.right)
        {
            node.top = place.top;
            node.bottom = place.bottom;
            node.left = place.left;
            node.right = place.right;
        }
    }
}

/// Puts the chat bar's row where it does not touch the werkbalk, using
/// last frame's layout of the werkbalk.
fn keep_chat_clear(
    compact: Res<Compact>,
    bars: Option<Res<crate::uikit::Toolbars>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    tools: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility)>,
    mut rows: Query<&mut Node, With<ChatRow>>,
    mut spot: ResMut<ChatSpot>,
    scale: Option<Res<UiScale>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let (mut right, mut top) = (0.0, 0.0);
    // From the window's pixels to the UI's; the werkbalk's layout knows
    // it exactly once it has one.
    let mut to_ui = 1.0 / (window.scale_factor() * scale.map_or(1.0, |s| s.0)).max(0.01);
    if let Some((node, at, visible)) = bars.and_then(|b| tools.get(b.bottom).ok())
        && node.inverse_scale_factor() > 0.0
    {
        to_ui = node.inverse_scale_factor();
        if visible.get() && node.size() != Vec2::ZERO {
            let rect = Rect::from_center_size(at.translation, node.size());
            right = rect.max.x * to_ui;
            top = (window.physical_height() as f32 - rect.min.y) * to_ui;
        }
    }
    let width = window.physical_width() as f32 * to_ui;
    let wanted = chat_spot(width, right, top, compact.0);
    spot.set_if_neq(wanted);
    for mut node in &mut rows {
        let place = (
            Val::Px(wanted.left),
            Val::Px(wanted.right),
            Val::Px(wanted.bottom),
        );
        if (node.left, node.right, node.bottom) != place {
            (node.left, node.right, node.bottom) = place;
        }
    }
}

type Panels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
    (With<Solid>, Without<ChatBar>),
>;

/// Of `entity` in een rij ligt die zelf opzij stapt (de chatbalk, de
/// statusregel). Zo'n rij is geen paneel: als die de chatbalk raakt, zou
/// hij zichzelf en de chatbalk verbergen, en dan weer tonen, elk beeld om
/// en om.
fn steps_aside_itself(
    entity: Entity,
    rows: &Query<(), With<StepsAside>>,
    parents: &Query<&ChildOf>,
) -> bool {
    std::iter::once(entity)
        .chain(parents.iter_ancestors(entity))
        .any(|e| rows.contains(e))
}

/// Hides the chat bar while a panel lies over it (on a compact screen, or
/// when the bar sits above the werkbalk), using last frame's layout.
#[allow(clippy::too_many_arguments)]
fn chat_bar_aside(
    compact: Res<Compact>,
    spot: Res<ChatSpot>,
    bars: Query<(&ComputedNode, &UiGlobalTransform), With<ChatBar>>,
    panels: Panels,
    aside_rows: Query<(), With<StepsAside>>,
    parents: Query<&ChildOf>,
    mut rows: Query<&mut Visibility, With<StepsAside>>,
    mut aside: ResMut<ChatBarAside>,
) {
    let rect = |node: &ComputedNode, at: &UiGlobalTransform| {
        Rect::from_center_size(at.translation, node.size())
    };
    let covered = (compact.0 || spot.lifted)
        && bars.iter().any(|(bar, at)| {
            let bar = rect(bar, at);
            panels.iter().any(|(entity, node, at, visible)| {
                visible.get()
                    && node.size() != Vec2::ZERO
                    && overlaps(bar, rect(node, at))
                    && !steps_aside_itself(entity, &aside_rows, &parents)
            })
        });
    aside.set_if_neq(ChatBarAside(covered));
    let wanted = if covered {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut visibility in &mut rows {
        visibility.set_if_neq(wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::type_complexity)]
    fn de_statusregel_is_geen_paneel_over_de_chatbalk() {
        let mut world = World::new();
        let rij = world.spawn(StepsAside).id();
        let pil = world.spawn((Solid, ChildOf(rij))).id();
        let deel = world.spawn((Solid, ChildOf(pil))).id();
        let paneel = world.spawn(Solid).id();
        let mut state: bevy::ecs::system::SystemState<(
            Query<(), With<StepsAside>>,
            Query<&ChildOf>,
        )> = bevy::ecs::system::SystemState::new(&mut world);
        let (rows, parents) = state.get(&world).expect("queries");
        assert!(steps_aside_itself(pil, &rows, &parents));
        assert!(steps_aside_itself(deel, &rows, &parents));
        assert!(!steps_aside_itself(paneel, &rows, &parents));
    }

    #[test]
    fn only_real_overlap_counts() {
        let bar = Rect::new(0.0, 100.0, 300.0, 140.0);
        assert!(overlaps(bar, Rect::new(10.0, 50.0, 200.0, 120.0)));
        // Touching edges, or far away, is not covering.
        assert!(!overlaps(bar, Rect::new(0.0, 60.0, 300.0, 100.0)));
        assert!(!overlaps(bar, Rect::new(400.0, 0.0, 500.0, 500.0)));
    }

    /// The werkbalk of PR #85 with all nine tools: 9 × 52 + 8 × 8 wide,
    /// 14 from the edges.
    const WIDE_TOOLS_RIGHT: f32 = 14.0 + 9.0 * 52.0 + 8.0 * 8.0;
    const WIDE_TOOLS_TOP: f32 = 14.0 + 52.0;

    /// The left edge of the chat bar for a spot.
    fn bar_left(width: f32, spot: ChatSpot) -> f32 {
        let row = width - spot.left - spot.right;
        let bar = CHAT_WIDTH.min(row * CHAT_SHARE);
        spot.left + (row - bar) / 2.0
    }

    #[test]
    fn the_chat_bar_never_lies_on_the_werkbalk() {
        for width in (320..=2560).step_by(10) {
            let width = width as f32;
            let compact = is_compact(width);
            let (right, top) = if compact {
                // One row of the smallest tools under the chat bar.
                (width - 14.0, 14.0 + 36.0)
            } else {
                (WIDE_TOOLS_RIGHT, WIDE_TOOLS_TOP)
            };
            let spot = chat_spot(width, right, top, compact);
            let beside = bar_left(width, spot) >= right;
            let above = spot.bottom >= top;
            assert!(beside || above, "{width}: {spot:?}");
            // And it stays on the screen, wide enough to type in.
            let row = width - spot.left - spot.right;
            assert!(row * CHAT_SHARE >= 290.0, "{width}: {spot:?}");
        }
    }

    #[test]
    fn the_chat_bar_moves_only_as_far_as_it_must() {
        // A very wide screen: in the middle, as always.
        assert_eq!(
            chat_spot(1920.0, WIDE_TOOLS_RIGHT, WIDE_TOOLS_TOP, false),
            ChatSpot::default()
        );
        // A laptop: to the right of the werkbalk, at the same height.
        let laptop = chat_spot(1280.0, WIDE_TOOLS_RIGHT, WIDE_TOOLS_TOP, false);
        assert_eq!(laptop.bottom, CHAT_BOTTOM);
        assert!(laptop.left > WIDE_TOOLS_RIGHT && !laptop.lifted);
        // A small window: above the werkbalk, where panels may cover it.
        let small = chat_spot(800.0, WIDE_TOOLS_RIGHT, WIDE_TOOLS_TOP, false);
        assert!(small.lifted && small.bottom > WIDE_TOOLS_TOP);
        // A phone whose werkbalk fits under the bar: where it always was.
        assert_eq!(
            chat_spot(390.0, 376.0, 50.0, true),
            ChatSpot {
                bottom: CHAT_BOTTOM_COMPACT,
                ..default()
            }
        );
        // Before the werkbalk has a layout: in the middle.
        assert_eq!(chat_spot(1280.0, 0.0, 0.0, false), ChatSpot::default());
    }

    #[test]
    fn a_phone_is_compact_and_a_laptop_is_not() {
        assert!(is_compact(390.0));
        assert!(is_compact(699.0));
        assert!(!is_compact(700.0));
        assert!(!is_compact(1280.0));
        assert!(!is_compact(0.0));
    }

    #[test]
    fn only_very_narrow_screens_shrink_the_ui() {
        assert_eq!(ui_scale(1280.0), 1.0);
        assert_eq!(ui_scale(390.0), 1.0);
        assert!((ui_scale(342.0) - 0.9).abs() < 1e-6);
        assert_eq!(ui_scale(200.0), MIN_UI_SCALE);
        assert_eq!(ui_scale(0.0), 1.0);
    }

    fn app(width: f32) -> App {
        let mut app = App::new();
        app.add_plugins(MobielPlugin);
        let mut window = Window::default();
        window.resolution.set(width, 800.0);
        app.world_mut().spawn((window, PrimaryWindow));
        app
    }

    #[test]
    fn on_a_phone_parts_move_and_back_on_a_wide_screen() {
        let mut app = app(390.0);
        let status = app
            .world_mut()
            .spawn((
                Node {
                    top: Val::Px(12.0),
                    ..default()
                },
                Verschuif::top(84.0),
            ))
            .id();
        let chat = app
            .world_mut()
            .spawn((
                Node {
                    bottom: Val::Px(16.0),
                    ..default()
                },
                ChatRow,
            ))
            .id();
        app.update();
        let node = |app: &App, e| app.world().get::<Node>(e).expect("node").clone();
        assert_eq!(node(&app, status).top, Val::Px(84.0));
        assert_eq!(node(&app, chat).bottom, Val::Px(CHAT_BOTTOM_COMPACT));
        assert!(app.world().resource::<Compact>().0);

        // The window becomes wide: everything goes back.
        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .expect("window")
            .resolution
            .set(1280.0, 800.0);
        app.update();
        assert_eq!(node(&app, status).top, Val::Px(12.0));
        assert_eq!(node(&app, chat).bottom, Val::Px(16.0));
        assert!(!app.world().resource::<Compact>().0);
    }

    #[test]
    fn fixed_widths_fit_in_their_parent() {
        let mut app = app(390.0);
        let panel = app
            .world_mut()
            .spawn(Node {
                width: Val::Px(440.0),
                ..default()
            })
            .id();
        let capped = app
            .world_mut()
            .spawn(Node {
                width: Val::Px(440.0),
                max_width: Val::Px(300.0),
                ..default()
            })
            .id();
        app.update();
        let max = |e| app.world().get::<Node>(e).expect("node").max_width;
        assert_eq!(max(panel), Val::Percent(100.0));
        assert_eq!(max(capped), Val::Px(300.0));
    }
}
