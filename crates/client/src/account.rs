//! Accounts in the client (design M8). The button "Inloggen" at the top
//! right opens a small form: log in with a name and password, or make a new
//! account. Without one you keep playing as a guest.
//!
//! The form talks to the server's account endpoints over HTTP
//! ([`pixelplein_protocol::auth`]). On success the token is saved (in the
//! browser) and the connection starts again, so the next hello carries it.

use std::sync::{Arc, Mutex};

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::auth::{
    AuthError, AuthErrorCode, Credentials, LOGIN_PATH, LOGOUT_PATH, LoggedIn, Logout,
    MAX_NAME_CHARS, MAX_PASSWORD_CHARS, REGISTER_PATH, valid_name, valid_password,
};

use crate::net::{NetConfig, Reconnect, Session};
use crate::palette;
use crate::room::{self, KeyboardTaken, StatusLine};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};

/// Which field of the form gets the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Field {
    #[default]
    Name,
    Password,
}

/// The login form.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountForm {
    pub open: bool,
    pub name: String,
    pub password: String,
    pub focus: Field,
    /// Waiting for the server.
    pub busy: bool,
    /// A line under the fields: what went wrong, or a hint.
    pub message: String,
}

/// What a key press in the form asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKey {
    Submit,
    Close,
    Typed,
}

impl AccountForm {
    /// Applies one key press to the focused field.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> FormKey {
        let (field, max) = match self.focus {
            Field::Name => (&mut self.name, MAX_NAME_CHARS),
            Field::Password => (&mut self.password, MAX_PASSWORD_CHARS),
        };
        match key {
            Key::Enter => return FormKey::Submit,
            Key::Escape => return FormKey::Close,
            Key::Tab => {
                self.focus = match self.focus {
                    Field::Name => Field::Password,
                    Field::Password => Field::Name,
                };
            }
            Key::Backspace => {
                field.pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                for c in typed.chars() {
                    if !c.is_control() && field.chars().count() < max {
                        field.push(c);
                    }
                }
            }
        }
        FormKey::Typed
    }

    /// Checks the fields before asking the server; the reason if wrong.
    pub fn check(&self) -> Result<Credentials, String> {
        if !valid_name(&self.name) {
            return Err(AuthError::new(AuthErrorCode::BadName).message);
        }
        if !valid_password(&self.password) {
            return Err(AuthError::new(AuthErrorCode::BadPassword).message);
        }
        Ok(Credentials {
            name: self.name.clone(),
            password: self.password.clone(),
        })
    }
}

/// The HTTP address of the server behind a WebSocket address:
/// `ws://host:8080/ws` gives `http://host:8080`.
pub fn http_base(ws_url: &str) -> Option<String> {
    let (scheme, rest) = ws_url.split_once("://")?;
    let scheme = match scheme {
        "ws" => "http",
        "wss" => "https",
        _ => return None,
    };
    let host = rest.split('/').next().filter(|h| !h.is_empty())?;
    Some(format!("{scheme}://{host}"))
}

/// An answer from the account endpoints, handed from the HTTP callback to
/// the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthOutcome {
    LoggedIn { session: LoggedIn, new: bool },
    Refused(String),
}

/// Where HTTP answers wait for the next frame.
#[derive(Resource, Clone, Default)]
pub struct AuthInbox(pub Arc<Mutex<Vec<AuthOutcome>>>);

impl AuthInbox {
    fn push(&self, outcome: AuthOutcome) {
        if let Ok(mut list) = self.0.lock() {
            list.push(outcome);
        }
    }

    fn take(&self) -> Vec<AuthOutcome> {
        self.0
            .lock()
            .map(|mut list| std::mem::take(&mut *list))
            .unwrap_or_default()
    }
}

/// Turns an HTTP answer into an outcome.
pub fn outcome(status: u16, body: &[u8], new: bool) -> AuthOutcome {
    if status == 200
        && let Ok(session) = serde_json::from_slice::<LoggedIn>(body)
    {
        return AuthOutcome::LoggedIn { session, new };
    }
    match serde_json::from_slice::<AuthError>(body) {
        Ok(err) => AuthOutcome::Refused(err.message),
        Err(_) => AuthOutcome::Refused(format!("De server antwoordde {status}.")),
    }
}

