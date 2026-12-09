//! The on-screen keyboard of a phone or tablet, in the browser.
//!
//! A canvas cannot open a phone's keyboard; only a text field can. The page
//! (`web/index.html`) therefore has an invisible `<input id="toetsenbord">`
//! that lies over the chat bar on a touch screen, so a tap on the bar
//! opens the keyboard. When a form with text fields is open (login,
//! Plattegrond, Buren), a tap anywhere opens it too.
//!
//! While such a form is open the field covers the whole screen (on a touch
//! screen), so every tap lands on the field itself and the phone opens its
//! keyboard on its own: a field that only gets the focus from code is not
//! enough on every phone. The page passes those taps on, and this plugin
//! hands them to the game as touches ([`tap_messages`]).
//!
//! Each frame this plugin reads what is in that field and turns the
//! changes into ordinary [`KeyboardInput`] messages: added text, Backspace
//! and Enter. The chat bar and the forms then work as with a real
//! keyboard and need no changes of their own.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKeyCode};
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;

/// What changed in the text field since the last frame: first press
/// Backspace `erase` times, then type `text`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FieldChange {
    pub erase: usize,
    pub text: String,
}

/// The change from `old` to `new`, as keys: everything after the part
/// they share is erased and typed again. That also covers a phone's
/// autocorrect, which swaps a whole word at once.
pub fn field_change(old: &str, new: &str) -> FieldChange {
    let shared = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    FieldChange {
        erase: old.chars().count() - shared,
        text: new.chars().skip(shared).collect(),
    }
}

/// The key messages for `change`, followed by the special `keys` (`enter`
/// or `backspace`) the page caught, for `window`.
pub fn key_messages(change: &FieldChange, keys: &[String], window: Entity) -> Vec<KeyboardInput> {
    let message = |key_code, logical_key, text: Option<&str>| KeyboardInput {
        key_code,
        logical_key,
        state: ButtonState::Pressed,
        text: text.map(Into::into),
        repeat: false,
        window,
    };
    let mut out = Vec::new();
    for _ in 0..change.erase {
        out.push(message(KeyCode::Backspace, Key::Backspace, None));
    }
    for c in change.text.chars() {
        let s = c.to_string();
        out.push(message(
            KeyCode::Unidentified(NativeKeyCode::Unidentified),
            Key::Character(s.as_str().into()),
            Some(&s),
        ));
    }
    for key in keys {
        match key.as_str() {
            "enter" => out.push(message(KeyCode::Enter, Key::Enter, None)),
            "backspace" => out.push(message(KeyCode::Backspace, Key::Backspace, None)),
            _ => {}
        }
    }
    out
}

/// Taps the page caught on its text field, at `taps` (logical pixels
/// from the top left), as touches that start and end in one frame: the
/// game sees them as quick taps ([`crate::touch`]). Ids count up from
/// `next_id`.
pub fn tap_messages(taps: &[Vec2], window: Entity, next_id: &mut u64) -> Vec<TouchInput> {
    let mut out = Vec::new();
    for &position in taps {
        let id = *next_id;
        *next_id += 1;
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            out.push(TouchInput {
                phase,
                position,
                window,
                force: None,
                id,
            });
        }
    }
    out
}

/// Ids of passed-on taps start here, far from the browser's own.
pub const FIRST_TAP_ID: u64 = 1 << 40;

/// The bridge to the page's text field. Does nothing outside the browser.
pub struct ToetsenbordPlugin;

impl Plugin for ToetsenbordPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        {
            crate::room::register(app);
            app.init_resource::<crate::mobiel::ChatBarAside>()
                .add_message::<KeyboardInput>()
                .add_message::<TouchInput>()
                .add_message::<crate::suggesties::VeldLeeg>()
                .init_resource::<web::LastValue>()
                .add_systems(PreUpdate, web::read_field.after(bevy::input::InputSystems));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = app;
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;
    use js_sys::{Array, Function, Object, Reflect};
    use web_sys::wasm_bindgen::{JsCast, JsValue};

    use super::{field_change, key_messages};
    use crate::room::KeyboardTaken;

    /// What the field held last frame, whether a form wanted the keyboard
    /// and whether the chat bar was there.
    #[derive(Resource, Default)]
    pub struct LastValue {
        value: String,
        wanted: Option<bool>,
        bar: Option<bool>,
        spot: Option<[i32; 4]>,
        next_tap: u64,
    }

    /// `window.pixelplein`, set up by the page.
    fn bridge() -> Option<Object> {
        let window = web_sys::window()?;
        Reflect::get(&window, &JsValue::from_str("pixelplein"))
            .ok()?
            .dyn_into()
            .ok()
    }

