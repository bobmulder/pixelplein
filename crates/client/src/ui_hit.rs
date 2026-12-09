//! Which of our screen panels and buttons the pointer is over, and clicks
//! on buttons.
//!
//! A plain hit test on the laid-out UI nodes: it works the same natively
//! and in the browser, without the picking pipeline.

use bevy::prelude::*;
use bevy::ui::{CalculatedClip, ComputedNode, ComputedStackIndex, UiGlobalTransform};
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
            .add_systems(PreUpdate, hit_test.after(bevy::input::InputSystems));
        if !app.is_plugin_added::<crate::scrollen::ScrollenPlugin>() {
            app.add_plugins(crate::scrollen::ScrollenPlugin);
        }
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
        Option<&'static ComputedStackIndex>,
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
    // The topmost solid node under the pointer, and whether it is a
    // button: a button under a window (or under the title bar of a
    // scrolled window) is covered, so it does not get the click.
    let mut top: Option<(u32, Entity, bool)> = None;
    if let Some(cursor) = cursor {
        for (entity, node, transform, visible, is_button, clip, stack) in &nodes {
            if !visible.get() || node.size() == Vec2::ZERO {
                continue;
            }
            // Scrolled out of sight in a list: not there.
            if clip.is_some_and(|c| !c.contains_point(cursor)) {
                continue;
            }
            if node.contains_point(*transform, cursor) {
                any = true;
                let depth = stack.map_or(0, |s| s.0);
                if top.is_none_or(|(d, ..)| depth >= d) {
                    top = Some((depth, entity, is_button));
                }
            }
        }
    }
    let button = top.and_then(|(_, entity, is_button)| is_button.then_some(entity));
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
