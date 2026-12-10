//! Pixelplein game client.
//!
//! The client draws a plek in 2:1 isometry. Online (the default) it joins
//! the Plein on a Pixelplein server: you see the others walk and talk, and
//! click to walk and type to talk yourself. Offline (`--offline`, or
//! `?offline` in the browser) a local [`pixelplein_world::Room`] stands in
//! for the server (design 3.7).
//!
//! | Plugin | Task |
//! |---|---|
//! | [`render::IsoRenderPlugin`] | Floor, walls, door and hover marker as meshes. |
//! | [`avatar::AvatarPlugin`] | Avatars with name labels, gliding from tile to tile. |
//! | [`camera::CameraPlugin`] | Drag to pan, scroll to zoom. |
//! | [`input::InputPlugin`] | Cursor to tile, clicks on tiles. |
//! | [`touch::TouchPlugin`] | Tap, drag and pinch on a touch screen. |
//! | [`toetsenbord::ToetsenbordPlugin`] | The on-screen keyboard of a phone (browser only). |
//! | [`chat::ChatPlugin`] | Chat bar and balloons. |
//! | [`mobiel::MobielPlugin`] | The layout on a phone: nothing on top of each other. |
//! | [`uikit::UiKitPlugin`] | The UI kit: looks of panels, buttons and tiles, fonts, icons, tooltips, toasts. |
//! | [`hud::HudPlugin`] | Status line: connection, plek, who is there. |
//! | [`editor::EditorPlugin`] | The look editor and gesture buttons. |
//! | [`spul::SpulPlugin`] | Spul, drawn from boxes and blobs in code. |
//! | [`build::BuildPlugin`] | The rugzak: place, turn, move and pick up spul. |
//! | [`geluid::GeluidPlugin`] | Sound effects made in code, and the button to turn them off. |
//! | [`account::AccountPlugin`] | Log in or make an account (online only). |
//! | [`plekken::PlekkenPlugin`] | The Plattegrond and the settings of your own plek (online only). |
//! | [`tekenen::TekenenPlugin`] | Draw the floor plan of your own plek (online only). |
//! | [`markt::MarktPlugin`] | The Markt: buy spul with Knopen (online only). |
//! | [`buren::BurenPlugin`] | Buren, following them and private messages (online only). |
//! | [`ruil::RuilPlugin`] | Ruilen spul with a Buur in the same plek (online only). |
//! | [`kleurvlak::KleurvlakPlugin`] | The minigame Kleurvlak: coloured tiles and scoreboard (online only). |
//! | [`stoelendans::StoelendansPlugin`] | Stoelendans: bord met ronde, aftelling en uitslag (online only). |
//! | [`quiz::QuizPlugin`] | De Quiz: gekleurde vakken en een bord met de vraag (online only). |
//! | [`zwembad::ZwembadPlugin`] | Buitenbad De Plons: the springplank, jumps and cijfers (online only). |
//! | [`kaartje::KaartjePlugin`] | Click an avatar: its visitekaartje with what you can do (online only). |
//! | [`whiteboard::WhiteboardPlugin`] | Draw on a whiteboard together (online only). |
//! | [`moderatie::ModeratiePlugin`] | People in the plek: report, mute, send away, ban; reports for beheerders (online only). |
//! | [`huisdieren::HuisdierenPlugin`] | Huisdieren: kopen, meenemen, aaien, voeren en commando's (online only). |
//! | [`net::NetPlugin`] | The connection to the server, with reconnecting. |
//! | [`offline::OfflinePlugin`] | The local room: route on click, tick every 500 ms. |

use bevy::prelude::*;