    fn call(bridge: &Object, name: &str, arg: Option<&JsValue>) -> Option<JsValue> {
        let f: Function = Reflect::get(bridge, &JsValue::from_str(name))
            .ok()?
            .dyn_into()
            .ok()?;
        match arg {
            Some(arg) => f.call1(bridge, arg).ok(),
            None => f.call0(bridge).ok(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn read_field(
        mut last: ResMut<LastValue>,
        taken: Res<KeyboardTaken>,
        aside: Res<crate::mobiel::ChatBarAside>,
        windows: Query<(Entity, &Window), With<PrimaryWindow>>,
        chat_bars: Query<
            (&bevy::ui::ComputedNode, &bevy::ui::UiGlobalTransform),
            With<crate::mobiel::ChatBar>,
        >,
        mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
        mut touches: MessageWriter<bevy::input::touch::TouchInput>,
        mut leeg: MessageReader<crate::suggesties::VeldLeeg>,
    ) {
        let Some(bridge) = bridge() else {
            return;
        };
        // Een gebaar uit de suggesties is getikt: de balk is leeg, het
        // veld dus ook.
        if leeg.read().count() > 0 {
            call(&bridge, "leeg", None);
            last.value.clear();
        }
        // A form with text fields is open: the next tap opens the keyboard.
        // Closed: the keyboard goes away.
        let wanted = taken.any();
        if last.wanted != Some(wanted) {
            last.wanted = Some(wanted);
            call(&bridge, "wilToetsen", Some(&JsValue::from_bool(wanted)));
        }
        // A panel lies over the chat bar: so taps there reach the panel,
        // the text field over the bar steps aside too.
        let bar = !aside.0;
        if last.bar != Some(bar) {
            last.bar = Some(bar);
            call(&bridge, "balk", Some(&JsValue::from_bool(bar)));
        }
        // The field lies exactly over the chat bar, wherever that went.
        if let (Ok((_, window)), Ok((node, at))) = (windows.single(), chat_bars.single())
            && node.size() != Vec2::ZERO
            && window.scale_factor() > 0.0
        {
            let rect = Rect::from_center_size(at.translation, node.size());
            let css = |px: f32| (px / window.scale_factor()).round() as i32;
            let spot = [
                css(rect.min.x),
                css(rect.min.y),
                css(rect.width()),
                css(rect.height()),
            ];
            if last.spot != Some(spot) {
                last.spot = Some(spot);
                let array = Array::new();
                for v in spot {
                    array.push(&JsValue::from(v));
                }
                call(&bridge, "plaats", Some(&array.into()));
            }
        }
        // Taps on the field while it covers the screen: pass them on.
        let taps: Vec<Vec2> = call(&bridge, "neemTikken", None)
            .and_then(|v| v.dyn_into::<Array>().ok())
            .map(|a| {
                a.iter()
                    .filter_map(|t| {
                        let t = t.dyn_into::<Array>().ok()?;
                        Some(Vec2::new(
                            t.get(0).as_f64()? as f32,
                            t.get(1).as_f64()? as f32,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !taps.is_empty()
            && let Ok((window, _)) = windows.single()
        {
            if last.next_tap == 0 {
                last.next_tap = super::FIRST_TAP_ID;
            }
            touches.write_batch(super::tap_messages(&taps, window, &mut last.next_tap));
            // The tap may pick another field in the form: start the page's
            // field over, so it holds only what is typed from now on.
            call(&bridge, "leeg", None);
            last.value.clear();
        }
        let value = call(&bridge, "waarde", None)
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        let special: Vec<String> = call(&bridge, "neemToetsen", None)
            .and_then(|v| v.dyn_into::<Array>().ok())
            .map(|a| a.iter().filter_map(|k| k.as_string()).collect())
            .unwrap_or_default();
        if value == last.value && special.is_empty() {
            return;
        }
        let Ok((window, _)) = windows.single() else {
            return;
        };
        let change = field_change(&last.value, &value);
        last.value = value;
        let sent_enter = special.iter().any(|k| k == "enter");
        keys.write_batch(key_messages(&change, &special, window));
        if sent_enter {
            // The line went out: start the field over.
            call(&bridge, "leeg", None);
            last.value.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passed_on_tap_starts_and_ends_at_once() {
        let mut id = FIRST_TAP_ID;
        let taps = [Vec2::new(10.0, 20.0), Vec2::new(30.0, 40.0)];
        let out = tap_messages(&taps, Entity::PLACEHOLDER, &mut id);
        assert_eq!(out.len(), 4);
        assert_eq!(out[0].phase, TouchPhase::Started);
        assert_eq!(out[1].phase, TouchPhase::Ended);
        assert_eq!((out[0].id, out[1].id), (FIRST_TAP_ID, FIRST_TAP_ID));
        assert_eq!(out[2].id, FIRST_TAP_ID + 1);
        assert_eq!(out[3].position, Vec2::new(30.0, 40.0));
        assert_eq!(id, FIRST_TAP_ID + 2);
    }

    #[test]
    fn typing_and_erasing_become_keys() {
        assert_eq!(
            field_change("", "hoi"),
            FieldChange {
                erase: 0,
                text: "hoi".into()
            }
        );
        assert_eq!(
            field_change("hoi", "ho"),
            FieldChange {
                erase: 1,
                text: String::new()
            }
        );
        // Autocorrect swaps a word.
        assert_eq!(
            field_change("ik ben mo3 ", "ik ben moe "),
            FieldChange {
                erase: 2,
                text: "e ".into()
            }
        );
        assert_eq!(field_change("één", "één"), FieldChange::default());
        assert_eq!(
            field_change("café", "caf"),
            FieldChange {
                erase: 1,
                text: String::new()
            }
        );
    }

    #[test]
    fn the_keys_reach_the_chat_bar_as_with_a_real_keyboard() {
        let window = Entity::PLACEHOLDER;
        let change = field_change("", "Hoi!");
        let mut line = String::new();
        let mut sent = None;
        let keys = key_messages(&change, &["backspace".into(), "enter".into()], window);
        assert_eq!(keys.len(), 6);
        for key in &keys {
            if let Some(out) =
                crate::chat::apply_key(&mut line, &key.logical_key, key.text.as_deref())
            {
                sent = Some(out);
            }
        }
        assert_eq!(sent.as_deref(), Some("Hoi"));
        assert!(line.is_empty());
    }
}
