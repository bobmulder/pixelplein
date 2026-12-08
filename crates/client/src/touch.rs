//! Touch screens: tap, drag and pinch on a phone or tablet.
//!
//! One finger acts as the left mouse button: a tap is a click (walk, use
//! spul, press a button) and a drag pans the camera, through the same
//! code as the mouse ([`crate::input`], [`crate::camera`],
//! [`crate::ui_hit`]). Those read the pointer with [`pointer`], which is
//! the finger while it is down and the mouse otherwise.
//!
//! Two fingers zoom by pinching and pan by moving together. A gesture
//! that ever had two fingers is never a click, and a new one-finger
//! press only starts once all fingers have left the screen.

use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::window::{CursorMoved, PrimaryWindow};

use crate::camera::{MAX_SCALE, MIN_SCALE, WorldCamera};
use crate::input::PressStart;
use crate::ui_hit::PointerOnUi;

/// Where the finger that acts as the mouse is, in logical pixels from the
/// top left of the window. Stays after the finger lifts, so the release
/// lands on the same spot, until the mouse moves.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct TouchPointer(pub Option<Vec2>);

/// The pointer: the finger on a touch screen, otherwise the mouse cursor.
pub fn pointer(window: &Window, touch: Option<&TouchPointer>) -> Option<Vec2> {
    touch.and_then(|t| t.0).or_else(|| window.cursor_position())
}

/// [`pointer`] in physical pixels, as the UI hit test wants it.
pub fn physical_pointer(window: &Window, touch: Option<&TouchPointer>) -> Option<Vec2> {
    match touch.and_then(|t| t.0) {
        Some(p) => Some(p * window.scale_factor()),
        None => window.physical_cursor_position(),
    }
}

/// The state of the current touch gesture.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct Gesture {
    /// The emulated left button is down.
    pressed: bool,
    /// A second finger came: no click, and no new press until every
    /// finger has lifted.
    multi: bool,
    pinch: Option<Pinch>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pinch {
    start_distance: f32,
    start_scale: f32,
    last_middle: Vec2,
}

/// What one frame of touches does.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct TouchStep {
    /// Press the emulated left button.
    pub press: bool,
    /// Release it.
    pub release: bool,
    /// Where the pointer is now, if a finger is on it.
    pub pointer: Option<Vec2>,
    /// The press stops being a click: a second finger came.
    pub cancel_click: bool,
    /// New orthographic scale of the world camera.
    pub scale: Option<f32>,
    /// How far to drag the room, in logical screen pixels.
    pub pan: Vec2,
}

/// The camera scale for a pinch that started at `start_scale` with the
/// fingers `start_distance` apart and is now `distance` apart: fingers
/// apart zoom in (a smaller scale).
pub fn pinch_scale(start_scale: f32, start_distance: f32, distance: f32) -> f32 {
    if distance <= 0.0 || start_distance <= 0.0 {
        return start_scale;
    }
    (start_scale * start_distance / distance).clamp(MIN_SCALE, MAX_SCALE)
}

impl Gesture {
    /// One frame: `down` are the fingers on the screen, oldest first;
    /// `tapped` is where a finger lifted this frame, if one did; `scale`
    /// is the camera's scale now.
    pub fn step(&mut self, down: &[Vec2], tapped: Option<Vec2>, scale: f32) -> TouchStep {
        let mut step = TouchStep::default();
        match down {
            [] => {
                if self.pressed {
                    step.release = true;
                    step.pointer = tapped;
                } else if let Some(at) = tapped
                    && !self.multi
                {
                    // Down and up within one frame: still a tap.
                    step.press = true;
                    step.release = true;
                    step.pointer = Some(at);
                }
                *self = Self::default();
            }
            [one] => {
                self.pinch = None;
                if self.multi {
                    // Back to one finger after a pinch: nothing until all
                    // fingers have lifted.
                } else {
                    step.press = !self.pressed;
                    self.pressed = true;
                    step.pointer = Some(*one);
                }
            }
            [a, b, ..] => {
                if !self.multi {
                    self.multi = true;
                    step.cancel_click = self.pressed;
                }
                let distance = a.distance(*b);
                let middle = (*a + *b) / 2.0;
                match &mut self.pinch {
                    None => {
                        self.pinch = Some(Pinch {
                            start_distance: distance,
                            start_scale: scale,
                            last_middle: middle,
                        });
                    }
                    Some(pinch) => {
                        step.scale = Some(pinch_scale(
                            pinch.start_scale,
                            pinch.start_distance,
                            distance,
                        ));
                        step.pan = middle - pinch.last_middle;
                        pinch.last_middle = middle;
                    }
                }
            }
        }
        step
    }
}

/// Touch gestures on the game.
pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        // Registered by Bevy's window plugin too; headless tests lack it.
        app.add_message::<CursorMoved>()
            .init_resource::<TouchPointer>()
            .init_resource::<Gesture>()
            .init_resource::<PressStart>()
            .add_systems(
                PreUpdate,
                touch_gestures
                    .after(bevy::input::InputSystems)
                    .before(crate::ui_hit::hit_test),
            );
    }
}