pub mod account;
pub mod avatar;
pub mod bekervenster;
pub mod bekleding;
pub mod blok;
pub mod botvenster;
pub mod build;
pub mod buren;
pub mod camera;
pub mod chat;
pub mod dier;
pub mod dieren;
pub mod editor;
pub mod figuur;
pub mod flagvenster;
pub mod gastenboek;
pub mod geluid;
pub mod hud;
pub mod huisdieren;
pub mod icoon;
pub mod input;
pub mod iso;
pub mod kaartje;
pub mod keuzes;
pub mod kleding;
pub mod kleurvlak;
pub mod markt;
pub mod melding;
pub mod mobiel;
pub mod moderatie;
pub mod net;
pub mod nieuws;
pub mod offline;
pub mod palette;
pub mod plekken;
pub mod portret;
pub mod quiz;
pub mod render;
pub mod room;
pub mod ruil;
pub mod scrollen;
pub mod shape;
pub mod slepen;
pub mod spaarpad;
pub mod spul;
pub mod spul_ds;
pub mod stoelendans;
pub mod storage;
pub mod suggesties;
pub mod tekenen;
pub mod toetsenbord;
pub mod touch;
pub mod ui_hit;
pub mod uikit;
pub mod verdiensten;
pub mod whiteboard;
pub mod zwembad;

use net::NetConfig;
use pixelplein_protocol::Appearance;

pub use palette::BACKGROUND;

/// Title of the native window.
pub const WINDOW_TITLE: &str = "Pixelplein";

/// Server the native client connects to when no `--server` is given.
pub const DEFAULT_SERVER: &str = "ws://127.0.0.1:8080/ws";

/// Online with a server, or offline with a local room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Offline,
    Online(NetConfig),
}

