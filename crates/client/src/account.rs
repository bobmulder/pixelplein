//! Accounts in the client (design M8). Pixelplein has no guests: until you
//! are logged in, a form in the middle of the screen asks you to log in
//! with your name or e-mailadres and password, or to make a new account
//! with a name, an e-mailadres and a password.
//!
//! Logged in, the button "Account" at the top right offers logging out, a
//! new e-mailadres, a new password (the old one is asked again) and
//! deleting the account for good. An account from before e-mail was asked
//! is asked for its address right after logging in.
//!
//! The form talks to the server's account endpoints over HTTP
//! ([`pixelplein_protocol::auth`]). On success the token is saved (in the
//! browser) and the connection starts again, so the next hello carries it.

use std::sync::{Arc, Mutex};

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::auth::{
    ACCOUNT_PATH, AccountDetails, AccountQuery, AuthError, AuthErrorCode, ChangeEmail,
    ChangePassword, Credentials, DELETE_ACCOUNT_PATH, DeleteAccount, EMAIL_PATH, LOGIN_PATH,
    LOGOUT_PATH, LoggedIn, Logout, MAX_EMAIL_CHARS, MAX_NAME_CHARS, MAX_PASSWORD_CHARS, MIN_AGE,
    PASSWORD_PATH, REGISTER_PATH, Registration, normalize_email, valid_email, valid_name,
    valid_password,
};

use crate::net::{NetConfig, Reconnect, Session, log_in_first};
use crate::palette;
use crate::room::{self, KeyboardTaken, StatusLine};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Which field of the form gets the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Field {
    /// The name or e-mailadres to log in with.
    #[default]
    Login,
    /// The name of a new account.
    Name,
    /// The e-mailadres of a new account, or a new one for an account.
    Email,
    /// The password: to log in, of a new account, or the current one of an
    /// account.
    Password,
    /// A new password for an account.
    NewPassword,
}

/// What the form shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// Logged out: log in with a name or e-mailadres.
    #[default]
    LogIn,
    /// Logged out: make a new account.
    Register,
    /// Logged in: the buttons (log out, e-mail, password, delete).
    Menu,
    /// Logged in: choosing a new password.
    Password,
    /// Logged in: setting the e-mailadres.
    Email,
    /// Logged in: about to delete the account.
    Delete,
}

impl Mode {
    /// Whether this is part of the form of someone not logged in.
    pub fn logged_out(self) -> bool {
        matches!(self, Self::LogIn | Self::Register)
    }

    /// The fields, in the order Tab goes through them.
    pub fn fields(self) -> &'static [Field] {
        match self {
            Self::LogIn => &[Field::Login, Field::Password],
            Self::Register => &[Field::Name, Field::Email, Field::Password],
            Self::Menu => &[],
            Self::Password => &[Field::Password, Field::NewPassword],
            Self::Email => &[Field::Email, Field::Password],
            Self::Delete => &[Field::Password],
        }
    }
}