fn post(url: String, body: Vec<u8>, inbox: AuthInbox, new: bool) {
    let mut request = ehttp::Request::post(url, body);
    // `post` says plain text; the server wants JSON.
    request.headers = ehttp::Headers::new(&[
        ("Accept", "application/json"),
        ("Content-Type", "application/json"),
    ]);
    ehttp::fetch(request, move |result| {
        let outcome = match result {
            Ok(response) => outcome(response.status, &response.bytes, new),
            Err(err) => AuthOutcome::Refused(format!("Geen verbinding met de server ({err}).")),
        };
        inbox.push(outcome);
    });
}

/// What a button of the form does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountButton {
    Toggle,
    Focus(Field),
    LogIn,
    Register,
    LogOut,
    Close,
}

#[derive(Component)]
struct FormPanel;

#[derive(Component)]
struct GuestPart;

#[derive(Component)]
struct MemberPart;

#[derive(Component)]
struct FieldText(Field);

#[derive(Component)]
struct FormMessage;

#[derive(Component)]
struct MemberText;

#[derive(Component)]
struct ToggleText;

/// The login form and its button. Online only.
pub struct AccountPlugin;

impl Plugin for AccountPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.init_resource::<AccountForm>()
            .init_resource::<AuthInbox>()
            .add_systems(Startup, spawn_form)
            .add_systems(
                Update,
                (press_buttons, type_in_form, receive_answers)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_form, colour_buttons).in_set(room::RoomSystems::Views),
            );
    }
}

const BUTTON: Color = Color::srgb(0.27, 0.33, 0.45);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.43, 0.57);
const BUTTON_ACTIVE: Color = Color::srgb(0.96, 0.55, 0.22);
const FIELD: Color = Color::srgb(0.20, 0.25, 0.35);

fn button(label: &str, action: AccountButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(30.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(BUTTON),
        children![(
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(palette::PANEL_TEXT),
        )],
    )
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn spawn_form(mut commands: Commands) {
    // The button, left of the plek switch in the top right corner.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            right: Val::Px(172.0),
            ..default()
        })
        .with_children(|corner| {
            corner
                .spawn(button("", AccountButton::Toggle, 110.0))
                .with_children(|b| {
                    b.spawn((ToggleText, text("Inloggen", 14.0, palette::PANEL_TEXT)));
                });
        });

    // The form, in the middle of the screen.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(90.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                FormPanel,
                Solid,
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    width: Val::Px(320.0),
                    border_radius: BorderRadius::all(Val::Px(14.0)),
                    ..default()
                },
                BackgroundColor(palette::PANEL),
            ))
            .with_children(|panel| {
                panel.spawn(text("Je account", 16.0, palette::PANEL_TEXT));
                panel
                    .spawn((
                        GuestPart,
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            ..default()
                        },
                    ))
                    .with_children(|guest| {
                        for (label, field) in
                            [("Naam", Field::Name), ("Wachtwoord", Field::Password)]
                        {
                            guest.spawn(text(label, 13.0, palette::PANEL_HINT));
                            guest
                                .spawn((
                                    ClickButton,
                                    AccountButton::Focus(field),
                                    Node {
                                        height: Val::Px(30.0),
                                        padding: UiRect::horizontal(Val::Px(10.0)),
                                        align_items: AlignItems::Center,
                                        border_radius: BorderRadius::all(Val::Px(8.0)),
                                        ..default()
                                    },
                                    BackgroundColor(FIELD),
                                ))
                                .with_children(|f| {
                                    f.spawn((
                                        FieldText(field),
                                        text("", 15.0, palette::PANEL_TEXT),
                                    ));
                                });
                        }
                        guest
                            .spawn(Node {
                                column_gap: Val::Px(8.0),
                                margin: UiRect::top(Val::Px(4.0)),
                                ..default()
                            })
                            .with_children(|buttons| {
                                buttons.spawn(button("Inloggen", AccountButton::LogIn, 92.0));
                                buttons.spawn(button(
                                    "Nieuw account",
                                    AccountButton::Register,
                                    124.0,
                                ));
                                buttons.spawn(button("Sluit", AccountButton::Close, 56.0));
                            });
                    });
                panel
                    .spawn((
                        MemberPart,
                        Node {
                            display: Display::None,
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            ..default()
                        },
                    ))
                    .with_children(|member| {
                        member.spawn((MemberText, text("", 14.0, palette::PANEL_TEXT)));
                        member
                            .spawn(Node {
                                column_gap: Val::Px(8.0),
                                ..default()
                            })
                            .with_children(|buttons| {
                                buttons.spawn(button("Uitloggen", AccountButton::LogOut, 100.0));
                                buttons.spawn(button("Sluit", AccountButton::Close, 56.0));
                            });
                    });
                panel.spawn((
                    FormMessage,
                    text("", 13.0, palette::PANEL_HINT),
                    Node {
                        max_width: Val::Px(288.0),
                        ..default()
                    },
                ));
            });
        });
}

