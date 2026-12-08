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
/// corner buttons. `web/index.html` puts the phone's text field there too.
pub const CHAT_BOTTOM_COMPACT: f32 = 60.0;
/// Where the status line sits on a compact screen, from the bottom: above
/// the chat bar, whose hint takes two lines on a phone.
pub const STATUS_BOTTOM_COMPACT: f32 = 124.0;
/// Where notices sit on a compact screen, from the bottom: above the
/// status line, which may take two lines.
pub const NOTICE_BOTTOM_COMPACT: f32 = 176.0;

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
            .add_systems(
                PostUpdate,
                (follow_window, fit_in_parent, place, chat_bar_aside)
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

type Panels<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
    (With<Solid>, Without<ChatBar>),
>;

/// Hides the chat bar while a panel lies over it (on a compact screen),
/// using last frame's layout.
fn chat_bar_aside(
    compact: Res<Compact>,
    bars: Query<(&ComputedNode, &UiGlobalTransform), With<ChatBar>>,
    panels: Panels,
    mut rows: Query<&mut Visibility, With<StepsAside>>,
    mut aside: ResMut<ChatBarAside>,
) {
    let rect = |node: &ComputedNode, at: &UiGlobalTransform| {
        Rect::from_center_size(at.translation, node.size())
    };
    let covered = compact.0
        && bars.iter().any(|(bar, at)| {
            let bar = rect(bar, at);
            panels.iter().any(|(node, at, visible)| {
                visible.get() && node.size() != Vec2::ZERO && overlaps(bar, rect(node, at))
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
    fn only_real_overlap_counts() {
        let bar = Rect::new(0.0, 100.0, 300.0, 140.0);
        assert!(overlaps(bar, Rect::new(10.0, 50.0, 200.0, 120.0)));
        // Touching edges, or far away, is not covering.
        assert!(!overlaps(bar, Rect::new(0.0, 60.0, 300.0, 100.0)));
        assert!(!overlaps(bar, Rect::new(400.0, 0.0, 500.0, 500.0)));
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
                Verschuif::bottom(CHAT_BOTTOM_COMPACT),
            ))
            .id();
        app.update();
        let node = |app: &App, e| app.world().get::<Node>(e).expect("node").clone();
        assert_eq!(node(&app, status).top, Val::Px(84.0));
        assert_eq!(node(&app, chat).bottom, Val::Px(CHAT_BOTTOM_COMPACT));
        assert_eq!(node(&app, chat).top, Val::Auto);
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
