//! Remembers the player's look, session token and sound choice between visits: in the
//! browser in `localStorage`, natively not at all (yet).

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

/// Key under which the session token is stored in the browser.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const TOKEN_KEY: &str = "pixelplein.sessie";

/// The saved session token of an account, if any.
pub fn load_token() -> Option<String> {
    read(TOKEN_KEY).filter(|t| !t.is_empty())
}

/// Saves the session token, or forgets it with `None`.
pub fn save_token(token: Option<&str>) {
    match token {
        Some(token) => write(TOKEN_KEY, token),
        None => remove(TOKEN_KEY),
    }
}

#[cfg(target_arch = "wasm32")]
fn remove(key: &str) {
    if let Some(storage) = storage() {
        let _ = storage.remove_item(key);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn remove(_key: &str) {}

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

/// Key under which the choice for sound on or off is stored.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const SOUND_KEY: &str = "pixelplein.geluid";

/// Whether sound is on; on unless the player turned it off.
pub fn load_sound_on() -> bool {
    read(SOUND_KEY).as_deref() != Some("uit")
}

/// Remembers whether sound is on.
pub fn save_sound_on(on: bool) {
    write(SOUND_KEY, if on { "aan" } else { "uit" });
}

/// Key under which the choice for round or square corners is stored.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const CORNERS_KEY: &str = "pixelplein.hoeken";

/// Whether the UI has round corners; square (option B) unless the player chose round.
pub fn load_round_corners() -> bool {
    read(CORNERS_KEY).as_deref() == Some("rond")
}

/// Remembers the choice for round or square corners.
pub fn save_round_corners(round: bool) {
    write(CORNERS_KEY, if round { "rond" } else { "hoekig" });
}

/// Key under which the newest update seen in "Wat is nieuw" is stored.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const NIEUWS_KEY: &str = "pixelplein.nieuws";

/// The number of the newest update the player saw in "Wat is nieuw"; 0 if never opened.
pub fn load_nieuws_gezien() -> u32 {
    read(NIEUWS_KEY).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Remembers the newest update the player saw in "Wat is nieuw".
pub fn save_nieuws_gezien(nummer: u32) {
    write(NIEUWS_KEY, &nummer.to_string());
}