/// Sends the form to `path`; `new` for a new account.
fn submit(form: &mut AccountForm, config: &NetConfig, inbox: &AuthInbox, path: &str, new: bool) {
    if form.busy {
        return;
    }
    let credentials = match form.check() {
        Ok(credentials) => credentials,
        Err(reason) => {
            form.message = reason;
            return;
        }
    };
    let (Some(base), Ok(body)) = (http_base(&config.url), serde_json::to_vec(&credentials)) else {
        form.message = "Dit spel heeft geen serveradres.".to_owned();
        return;
    };
    form.busy = true;
    form.message = "Even geduld...".to_owned();
    post(format!("{base}{path}"), body, inbox.clone(), new);
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&AccountButton>,
    mut form: ResMut<AccountForm>,
    config: Option<ResMut<NetConfig>>,
    session: Option<Res<Session>>,
    inbox: Res<AuthInbox>,
    mut reconnect: MessageWriter<Reconnect>,
    mut status: ResMut<StatusLine>,
) {
    let Some(mut config) = config else {
        clicked.clear();
        return;
    };
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        match action {
            AccountButton::Toggle => {
                form.open = !form.open;
                form.message.clear();
                form.password.clear();
                if form.name.is_empty()
                    && let Some(user) = session.as_ref().and_then(|s| s.user.as_ref())
                    && user.guest
                {
                    form.name = user.name.clone();
                }
            }
            AccountButton::Focus(field) => form.focus = *field,
            AccountButton::LogIn => submit(&mut form, &config, &inbox, LOGIN_PATH, false),
            AccountButton::Register => submit(&mut form, &config, &inbox, REGISTER_PATH, true),
            AccountButton::Close => form.open = false,
            AccountButton::LogOut => {
                if let (Some(token), Some(base)) = (config.token.take(), http_base(&config.url))
                    && let Ok(body) = serde_json::to_vec(&Logout { token })
                {
                    // Nobody waits for the answer: the token is gone here.
                    post(
                        format!("{base}{LOGOUT_PATH}"),
                        body,
                        AuthInbox::default(),
                        false,
                    );
                }
                crate::storage::save_token(None);
                form.open = false;
                status.0 = "Uitgelogd. Je speelt nu als gast.".to_owned();
                reconnect.write(Reconnect);
            }
        }
    }
}

fn type_in_form(
    mut keys: MessageReader<KeyboardInput>,
    mut form: ResMut<AccountForm>,
    mut taken: ResMut<KeyboardTaken>,
    config: Option<Res<NetConfig>>,
    session: Option<Res<Session>>,
    inbox: Res<AuthInbox>,
) {
    let guest = session
        .as_ref()
        .and_then(|s| s.user.as_ref())
        .is_none_or(|u| u.guest);
    let typing = form.open && guest;
    if taken.account != typing {
        taken.account = typing;
    }
    if !typing {
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match form.key(&key.logical_key, key.text.as_deref()) {
            FormKey::Submit => {
                if let Some(config) = config.as_ref() {
                    submit(&mut form, config, &inbox, LOGIN_PATH, false);
                }
            }
            FormKey::Close => form.open = false,
            FormKey::Typed => {}
        }
    }
}

