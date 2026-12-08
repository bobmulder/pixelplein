//! Which of our screen panels and buttons the pointer is over, and clicks
//! on buttons.
//!
//! A plain hit test on the laid-out UI nodes: it works the same natively
//! and in the browser, without the picking pipeline.

use bevy::prelude::*;
use bevy::ui::{CalculatedClip, ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;

/// A panel or button that catches the pointer: clicks on it do not reach
/// the floor.
#[derive(Component, Default)]
pub struct Solid;

/// A button: pressing and releasing on it sends [`ButtonClicked`].
#[derive(Component, Default)]
#[require(Solid)]
pub struct ClickButton;

/// A [`ClickButton`] was clicked.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonClicked(pub Entity);

/// What the pointer is over this frame.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerOnUi {
    /// Over any [`Solid`] node.
    pub any: bool,
    /// The button under the pointer.
    pub button: Option<Entity>,
    /// The button the left mouse button went down on.
    pub pressed: Option<Entity>,
}

/// Tracks [`PointerOnUi`] and sends [`ButtonClicked`].
pub struct UiHitPlugin;

impl Plugin for UiHitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PointerOnUi>()
            .add_message::<ButtonClicked>()
            .add_systems(PreUpdate, hit_test.after(bevy::input::InputSystems))
            .add_systems(Update, scroll_lists);
    }
}

type Nodes<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        Has<ClickButton>,
        Option<&'static CalculatedClip>,
    ),
    With<Solid>,
>;

pub fn hit_test(
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    touch: Option<Res<crate::touch::TouchPointer>>,
    nodes: Nodes,
    mut state: ResMut<PointerOnUi>,
    mut clicked: MessageWriter<ButtonClicked>,
) {
    let cursor = windows
        .single()
        .ok()
        .and_then(|w| crate::touch::physical_pointer(w, touch.as_deref()));
    let mut any = false;
    let mut button = None;
    if let Some(cursor) = cursor {
        for (entity, node, transform, visible, is_button, clip) in &nodes {
            if !visible.get() || node.size() == Vec2::ZERO {
                continue;
            }
            // Scrolled out of sight in a list: not there.
            if clip.is_some_and(|c| !c.contains_point(cursor)) {
                continue;
            }
            if node.contains_point(*transform, cursor) {
                any = true;
                if is_button {
                    button = Some(entity);
                }
            }
        }
    }
    state.any = any;
    state.button = button;
    let Some(buttons) = buttons else {
        return;
    };
    if buttons.just_pressed(MouseButton::Left) {
        state.pressed = button;
    }
    if buttons.just_released(MouseButton::Left)
        && let Some(pressed) = state.pressed.take()
        && Some(pressed) == button
    {
        clicked.write(ButtonClicked(pressed));
    }
}

/// A list that scrolls with the mouse wheel while the pointer is over it.
/// Give it `overflow: Overflow::scroll_y()` and a maximum height.
#[derive(Component, Debug, Clone, Copy)]
pub struct ScrollList;

/// Pixels scrolled per line of the mouse wheel.
const SCROLL_LINE: f32 = 40.0;

fn scroll_lists(
    windows: Query<&Window, With<PrimaryWindow>>,
    scroll: Option<Res<bevy::input::mouse::AccumulatedMouseScroll>>,
    mut lists: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &mut ScrollPosition,
        ),
        With<ScrollList>,
    >,
) {
    use bevy::input::mouse::MouseScrollUnit;
    let Some(scroll) = scroll else {
        return;
    };
    let dy = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y * SCROLL_LINE,
        MouseScrollUnit::Pixel => scroll.delta.y,
    };
    let Some(cursor) = windows
        .single()
        .ok()
        .and_then(Window::physical_cursor_position)
    else {
        return;
    };
    if dy == 0.0 {
        return;
    }
    for (node, transform, visible, mut position) in &mut lists {
        if visible.get() && node.contains_point(*transform, cursor) {
            position.y = (position.y - dy).max(0.0);
        }
    }
}
