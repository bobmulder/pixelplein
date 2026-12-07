//! Remembers the player's look between visits: in the browser in
//! `localStorage`, natively not at all (yet).

use pixelplein_protocol::Appearance;

/// Key under which the look is stored in the browser.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const LOOK_KEY: &str = "pixelplein.uiterlijk";

/// The saved look, if there is a valid one.
pub fn load_look() -> Option<Appearance> {
    let text = read(LOOK_KEY)?;
    serde_json::from_str::<Appearance>(&text)
        .ok()
        .filter(Appearance::is_valid)
}

/// Saves `look` for next time. Failing to save is not worth an error.
pub fn save_look(look: &Appearance) {
    if let Ok(text) = serde_json::to_string(look) {
        write(LOOK_KEY, &text);
    }
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_arch = "wasm32")]
fn read(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

#[cfg(target_arch = "wasm32")]
fn write(key: &str, value: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(key, value);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read(_key: &str) -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn write(_key: &str, _value: &str) {}