fn receive_answers(
    inbox: Res<AuthInbox>,
    mut form: ResMut<AccountForm>,
    config: Option<ResMut<NetConfig>>,
    session: Option<ResMut<Session>>,
    mut reconnect: MessageWriter<Reconnect>,
) {
    let (Some(mut config), Some(mut session)) = (config, session) else {
        return;
    };
    for answer in inbox.take() {
        form.busy = false;
        match answer {
            AuthOutcome::LoggedIn {
                session: login,
                new,
            } => {
                crate::storage::save_token(Some(&login.token));
                config.token = Some(login.token);
                session.bring_look = new;
                form.open = false;
                form.password.clear();
                form.message.clear();
                reconnect.write(Reconnect);
            }
            AuthOutcome::Refused(reason) => {
                form.message = reason;
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_form(
    form: Res<AccountForm>,
    session: Option<Res<Session>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<FormPanel>>,
        Query<&mut Node, With<GuestPart>>,
        Query<&mut Node, With<MemberPart>>,
    )>,
    mut texts: ParamSet<(
        Query<(&mut Text, &FieldText)>,
        Query<&mut Text, With<FormMessage>>,
        Query<&mut Text, With<MemberText>>,
        Query<&mut Text, With<ToggleText>>,
    )>,
) {
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    if !form.is_changed() && !session_changed {
        return;
    }
    let user = session.as_ref().and_then(|s| s.user.clone());
    let member = user.as_ref().is_some_and(|u| !u.guest);
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = show(form.open);
    }
    for mut node in &mut nodes.p1() {
        node.display = show(!member);
    }
    for mut node in &mut nodes.p2() {
        node.display = show(member);
    }
    for (mut text, field) in &mut texts.p0() {
        let cursor = if form.focus == field.0 { "|" } else { "" };
        text.0 = match field.0 {
            Field::Name => format!("{}{cursor}", form.name),
            Field::Password => format!("{}{cursor}", "*".repeat(form.password.chars().count())),
        };
    }
    for mut text in &mut texts.p1() {
        text.0 = if form.message.is_empty() && !member {
            "Nog geen account? Kies een naam en wachtwoord en klik op Nieuw account.".to_owned()
        } else {
            form.message.clone()
        };
    }
    if let Some(user) = &user {
        for mut text in &mut texts.p2() {
            text.0 = format!("Je bent ingelogd als {}.", user.name);
        }
    }
    for mut text in &mut texts.p3() {
        text.0 = if member { "Account" } else { "Inloggen" }.to_owned();
    }
}

fn colour_buttons(
    pointer: Res<PointerOnUi>,
    form: Res<AccountForm>,
    mut buttons: Query<(Entity, &AccountButton, &mut BackgroundColor)>,
) {
    for (entity, action, mut background) in &mut buttons {
        let colour = match action {
            AccountButton::Focus(field) if *field == form.focus => palette::darker(FIELD, 0.3),
            AccountButton::Focus(_) => FIELD,
            _ if pointer.pressed == Some(entity) => BUTTON_ACTIVE,
            _ if pointer.button == Some(entity) => BUTTON_HOVER,
            AccountButton::Toggle if form.open => BUTTON_ACTIVE,
            _ => BUTTON,
        };
        if background.0 != colour {
            background.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_fills_the_focused_field() {
        let mut form = AccountForm::default();
        for c in ["M", "i", "r", "a"] {
            form.key(&Key::Character(c.into()), Some(c));
        }
        assert_eq!(form.key(&Key::Tab, None), FormKey::Typed);
        for c in "geheimpje".chars() {
            let s = c.to_string();
            form.key(&Key::Character(s.as_str().into()), Some(&s));
        }
        form.key(&Key::Backspace, None);
        assert_eq!(form.name, "Mira");
        assert_eq!(form.password, "geheimpj");
        assert_eq!(form.key(&Key::Enter, None), FormKey::Submit);
        assert_eq!(form.key(&Key::Escape, None), FormKey::Close);
        assert!(form.check().is_ok());
        form.name = "a b".to_owned();
        assert!(form.check().is_err());
    }

    #[test]
    fn names_stop_at_the_limit() {
        let mut form = AccountForm::default();
        for _ in 0..30 {
            form.key(&Key::Character("x".into()), Some("x"));
        }
        assert_eq!(form.name.len(), MAX_NAME_CHARS);
    }

    #[test]
    fn http_address_follows_the_websocket() {
        assert_eq!(
            http_base("ws://127.0.0.1:8080/ws").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(
            http_base("wss://pixelplein.nl/ws").as_deref(),
            Some("https://pixelplein.nl")
        );
        assert_eq!(http_base("http://x/ws"), None);
        assert_eq!(http_base("ws:///ws"), None);
    }

    #[test]
    fn answers_become_outcomes() {
        let ok = br#"{"token":"abc","expires_at":5,"user":{"id":1,"name":"Mira","guest":false}}"#;
        assert!(matches!(
            outcome(200, ok, true),
            AuthOutcome::LoggedIn { new: true, .. }
        ));
        let refused = br#"{"code":"wrong_password","message":"Naam of wachtwoord klopt niet."}"#;
        assert_eq!(
            outcome(401, refused, false),
            AuthOutcome::Refused("Naam of wachtwoord klopt niet.".to_owned())
        );
        assert!(matches!(outcome(502, b"", false), AuthOutcome::Refused(m) if m.contains("502")));
    }
}