/// The account form.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountForm {
    pub open: bool,
    pub login: String,
    pub name: String,
    pub email: String,
    pub password: String,
    pub new_password: String,
    /// The box "Ik ben 16 jaar of ouder" of a new account is ticked.
    pub age_confirmed: bool,
    pub focus: Field,
    pub mode: Mode,
    /// Waiting for the server.
    pub busy: bool,
    /// A line under the fields: what went wrong, or a hint.
    pub message: String,
    /// What the server knows about the account, once asked.
    pub details: Option<AccountDetails>,
    /// The token the details were asked for, so they are asked once per
    /// login.
    pub details_for: Option<String>,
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
            Field::Login => (&mut self.login, MAX_EMAIL_CHARS),
            Field::Name => (&mut self.name, MAX_NAME_CHARS),
            Field::Email => (&mut self.email, MAX_EMAIL_CHARS),
            Field::Password => (&mut self.password, MAX_PASSWORD_CHARS),
            Field::NewPassword => (&mut self.new_password, MAX_PASSWORD_CHARS),
        };
        match key {
            Key::Enter => return FormKey::Submit,
            Key::Escape => return FormKey::Close,
            Key::Tab => {
                let fields = self.mode.fields();
                if let Some(at) = fields.iter().position(|f| *f == self.focus) {
                    self.focus = fields[(at + 1) % fields.len()];
                } else if let Some(first) = fields.first() {
                    self.focus = *first;
                }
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

    /// Checks the login fields before asking the server; the reason if
    /// wrong.
    pub fn check_login(&self) -> Result<Credentials, String> {
        let login = self.login.trim();
        if login.is_empty() {
            return Err(Tekst::TypNaamOfEmail.tekst().to_owned());
        }
        if self.password.is_empty() {
            return Err(Tekst::TypJeWachtwoord.tekst().to_owned());
        }
        Ok(Credentials {
            login: login.to_owned(),
            password: self.password.clone(),
        })
    }

    /// Checks the fields of a new account; the reason if wrong.
    pub fn check_registration(&self) -> Result<Registration, String> {
        if !valid_name(&self.name) {
            return Err(AuthError::new(AuthErrorCode::BadName).message);
        }
        let email = normalize_email(&self.email);
        if !valid_email(&email) {
            return Err(AuthError::new(AuthErrorCode::BadEmail).message);
        }
        if !valid_password(&self.password) {
            return Err(AuthError::new(AuthErrorCode::BadPassword).message);
        }
        if !self.age_confirmed {
            return Err(AuthError::new(AuthErrorCode::TooYoung).message);
        }
        Ok(Registration {
            name: self.name.clone(),
            email,
            password: self.password.clone(),
            age_confirmed: true,
        })
    }

    /// Checks the fields for a new password; the reason if wrong.
    pub fn check_new_password(&self, token: &str) -> Result<ChangePassword, String> {
        if self.password.is_empty() {
            return Err(Tekst::TypEerstHuidigeWachtwoord.tekst().to_owned());
        }
        if !valid_password(&self.new_password) {
            return Err(AuthError::new(AuthErrorCode::BadPassword).message);
        }
        if self.new_password == self.password {
            return Err(Tekst::NieuweWachtwoordHetzelfdeOude.tekst().to_owned());
        }
        Ok(ChangePassword {
            token: token.to_owned(),
            old_password: self.password.clone(),
            new_password: self.new_password.clone(),
        })
    }

    /// Checks the fields for an e-mailadres; the reason if wrong.
    pub fn check_email(&self, token: &str) -> Result<ChangeEmail, String> {
        let email = normalize_email(&self.email);
        if !valid_email(&email) {
            return Err(AuthError::new(AuthErrorCode::BadEmail).message);
        }
        if self.password.is_empty() {
            return Err(Tekst::TypOokWachtwoord.tekst().to_owned());
        }
        Ok(ChangeEmail {
            token: token.to_owned(),
            password: self.password.clone(),
            email,
        })
    }

    /// The e-mailadres of the account, if the server told it.
    pub fn known_email(&self) -> Option<&str> {
        self.details.as_ref().and_then(|d| d.email.as_deref())
    }

    /// Whether the server said the account has no e-mailadres yet.
    pub fn needs_email(&self) -> bool {
        self.details.as_ref().is_some_and(|d| d.email.is_none())
    }

    /// Switches what the form shows, with empty password fields.
    pub fn switch(&mut self, mode: Mode) {
        self.mode = mode;
        self.password.clear();
        self.new_password.clear();
        self.focus = mode.fields().first().copied().unwrap_or_default();
        if mode == Mode::Email {
            self.email = self.known_email().unwrap_or_default().to_owned();
        }
        self.message = match mode {
            Mode::LogIn | Mode::Menu => String::new(),
            Mode::Register => Tekst::EmailGebruikJeOmInTeLoggen.tekst().to_owned(),
            Mode::Password => Tekst::AndereApparatenWaarBent.tekst().to_owned(),
            Mode::Email if self.needs_email() => Tekst::AccountHeeftGeenEmail.tekst().to_owned(),
            Mode::Email => Tekst::OokMetDitAdresInloggen.tekst().to_owned(),
            Mode::Delete => Tekst::AccountGaatVoorAltijdWeg.tekst().to_owned(),
        };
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
    Details(AccountDetails),
    EmailChanged,
    PasswordChanged,
    AccountDeleted,
    Refused(String),
}

/// What was asked of the server, to read its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Log in, or register (`new`).
    LogIn {
        new: bool,
    },
    Details,
    Email,
    Password,
    Delete,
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
pub fn outcome(status: u16, body: &[u8], request: Request) -> AuthOutcome {
    match (request, status) {
        (Request::LogIn { new }, 200) => {
            if let Ok(session) = serde_json::from_slice::<LoggedIn>(body) {
                return AuthOutcome::LoggedIn { session, new };
            }
        }
        (Request::Details, 200) => {
            if let Ok(details) = serde_json::from_slice::<AccountDetails>(body) {
                return AuthOutcome::Details(details);
            }
        }
        (Request::Email, 204) => return AuthOutcome::EmailChanged,
        (Request::Password, 204) => return AuthOutcome::PasswordChanged,
        (Request::Delete, 204) => return AuthOutcome::AccountDeleted,
        _ => {}
    }
    match serde_json::from_slice::<AuthError>(body) {
        Ok(err) => AuthOutcome::Refused(err.message),
        Err(_) => AuthOutcome::Refused(tekst!(ServerAntwoordde, status)),
    }
}

fn post(url: String, body: Vec<u8>, inbox: AuthInbox, kind: Request) {
    let mut request = ehttp::Request::post(url, body);
    // `post` says plain text; the server wants JSON.
    request.headers = ehttp::Headers::new(&[
        ("Accept", "application/json"),
        ("Content-Type", "application/json"),
    ]);
    ehttp::fetch(request, move |result| {
        let outcome = match result {
            Ok(response) => outcome(response.status, &response.bytes, kind),
            Err(err) => AuthOutcome::Refused(tekst!(GeenVerbindingServer, err)),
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
    /// Switch to another [`Mode`].
    Show(Mode),
    SavePassword,
    SaveEmail,
    DeleteAccount,
    /// Ticks or unticks "Ik ben 16 jaar of ouder".
    ConfirmAge,
}

#[derive(Component)]
struct FormPanel;

/// A part of the form that shows in one [`Mode`].
#[derive(Component)]
struct ModePart(Mode);

#[derive(Component)]
struct FieldText(Field);

#[derive(Component)]
struct FormMessage;

#[derive(Component)]
struct MemberText;

#[derive(Component)]
struct ToggleText;

#[derive(Component)]
struct AgeBox;

/// The account form and its button. Online only.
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
                (
                    follow_login,
                    press_buttons,
                    type_in_form,
                    receive_answers,
                    ask_details,
                )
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

fn hrow(gap: f32) -> Node {
    Node {
        column_gap: Val::Px(gap),
        margin: UiRect::top(Val::Px(4.0)),
        ..default()
    }
}

/// A part of the form for one [`Mode`], hidden until it is that mode.
fn mode_part(mode: Mode) -> impl Bundle {
    (
        ModePart(mode),
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            ..default()
        },
    )
}

/// A label with a text field under it.
fn labelled_field(parent: &mut ChildSpawnerCommands, label: &str, field: Field) {
    parent.spawn(text(label, 13.0, palette::PANEL_HINT));
    parent
        .spawn((
            ClickButton,
            AccountButton::Focus(field),
            Node {
                height: Val::Px(30.0),
                padding: UiRect::horizontal(Val::Px(10.0)),
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(FIELD),
        ))
        .with_children(|f| {
            f.spawn((FieldText(field), text("", 15.0, palette::PANEL_TEXT)));
        });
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
                    b.spawn((
                        ToggleText,
                        text(Tekst::Inloggen.tekst(), 14.0, palette::PANEL_TEXT),
                    ));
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
                panel.spawn(mode_part(Mode::LogIn)).with_children(|part| {
                    part.spawn(text(
                        Tekst::WelkomOpPixelplein.tekst(),
                        16.0,
                        palette::PANEL_TEXT,
                    ));
                    labelled_field(part, Tekst::NaamOfEmail.tekst(), Field::Login);
                    labelled_field(part, Tekst::Wachtwoord.tekst(), Field::Password);
                    part.spawn(hrow(8.0)).with_children(|buttons| {
                        buttons.spawn(button(Tekst::Inloggen.tekst(), AccountButton::LogIn, 100.0));
                        buttons.spawn(button(
                            Tekst::NieuwAccount.tekst(),
                            AccountButton::Show(Mode::Register),
                            130.0,
                        ));
                    });
                });
                panel
                    .spawn(mode_part(Mode::Register))
                    .with_children(|part| {
                        part.spawn(text(Tekst::NieuwAccount.tekst(), 16.0, palette::PANEL_TEXT));
                        labelled_field(part, Tekst::NaamZienAnderen.tekst(), Field::Name);
                        labelled_field(part, Tekst::Emailadres.tekst(), Field::Email);
                        labelled_field(part, Tekst::Wachtwoord.tekst(), Field::Password);
                        part.spawn((
                            ClickButton,
                            AccountButton::ConfirmAge,
                            Node {
                                column_gap: Val::Px(8.0),
                                align_items: AlignItems::Center,
                                padding: UiRect::vertical(Val::Px(4.0)),
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            row.spawn((
                                Node {
                                    width: Val::Px(18.0),
                                    height: Val::Px(18.0),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border_radius: BorderRadius::all(Val::Px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(FIELD),
                            ))
                            .with_children(|tick| {
                                tick.spawn((AgeBox, text("", 14.0, palette::PANEL_TEXT)));
                            });
                            row.spawn(text(
                                &tekst!(IkBenOudGenoeg, MIN_AGE),
                                14.0,
                                palette::PANEL_TEXT,
                            ));
                        });
                        part.spawn(hrow(8.0)).with_children(|buttons| {
                            buttons.spawn(button(
                                Tekst::MaakAccount.tekst(),
                                AccountButton::Register,
                                130.0,
                            ));
                            buttons.spawn(button(
                                Tekst::Terug.tekst(),
                                AccountButton::Show(Mode::LogIn),
                                70.0,
                            ));
                        });
                    });
                panel.spawn(mode_part(Mode::Menu)).with_children(|menu| {
                    menu.spawn(text(Tekst::JeAccount.tekst(), 16.0, palette::PANEL_TEXT));
                    menu.spawn((MemberText, text("", 14.0, palette::PANEL_TEXT)));
                    menu.spawn(hrow(8.0)).with_children(|buttons| {
                        buttons.spawn(button(
                            Tekst::Uitloggen.tekst(),
                            AccountButton::LogOut,
                            100.0,
                        ));
                        buttons.spawn(button(Tekst::Sluit.tekst(), AccountButton::Close, 56.0));
                    });
                    menu.spawn(button(
                        Tekst::EmailadresWijzigen.tekst(),
                        AccountButton::Show(Mode::Email),
                        180.0,
                    ));
                    menu.spawn(button(
                        Tekst::WachtwoordWijzigen.tekst(),
                        AccountButton::Show(Mode::Password),
                        180.0,
                    ));
                    menu.spawn(button(
                        Tekst::AccountVerwijderen.tekst(),
                        AccountButton::Show(Mode::Delete),
                        180.0,
                    ));
                });
                panel.spawn(mode_part(Mode::Email)).with_children(|part| {
                    part.spawn(text(Tekst::JeEmailadres.tekst(), 16.0, palette::PANEL_TEXT));
                    labelled_field(part, Tekst::Emailadres.tekst(), Field::Email);
                    labelled_field(part, Tekst::JeWachtwoord.tekst(), Field::Password);
                    part.spawn(hrow(8.0)).with_children(|buttons| {
                        buttons.spawn(button(
                            Tekst::Bewaar.tekst(),
                            AccountButton::SaveEmail,
                            90.0,
                        ));
                        buttons.spawn(button(
                            Tekst::Terug.tekst(),
                            AccountButton::Show(Mode::Menu),
                            70.0,
                        ));
                    });
                });
                panel
                    .spawn(mode_part(Mode::Password))
                    .with_children(|part| {
                        part.spawn(text(
                            Tekst::NieuwWachtwoord.tekst(),
                            16.0,
                            palette::PANEL_TEXT,
                        ));
                        labelled_field(part, Tekst::HuidigWachtwoord.tekst(), Field::Password);
                        labelled_field(part, Tekst::NieuwWachtwoord.tekst(), Field::NewPassword);
                        part.spawn(hrow(8.0)).with_children(|buttons| {
                            buttons.spawn(button(
                                Tekst::Bewaar.tekst(),
                                AccountButton::SavePassword,
                                90.0,
                            ));
                            buttons.spawn(button(
                                Tekst::Terug.tekst(),
                                AccountButton::Show(Mode::Menu),
                                70.0,
                            ));
                        });
                    });
                panel.spawn(mode_part(Mode::Delete)).with_children(|part| {
                    part.spawn(text(
                        Tekst::AccountVerwijderen.tekst(),
                        16.0,
                        palette::PANEL_TEXT,
                    ));
                    labelled_field(part, Tekst::JeWachtwoord.tekst(), Field::Password);
                    part.spawn(hrow(8.0)).with_children(|buttons| {
                        buttons.spawn(button(
                            Tekst::VerwijderAccount.tekst(),
                            AccountButton::DeleteAccount,
                            170.0,
                        ));
                        buttons.spawn(button(
                            Tekst::Terug.tekst(),
                            AccountButton::Show(Mode::Menu),
                            70.0,
                        ));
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

/// Sends `body` to `path` on the server, saying "Even geduld" meanwhile.
fn send(
    form: &mut AccountForm,
    config: &NetConfig,
    inbox: &AuthInbox,
    path: &str,
    body: Result<Vec<u8>, serde_json::Error>,
    request: Request,
) {
    let (Some(base), Ok(body)) = (http_base(&config.url), body) else {
        form.message = Tekst::DitSpelHeeftGeen.tekst().to_owned();
        return;
    };
    form.busy = true;
    form.message = Tekst::EvenGeduld.tekst().to_owned();
    post(format!("{base}{path}"), body, inbox.clone(), request);
}

/// Asks for a new password.
fn save_password(form: &mut AccountForm, config: &NetConfig, inbox: &AuthInbox) {
    if form.busy {
        return;
    }
    let Some(token) = config.token.clone() else {
        form.message = AuthError::new(AuthErrorCode::NotLoggedIn).message;
        return;
    };
    match form.check_new_password(&token) {
        Ok(change) => {
            let body = serde_json::to_vec(&change);
            send(form, config, inbox, PASSWORD_PATH, body, Request::Password);
        }
        Err(reason) => form.message = reason,
    }
}

/// Sets the e-mailadres.
fn save_email(form: &mut AccountForm, config: &NetConfig, inbox: &AuthInbox) {
    if form.busy {
        return;
    }
    let Some(token) = config.token.clone() else {
        form.message = AuthError::new(AuthErrorCode::NotLoggedIn).message;
        return;
    };
    match form.check_email(&token) {
        Ok(change) => {
            let body = serde_json::to_vec(&change);
            send(form, config, inbox, EMAIL_PATH, body, Request::Email);
        }
        Err(reason) => form.message = reason,
    }
}

/// Deletes the account, with the password typed.
fn delete_account(form: &mut AccountForm, config: &NetConfig, inbox: &AuthInbox) {
    if form.busy {
        return;
    }
    let Some(token) = config.token.clone() else {
        form.message = AuthError::new(AuthErrorCode::NotLoggedIn).message;
        return;
    };
    if form.password.is_empty() {
        form.message = Tekst::TypEerstWachtwoord.tekst().to_owned();
        return;
    }
    let body = serde_json::to_vec(&DeleteAccount {
        token,
        password: form.password.clone(),
    });
    send(
        form,
        config,
        inbox,
        DELETE_ACCOUNT_PATH,
        body,
        Request::Delete,
    );
}

/// Logs in with what was typed.
fn log_in(form: &mut AccountForm, config: &NetConfig, inbox: &AuthInbox) {
    if form.busy {
        return;
    }
    match form.check_login() {
        Ok(credentials) => {
            let body = serde_json::to_vec(&credentials);
            let request = Request::LogIn { new: false };
            send(form, config, inbox, LOGIN_PATH, body, request);
        }
        Err(reason) => form.message = reason,
    }
}

/// Makes a new account with what was typed.
fn register(form: &mut AccountForm, config: &NetConfig, inbox: &AuthInbox) {
    if form.busy {
        return;
    }
    match form.check_registration() {
        Ok(registration) => {
            let body = serde_json::to_vec(&registration);
            let request = Request::LogIn { new: true };
            send(form, config, inbox, REGISTER_PATH, body, request);
        }
        Err(reason) => form.message = reason,
    }
}

/// Keeps the form in step with the login: without a token it stays open
/// on logging in (there is nothing else to do), with one it leaves the
/// logged-out part.
fn follow_login(mut form: ResMut<AccountForm>, config: Option<Res<NetConfig>>) {
    let Some(config) = config else {
        return;
    };
    let logged_in = config.token.is_some();
    if !logged_in {
        if !form.mode.logged_out() {
            form.switch(Mode::LogIn);
            form.details = None;
            form.details_for = None;
        }
        if !form.open {
            form.open = true;
        }
    } else if form.mode.logged_out() && !form.busy {
        form.switch(Mode::Menu);
        form.open = false;
    }
}

/// Once logged in, asks the server about the account; an account from
/// before e-mail was asked is then asked for its address.
fn ask_details(
    mut form: ResMut<AccountForm>,
    config: Option<Res<NetConfig>>,
    session: Option<Res<Session>>,
    inbox: Res<AuthInbox>,
) {
    let (Some(config), Some(session)) = (config, session) else {
        return;
    };
    let Some(token) = config.token.as_ref() else {
        return;
    };
    if session.user.is_none() || form.details_for.as_ref() == Some(token) {
        return;
    }
    let Some(base) = http_base(&config.url) else {
        return;
    };
    if let Ok(body) = serde_json::to_vec(&AccountQuery {
        token: token.clone(),
    }) {
        form.details_for = Some(token.clone());
        post(
            format!("{base}{ACCOUNT_PATH}"),
            body,
            inbox.clone(),
            Request::Details,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&AccountButton>,
    mut form: ResMut<AccountForm>,
    config: Option<ResMut<NetConfig>>,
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
                // Logged out, the form stays open.
                if config.token.is_some() {
                    form.open = !form.open;
                    form.switch(Mode::Menu);
                }
            }
            AccountButton::Focus(field) => form.focus = *field,
            AccountButton::LogIn => log_in(&mut form, &config, &inbox),
            AccountButton::Register => register(&mut form, &config, &inbox),
            AccountButton::Close => {
                if config.token.is_some() {
                    form.open = false;
                }
            }
            AccountButton::Show(mode) => form.switch(*mode),
            AccountButton::SavePassword => save_password(&mut form, &config, &inbox),
            AccountButton::SaveEmail => save_email(&mut form, &config, &inbox),
            AccountButton::DeleteAccount => delete_account(&mut form, &config, &inbox),
            AccountButton::ConfirmAge => form.age_confirmed = !form.age_confirmed,
            AccountButton::LogOut => {
                if let (Some(token), Some(base)) = (config.token.take(), http_base(&config.url))
                    && let Ok(body) = serde_json::to_vec(&Logout { token })
                {
                    // Nobody waits for the answer: the token is gone here.
                    post(
                        format!("{base}{LOGOUT_PATH}"),
                        body,
                        AuthInbox::default(),
                        Request::LogIn { new: false },
                    );
                }
                crate::storage::save_token(None);
                status.0 = Tekst::UitgelogdTotZiens.tekst().to_owned();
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
    inbox: Res<AuthInbox>,
) {
    let typing = form.open && form.mode != Mode::Menu;
    if taken.account != typing {
        taken.account = typing;
    }
    if !typing {
        return;
    }
    let logged_in = config.as_ref().is_some_and(|c| c.token.is_some());
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        match form.key(&key.logical_key, key.text.as_deref()) {
            FormKey::Submit => {
                if let Some(config) = config.as_ref() {
                    match form.mode {
                        Mode::LogIn => log_in(&mut form, config, &inbox),
                        Mode::Register => register(&mut form, config, &inbox),
                        Mode::Password => save_password(&mut form, config, &inbox),
                        Mode::Email => save_email(&mut form, config, &inbox),
                        // Deleting takes a click on purpose.
                        Mode::Menu | Mode::Delete => {}
                    }
                }
            }
            // Logged out, the form stays open.
            FormKey::Close if logged_in => form.open = false,
            FormKey::Close | FormKey::Typed => {}
        }
    }
}

fn receive_answers(
    inbox: Res<AuthInbox>,
    mut form: ResMut<AccountForm>,
    config: Option<ResMut<NetConfig>>,
    session: Option<ResMut<Session>>,
    mut reconnect: MessageWriter<Reconnect>,
    mut status: ResMut<StatusLine>,
) {
    let (Some(mut config), Some(mut session)) = (config, session) else {
        return;
    };
    for answer in inbox.take() {
        match answer {
            AuthOutcome::LoggedIn {
                session: login,
                new,
            } => {
                form.busy = false;
                crate::storage::save_token(Some(&login.token));
                config.token = Some(login.token);
                session.bring_look = new;
                form.switch(Mode::Menu);
                form.open = false;
                form.login.clear();
                form.name.clear();
                form.age_confirmed = false;
                status.0.clear();
                reconnect.write(Reconnect);
            }
            AuthOutcome::Details(details) => {
                // Only for the account still logged in.
                if config.token.is_none() {
                    continue;
                }
                let missing = details.email.is_none();
                form.details = Some(details);
                if missing && !form.busy {
                    form.open = true;
                    form.switch(Mode::Email);
                }
            }
            AuthOutcome::EmailChanged => {
                form.busy = false;
                let email = normalize_email(&form.email);
                if let Some(details) = form.details.as_mut() {
                    details.email = Some(email);
                    details.email_verified = false;
                }
                form.switch(Mode::Menu);
                form.message = Tekst::EmailadresBewaard.tekst().to_owned();
            }
            AuthOutcome::PasswordChanged => {
                form.busy = false;
                form.switch(Mode::Menu);
                form.message = Tekst::WachtwoordGewijzigdAndereApparaten.tekst().to_owned();
            }
            AuthOutcome::AccountDeleted => {
                form.busy = false;
                crate::storage::save_token(None);
                config.token = None;
                form.switch(Mode::LogIn);
                form.details = None;
                form.details_for = None;
                status.0 = Tekst::AccountVerwijderd.tekst().to_owned();
                form.message = status.0.clone();
                reconnect.write(Reconnect);
            }
            AuthOutcome::Refused(reason) => {
                form.busy = false;
                form.message = reason;
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_form(
    form: Res<AccountForm>,
    session: Option<Res<Session>>,
    status: Res<StatusLine>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<FormPanel>>,
        Query<(&mut Node, &ModePart)>,
    )>,
    mut texts: ParamSet<(
        Query<(&mut Text, &FieldText)>,
        Query<&mut Text, With<FormMessage>>,
        Query<&mut Text, With<MemberText>>,
        Query<&mut Text, With<ToggleText>>,
        Query<&mut Text, With<AgeBox>>,
    )>,
) {
    let session_changed = session.as_ref().is_some_and(|s| s.is_changed());
    if !form.is_changed() && !session_changed && !status.is_changed() {
        return;
    }
    let user = session.as_ref().and_then(|s| s.user.clone());
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    for mut node in &mut nodes.p0() {
        node.display = show(form.open);
    }
    for (mut node, part) in &mut nodes.p1() {
        node.display = show(part.0 == form.mode);
    }
    for (mut text, field) in &mut texts.p0() {
        let cursor = if form.focus == field.0 { "|" } else { "" };
        let hidden = |s: &str| "*".repeat(s.chars().count());
        let shown = match field.0 {
            Field::Login => form.login.clone(),
            Field::Name => form.name.clone(),
            Field::Email => form.email.clone(),
            Field::Password => hidden(&form.password),
            Field::NewPassword => hidden(&form.new_password),
        };
        // Long addresses show their end, where the typing is.
        let tail: String = {
            let chars: Vec<char> = shown.chars().collect();
            let from = chars.len().saturating_sub(30);
            chars[from..].iter().collect()
        };
        text.0 = format!("{tail}{cursor}");
    }
    for mut text in &mut texts.p1() {
        text.0 = if !form.message.is_empty() {
            form.message.clone()
        } else if form.mode == Mode::LogIn {
            // Why we are here: an expired session, a deleted account.
            if status.0.is_empty() {
                log_in_first().to_owned()
            } else {
                status.0.clone()
            }
        } else {
            String::new()
        };
    }
    if let Some(user) = &user {
        for mut text in &mut texts.p2() {
            text.0 = match form.known_email() {
                Some(email) => tekst!(BentIngelogdMetEmail, name = user.name, email),
                None => tekst!(BentIngelogd, name = user.name),
            };
        }
    }
    for mut text in &mut texts.p4() {
        text.0 = if form.age_confirmed { "x" } else { "" }.to_owned();
    }
    for mut text in &mut texts.p3() {
        text.0 = if form.mode.logged_out() {
            Tekst::Inloggen.tekst()
        } else {
            Tekst::Account.tekst()
        }
        .to_owned();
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
            // The row of the age box is plain text with a box in it.
            AccountButton::ConfirmAge => Color::NONE,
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

    fn typed(form: &mut AccountForm, text: &str) {
        for c in text.chars() {
            let s = c.to_string();
            form.key(&Key::Character(s.as_str().into()), Some(&s));
        }
    }

    #[test]
    fn typing_fills_the_focused_field() {
        let mut form = AccountForm::default();
        assert_eq!(form.mode, Mode::LogIn);
        typed(&mut form, "mira@example.nl");
        assert_eq!(form.key(&Key::Tab, None), FormKey::Typed);
        typed(&mut form, "geheimpje");
        form.key(&Key::Backspace, None);
        assert_eq!(form.login, "mira@example.nl");
        assert_eq!(form.password, "geheimpj");
        assert_eq!(form.key(&Key::Enter, None), FormKey::Submit);
        assert_eq!(form.key(&Key::Escape, None), FormKey::Close);
        let login = form.check_login().expect("valid");
        assert_eq!(login.login, "mira@example.nl");
        form.login = "  ".to_owned();
        assert!(form.check_login().is_err());
        // Tab goes round.
        form.key(&Key::Tab, None);
        assert_eq!(form.focus, Field::Login);
    }

    #[test]
    fn a_new_account_needs_a_name_an_address_and_a_password() {
        let mut form = AccountForm::default();
        form.switch(Mode::Register);
        assert_eq!(form.focus, Field::Name);
        assert!(form.message.contains("e-mailadres"));
        typed(&mut form, "Mira");
        form.key(&Key::Tab, None);
        assert_eq!(form.focus, Field::Email);
        typed(&mut form, "Mira@Example.NL");
        form.key(&Key::Tab, None);
        assert_eq!(form.focus, Field::Password);
        typed(&mut form, "geheimpje");
        assert_eq!(
            form.check_registration(),
            Err(AuthError::new(AuthErrorCode::TooYoung).message),
            "the age box is not ticked yet"
        );
        form.age_confirmed = true;
        let registration = form.check_registration().expect("valid");
        assert!(registration.age_confirmed);
        assert_eq!(registration.name, "Mira");
        assert_eq!(registration.email, "mira@example.nl");
        form.email = "mira".to_owned();
        assert_eq!(
            form.check_registration(),
            Err(AuthError::new(AuthErrorCode::BadEmail).message)
        );
        form.email = "mira@example.nl".to_owned();
        form.name = "a b".to_owned();
        assert!(form.check_registration().is_err());
    }

    #[test]
    fn an_old_account_is_asked_for_its_address() {
        let mut form = AccountForm {
            details: Some(AccountDetails {
                user: pixelplein_protocol::UserInfo {
                    id: pixelplein_protocol::UserId(1),
                    name: "Oudje".to_owned(),
                },
                email: None,
                email_verified: false,
            }),
            ..AccountForm::default()
        };
        assert!(form.needs_email());
        form.switch(Mode::Email);
        assert_eq!(form.focus, Field::Email);
        assert!(form.message.contains("nog geen e-mailadres"));
        assert!(form.check_email("abc").is_err(), "no address yet");
        typed(&mut form, "oud@example.nl");
        assert!(form.check_email("abc").is_err(), "no password yet");
        form.key(&Key::Tab, None);
        typed(&mut form, "geheimpje");
        let change = form.check_email("abc").expect("valid");
        assert_eq!(change.email, "oud@example.nl");
        assert_eq!(change.password, "geheimpje");
        // With an address, the field starts with it.
        if let Some(details) = form.details.as_mut() {
            details.email = Some("oud@example.nl".to_owned());
        }
        form.switch(Mode::Email);
        assert_eq!(form.email, "oud@example.nl");
        assert!(!form.needs_email());
    }

    #[test]
    fn a_new_password_is_checked_before_it_goes() {
        let mut form = AccountForm::default();
        form.switch(Mode::Password);
        assert_eq!(form.focus, Field::Password);
        for c in "geheimpje".chars() {
            let s = c.to_string();
            form.key(&Key::Character(s.as_str().into()), Some(&s));
        }
        form.key(&Key::Tab, None);
        assert_eq!(form.focus, Field::NewPassword);
        assert!(form.check_new_password("abc").is_err(), "too short");
        for c in "nieuwwachtwoord".chars() {
            let s = c.to_string();
            form.key(&Key::Character(s.as_str().into()), Some(&s));
        }
        let change = form.check_new_password("abc").expect("valid");
        assert_eq!(change.old_password, "geheimpje");
        assert_eq!(change.new_password, "nieuwwachtwoord");
        form.new_password = "geheimpje".to_owned();
        assert!(
            form.check_new_password("abc").is_err(),
            "the same as before"
        );
        // Switching clears what was typed.
        form.switch(Mode::Delete);
        assert!(form.password.is_empty() && form.new_password.is_empty());
        assert!(form.message.contains("niet ongedaan"));
    }

    #[test]
    fn names_stop_at_the_limit() {
        let mut form = AccountForm::default();
        form.switch(Mode::Register);
        for _ in 0..30 {
            form.key(&Key::Character("x".into()), Some("x"));
        }
        assert_eq!(form.name.len(), MAX_NAME_CHARS);
        // A login can be a long e-mailadres.
        form.switch(Mode::LogIn);
        for _ in 0..30 {
            form.key(&Key::Character("x".into()), Some("x"));
        }
        assert_eq!(form.login.len(), 30);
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
        let ok = br#"{"token":"abc","expires_at":5,"user":{"id":1,"name":"Mira"}}"#;
        let login = Request::LogIn { new: true };
        assert!(matches!(
            outcome(200, ok, login),
            AuthOutcome::LoggedIn { new: true, .. }
        ));
        let refused = br#"{"code":"wrong_password","message":"Klopt niet."}"#;
        assert_eq!(
            outcome(401, refused, Request::LogIn { new: false }),
            AuthOutcome::Refused("Klopt niet.".to_owned())
        );
        assert!(matches!(outcome(502, b"", login), AuthOutcome::Refused(m) if m.contains("502")));
        assert_eq!(
            outcome(204, b"", Request::Password),
            AuthOutcome::PasswordChanged
        );
        assert_eq!(
            outcome(204, b"", Request::Delete),
            AuthOutcome::AccountDeleted
        );
        assert_eq!(
            outcome(401, refused, Request::Delete),
            AuthOutcome::Refused("Klopt niet.".to_owned())
        );
        // A login that answers 204 is not a login.
        assert!(matches!(outcome(204, b"", login), AuthOutcome::Refused(_)));
        assert_eq!(outcome(204, b"", Request::Email), AuthOutcome::EmailChanged);
        let details = br#"{"user":{"id":1,"name":"Oudje"},"email":null}"#;
        assert!(matches!(
            outcome(200, details, Request::Details),
            AuthOutcome::Details(AccountDetails { email: None, .. })
        ));
    }
}