#[allow(clippy::too_many_arguments)]
fn touch_gestures(
    touches: Option<Res<Touches>>,
    buttons: Option<ResMut<ButtonInput<MouseButton>>>,
    mut moved: MessageReader<CursorMoved>,
    mut gesture: ResMut<Gesture>,
    mut pointer: ResMut<TouchPointer>,
    mut press: ResMut<PressStart>,
    ui: Option<ResMut<PointerOnUi>>,
    windows: Query<(), With<PrimaryWindow>>,
    mut cameras: Query<(&mut Transform, &mut Projection), WorldCamera>,
) {
    if windows.is_empty() {
        return;
    }
    let (Some(touches), Some(mut buttons)) = (touches, buttons) else {
        return;
    };
    let mut down: Vec<_> = touches.iter().map(|t| (t.id(), t.position())).collect();
    down.sort_by_key(|(id, _)| *id);
    let down: Vec<Vec2> = down.into_iter().map(|(_, p)| p).collect();
    let tapped = touches
        .iter_just_released()
        .chain(touches.iter_just_canceled())
        .map(|t| t.position())
        .next();

    // The mouse moved without a finger down: the mouse is the pointer.
    if moved.read().count() > 0 && down.is_empty() && tapped.is_none() {
        pointer.0 = None;
    }
    let scale = cameras
        .iter()
        .find_map(|(_, p)| match p {
            Projection::Orthographic(o) => Some(o.scale),
            _ => None,
        })
        .unwrap_or(1.0);

    let step = gesture.step(&down, tapped, scale);
    if let Some(at) = step.pointer {
        pointer.0 = Some(at);
    }
    if step.press {
        buttons.press(MouseButton::Left);
    }
    if step.release {
        buttons.release(MouseButton::Left);
    }
    if step.cancel_click {
        press.0 = None;
        if let Some(mut ui) = ui {
            ui.pressed = None;
        }
    }
    if step.scale.is_some() || step.pan != Vec2::ZERO {
        for (mut transform, mut projection) in &mut cameras {
            if let Projection::Orthographic(ortho) = projection.as_mut() {
                if let Some(scale) = step.scale {
                    ortho.scale = scale;
                }
                transform.translation.x -= step.pan.x * ortho.scale;
                transform.translation.y += step.pan.y * ortho.scale;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Vec2 = Vec2::new(100.0, 200.0);
    const B: Vec2 = Vec2::new(200.0, 200.0);

    #[test]
    fn a_finger_presses_and_lifting_releases() {
        let mut g = Gesture::default();
        let s = g.step(&[A], None, 1.0);
        assert!(s.press && !s.release);
        assert_eq!(s.pointer, Some(A));
        // Holding does not press again, but follows the finger.
        let s = g.step(&[A + Vec2::X], None, 1.0);
        assert!(!s.press);
        assert_eq!(s.pointer, Some(A + Vec2::X));
        let s = g.step(&[], Some(A + Vec2::X), 1.0);
        assert!(s.release && !s.press);
        assert_eq!(s.pointer, Some(A + Vec2::X));
        // Nothing more after that.
        assert_eq!(g.step(&[], None, 1.0), TouchStep::default());
    }

    #[test]
    fn a_tap_within_one_frame_is_still_a_click() {
        let mut g = Gesture::default();
        let s = g.step(&[], Some(A), 1.0);
        assert!(s.press && s.release);
        assert_eq!(s.pointer, Some(A));
    }

    #[test]
    fn a_second_finger_cancels_the_click_and_pinches() {
        let mut g = Gesture::default();
        g.step(&[A], None, 1.0);
        let s = g.step(&[A, B], None, 1.0);
        assert!(s.cancel_click);
        assert_eq!(s.scale, None);
        // Fingers twice as far apart: twice as close.
        let s = g.step(&[A, B + Vec2::new(100.0, 0.0)], None, 1.0);
        assert!(!s.cancel_click);
        assert_eq!(s.scale, Some(0.5));
        assert_eq!(s.pan, Vec2::new(50.0, 0.0));
        // Back to one finger: no new press until every finger is up.
        let s = g.step(&[A], None, 0.5);
        assert!(!s.press && s.pointer.is_none());
        let s = g.step(&[], Some(A), 0.5);
        assert!(s.release && !s.press);
        // A fresh tap works again.
        let s = g.step(&[], Some(B), 1.0);
        assert!(s.press && s.release);
    }

    #[test]
    fn pinching_stays_within_the_zoom_limits() {
        assert_eq!(pinch_scale(1.0, 100.0, 50.0), 2.0);
        assert_eq!(pinch_scale(1.0, 100.0, 10.0), MAX_SCALE);
        assert_eq!(pinch_scale(1.0, 100.0, 1000.0), MIN_SCALE);
        assert_eq!(pinch_scale(1.3, 0.0, 10.0), 1.3);
    }
}