impl Mode {
    /// From command-line arguments: `--offline`, `--server <ws-url>`.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut args = args.into_iter();
        let mut url = DEFAULT_SERVER.to_owned();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--offline" => return Self::Offline,
                "--server" => url = args.next().unwrap_or(url),
                other => warn!("onbekende optie {other}"),
            }
        }
        Self::online(url)
    }

    /// From the query string of a page address, such as
    /// `?server=ws://example.org/ws` or `?offline`. `default_url` is used
    /// when there is no `server`.
    pub fn from_query(query: &str, default_url: &str) -> Self {
        let mut url = default_url.to_owned();
        for pair in query.trim_start_matches('?').split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            match key {
                "offline" => return Self::Offline,
                "server" => url = value.to_owned(),
                _ => {}
            }
        }
        Self::online(url)
    }

    /// Online at `url`, logged in if the browser kept a session token.
    fn online(url: String) -> Self {
        Self::Online(NetConfig {
            url,
            token: storage::load_token(),
        })
    }

    /// In the browser: from the page's address. The server is the one
    /// that served the page, at `/ws`.
    #[cfg(target_arch = "wasm32")]
    pub fn from_page() -> Self {
        let Some(location) = web_sys::window().map(|w| w.location()) else {
            return Self::Offline;
        };
        let secure = location.protocol().is_ok_and(|p| p == "https:");
        let host = location.host().unwrap_or_default();
        let scheme = if secure { "wss" } else { "ws" };
        let default_url = format!("{scheme}://{host}/ws");
        Self::from_query(&location.search().unwrap_or_default(), &default_url)
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn random_below(n: u32) -> u32 {
    (js_sys::Math::random() * f64::from(n)) as u32 % n
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn random_below(n: u32) -> u32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    nanos % n
}

/// Everything that makes up the game, without window or renderer set-up,
/// so tests can run it headless next to their own plugins.
pub struct PixelpleinPlugin {
    pub mode: Mode,
}

impl Plugin for PixelpleinPlugin {
    fn build(&self, app: &mut App) {
        let look = storage::load_look()
            .unwrap_or_else(|| Appearance::from_seed(u64::from(random_below(u32::MAX))));
        app.insert_resource(ClearColor(BACKGROUND))
            .insert_resource(room::MyLook(look))
            .add_plugins(uikit::UiKitPlugin)
            .add_plugins(melding::MeldingPlugin)
            .add_plugins((
                input::InputPlugin,
                touch::TouchPlugin,
                toetsenbord::ToetsenbordPlugin,
                camera::CameraPlugin,
                render::IsoRenderPlugin,
                avatar::AvatarPlugin,
                chat::ChatPlugin,
                chat::ChatBarPlugin,
                hud::HudPlugin,
                mobiel::MobielPlugin,
                editor::EditorPlugin,
                spul::SpulPlugin,
                build::BuildPlugin,
                geluid::GeluidPlugin,
                nieuws::NieuwsPlugin,
            ));
        match &self.mode {
            Mode::Offline => {
                app.add_plugins(offline::OfflinePlugin);
            }
            Mode::Online(config) => {
                app.insert_resource(config.clone())
                    .add_plugins((
                        net::NetPlugin,
                        account::AccountPlugin,
                        plekken::PlekkenPlugin,
                        tekenen::TekenenPlugin,
                        (markt::MarktPlugin, spaarpad::SpaarpadPlugin),
                        buren::BurenPlugin,
                        ruil::RuilPlugin,
                        kleurvlak::KleurvlakPlugin,
                        stoelendans::StoelendansPlugin,
                        quiz::QuizPlugin,
                        moderatie::ModeratiePlugin,
                        kaartje::KaartjePlugin,
                        gastenboek::GastenboekPlugin,
                        zwembad::ZwembadPlugin,
                        whiteboard::WhiteboardPlugin,
                    ))
                    .add_plugins(kleding::KledingPlugin)
                    .add_plugins(huisdieren::HuisdierenPlugin)
                    .add_plugins(flagvenster::FlagVensterPlugin)
                    .add_plugins(botvenster::BotPlugin)
                    .add_plugins(bekervenster::BekerPlugin);
            }
        }
    }
}

/// Builds the full client app with window and renderer.
pub fn app(mode: Mode) -> App {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: WINDOW_TITLE.to_owned(),
            // In the browser: draw into <canvas id="pixelplein"> and follow its size.
            canvas: Some("#pixelplein".to_owned()),
            fit_canvas_to_parent: true,
            prevent_default_event_handling: true,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(PixelpleinPlugin { mode });
    #[cfg(target_arch = "wasm32")]
    app.add_systems(Last, tell_page_ready);
    app
}

/// Frames the game draws before the page hears that it is ready: by then
/// the first frame is on the canvas, so the loading screen can go.
#[cfg(target_arch = "wasm32")]
const READY_AFTER_FRAMES: u32 = 2;

/// Name of the event that tells `web/index.html` the game is running.
#[cfg(target_arch = "wasm32")]
const READY_EVENT: &str = "pixelplein-klaar";

/// Sends [`READY_EVENT`] to the page once, after [`READY_AFTER_FRAMES`]
/// frames, so it takes its loading screen away.
#[cfg(target_arch = "wasm32")]
fn tell_page_ready(mut frames: Local<u32>) {
    *frames = frames.saturating_add(1);
    if *frames != READY_AFTER_FRAMES {
        return;
    }
    if let (Some(window), Ok(event)) = (web_sys::window(), web_sys::Event::new(READY_EVENT)) {
        let _ = window.dispatch_event(&event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online(url: &str) -> Mode {
        Mode::Online(NetConfig {
            url: url.to_owned(),
            token: None,
        })
    }

    #[test]
    fn mode_from_args() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(Mode::from_args(args(&["--offline"])), Mode::Offline);
        assert_eq!(
            Mode::from_args(args(&["--server", "ws://example.org/ws"])),
            online("ws://example.org/ws")
        );
        assert_eq!(Mode::from_args(args(&[])), online(DEFAULT_SERVER));
    }

    #[test]
    fn mode_from_query() {
        let page = "ws://localhost:8080/ws";
        assert_eq!(Mode::from_query("?offline", page), Mode::Offline);
        // An old link with a name still works; there are no guest names.
        assert_eq!(Mode::from_query("?naam=Mira", page), online(page));
        assert_eq!(
            Mode::from_query("?server=ws://x/ws&naam=Jan", page),
            online("ws://x/ws")
        );
    }
}
