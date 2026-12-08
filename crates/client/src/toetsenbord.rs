//! The on-screen keyboard of a phone or tablet, in the browser.
//!
//! A canvas cannot open a phone's keyboard; only a text field can. The page
//! (`web/index.html`) therefore has an invisible `<input id="toetsenbord">`
//! that lies over the chat bar on a touch screen, so a tap on the bar
//! opens the keyboard. When a form with text fields is open (login,
//! Plattegrond, Buren), a tap anywhere opens it too.
//!
//! Each frame this plugin reads what is in that field and turns the
//! changes into ordinary [`KeyboardInput`] messages: added text, Backspace
//! and Enter. The chat bar and the forms then work as with a real
//! keyboard and need no changes of their own.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKeyCode};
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

/// The bridge to the page's text field. Does nothing outside the browser.
pub struct ToetsenbordPlugin;

impl Plugin for ToetsenbordPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        {
            crate::room::register(app);
            app.init_resource::<crate::mobiel::ChatBarAside>()
                .add_message::<KeyboardInput>()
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

    pub fn read_field(
        mut last: ResMut<LastValue>,
        taken: Res<KeyboardTaken>,
        aside: Res<crate::mobiel::ChatBarAside>,
        windows: Query<Entity, With<PrimaryWindow>>,
        mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    ) {
        let Some(bridge) = bridge() else {
            return;
        };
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
        let Ok(window) = windows.single() else {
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
