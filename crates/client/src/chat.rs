//! Chat: the input bar at the bottom of the screen and the balloons above
//! the plek (design 3.7).
//!
//! Typing goes straight into the bar; Enter sends the line as
//! [`ChatTyped`], Escape empties it. A line that starts with `@naam`
//! whispers to that player; the `@naam ` stays in the bar afterwards, so
//! the next line whispers too. A line such as `/zwaai` or `/dans` makes a
//! gesture instead of saying something ([`gesture_command`]); while such a
//! command is being typed, [`crate::suggesties`] shows the gestures that
//! fit above the bar. Every
//! [`ChatSaid`] becomes a balloon above
//! the speaker. A new balloon pushes the older ones up, and each one
//! fades out after [`BALLOON_SECONDS`].

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::avatar::{AvatarName, AvatarView, HEAD_TOP, Look, body_colour};
use crate::melding::Melding;
use crate::palette;
use crate::room::{self, ChatSaid, ChatTyped, GestureChosen};
use pixelplein_protocol::GestureKind;
use pixelplein_tekst::{Tekst, tekst};

/// Most characters in one chat line, the same limit as the server's.
pub const MAX_CHARS: usize = pixelplein_protocol::MAX_CHAT_CHARS;
/// How long a balloon stays, in seconds; the last second it fades.
pub const BALLOON_SECONDS: f32 = 10.0;
/// How far older balloons move up when a new one appears.
pub const BALLOON_RISE: f32 = 22.0;
/// Most balloons on screen; the oldest goes first.
pub const MAX_BALLOONS: usize = 12;
/// Where the first balloon appears, above the speaker's head.
const BALLOON_START: f32 = HEAD_TOP + 36.0;
/// Balloons are drawn over everything in the plek.
const BALLOON_DEPTH: f32 = 900.0;
/// How quickly a balloon slides to its place (per second).
const SLIDE_SPEED: f32 = 10.0;
/// Text shown in the empty chat bar.
pub const PLACEHOLDER: Tekst = Tekst::TypPratenDrukEnter;

/// What the player is typing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ChatInput(pub String);

/// A chat balloon.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Balloon {
    /// Seconds since it appeared.
    pub age: f32,
    /// The height it slides to.
    pub target_y: f32,
    background: Color,
}

/// The text of the chat bar.
#[derive(Component)]
struct ChatBarText;

/// The blinking cursor in the chat bar, right after what is typed (and
/// before the placeholder while the bar is empty): typing goes straight
/// into the bar, so the cursor is always there.
#[derive(Component)]
struct ChatCaret;

/// The placeholder in the empty chat bar.
#[derive(Component)]
struct ChatPlaceholder;

/// How long the cursor is on and then off, in seconds.
pub const CARET_BLINK: f32 = 0.53;

/// Whether the cursor shows `seconds` after the last key press: on first,
/// then on and off every [`CARET_BLINK`].
pub fn caret_visible(seconds: f32) -> bool {
    ((seconds / CARET_BLINK) as u32).is_multiple_of(2)
}

/// Chat input and balloons.
pub struct ChatPlugin;

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_plugins(crate::suggesties::SuggestiesPlugin);
        // Registered by Bevy's input plugin too; headless tests lack it.
        app.add_message::<KeyboardInput>()
            .init_resource::<ChatInput>()
            .add_systems(
                Update,
                (
                    type_chat.in_set(room::RoomSystems::Sources),
                    (spawn_balloons, age_balloons, show_input)
                        .chain()
                        .in_set(room::RoomSystems::Overlays),
                ),
            );
    }
}

/// The bar the player types in. Added by the full client only: tests run
/// without a UI.
pub struct ChatBarPlugin;

impl Plugin for ChatBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_chat_bar)
            .add_systems(Update, blink_caret)
            .add_plugins(crate::suggesties::SuggestiesPaneelPlugin);
    }
}

/// Opacity of a balloon of `age` seconds: solid, then fading out during the
/// last second.
pub fn balloon_alpha(age: f32) -> f32 {
    ((BALLOON_SECONDS - age) / 1.0).clamp(0.0, 1.0)
}

/// A whispered line split into the name after the `@` and the text:
/// `"@Noor hoi"` is `("Noor", "hoi")`. `None` when the line does not start
/// with `@` and a name.
pub fn whisper_parts(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix('@')?;
    let (name, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    (!name.is_empty()).then_some((name, text.trim()))
}

/// The chat command for `kind`, as the actions menu shows it.
pub fn command_of(kind: GestureKind) -> &'static str {
    match kind {
        GestureKind::Wave => "/zwaai",
        GestureKind::Dance => "/dans",
        GestureKind::Sit => "/zit",
        GestureKind::Jump => "/spring",
        GestureKind::Clap => "/klap",
        GestureKind::Point => "/wijs",
        GestureKind::Laugh => "/lach",
        GestureKind::Wink => "/knipoog",
        GestureKind::Surprised => "/verbaasd",
        GestureKind::Sad => "/huil",
        GestureKind::Angry => "/boos",
        GestureKind::Sleep => "/slaap",
        GestureKind::Throw => "/gooi",
        GestureKind::Punch => "/stoot",
    }
}

/// Every word after a `/` that makes the gesture `kind`: first the
/// command the actions menu shows, then the other spellings (the English
/// one among them).
pub fn command_words(kind: GestureKind) -> &'static [&'static str] {
    match kind {
        GestureKind::Wave => &["zwaai", "zwaaien", "wave", "hoi"],
        GestureKind::Dance => &["dans", "dansen", "dance"],
        GestureKind::Sit => &["zit", "zitten", "sit"],
        GestureKind::Jump => &["spring", "springen", "jump", "hop"],
        GestureKind::Clap => &["klap", "klappen", "applaus", "clap"],
        GestureKind::Point => &["wijs", "wijzen", "point"],
        GestureKind::Laugh => &["lach", "lachen", "haha", "laugh"],
        GestureKind::Wink => &["knipoog", "wink"],
        GestureKind::Surprised => &["verbaasd", "wow", "oh", "surprised"],
        GestureKind::Sad => &["huil", "huilen", "verdrietig", "sad", "cry"],
        GestureKind::Angry => &["boos", "angry", "grr"],
        GestureKind::Sleep => &["slaap", "slapen", "zzz", "sleep"],
        GestureKind::Throw => &["gooi", "gooien", "throw"],
        GestureKind::Punch => &["stoot", "stoten", "boks", "punch"],
    }
}

/// A line that starts with `/` is a gesture: `Some(Some(kind))` for a
/// known one such as `/zwaai` (or the English `/wave`), `Some(None)` for
/// an unknown one, and `None` for a line to say.
pub fn gesture_command(line: &str) -> Option<Option<GestureKind>> {
    let word = line.trim().strip_prefix('/')?;
    let word = word.split_whitespace().next().unwrap_or("").to_lowercase();
    Some(
        GestureKind::ALL
            .into_iter()
            .chain([GestureKind::Throw, GestureKind::Punch])
            .find(|&kind| command_words(kind).contains(&word.as_str())),
    )
}

/// Every chat command for a gesture, for a hint: `/zwaai, /dans, ...`.
pub fn all_commands() -> String {
    GestureKind::ALL
        .iter()
        .map(|&k| command_of(k))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the chat bar holds to whisper to `name`.
pub fn whisper_start(name: &str) -> String {
    format!("@{name} ")
}

/// Applies one key press to the chat line. Returns the line to send when
/// the key was Enter and the line holds more than spaces. After a
/// whisper the `@naam ` stays, and a whisper without text is not sent.
pub fn apply_key(input: &mut String, key: &Key, text: Option<&str>) -> Option<String> {
    match key {
        Key::Enter => {
            let line = input.trim().to_owned();
            input.clear();
            if let Some((name, text)) = whisper_parts(&line) {
                input.push_str(&whisper_start(name));
                if text.is_empty() {
                    return None;
                }
            }
            (!line.is_empty()).then_some(line)
        }
        Key::Backspace => {
            input.pop();
            None
        }
        Key::Escape => {
            input.clear();
            None
        }
        _ => {
            // Browsers do not always fill in the text; the key itself then
            // says which character it is.
            let typed = match (text, key) {
                (Some(text), _) => text,
                (None, Key::Character(c)) => c.as_str(),
                (None, Key::Space) => " ",
                (None, _) => "",
            };
            for c in typed.chars() {
                if !c.is_control() && input.chars().count() < MAX_CHARS {
                    input.push(c);
                }
            }
            None
        }
    }
}

fn type_chat(
    mut keys: MessageReader<KeyboardInput>,
    taken: Res<crate::room::KeyboardTaken>,
    mut input: ResMut<ChatInput>,
    mut keuze: ResMut<crate::suggesties::SuggestieKeuze>,
    mut typed: MessageWriter<ChatTyped>,
    mut gestures: MessageWriter<GestureChosen>,
    mut meldingen: MessageWriter<Melding>,
) {
    if taken.any() {
        keys.clear();
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        // Eerst de suggesties voor commando's: pijltjes, Tab en Enter.
        use crate::suggesties::{SuggestieToets, suggestie_toets};
        match suggestie_toets(&mut input.0, &mut keuze, &key.logical_key) {
            SuggestieToets::Gebruikt => continue,
            SuggestieToets::Gebaar(kind) => {
                gestures.write(GestureChosen(kind));
                continue;
            }
            SuggestieToets::Niet => {}
        }
        if let Some(line) = apply_key(&mut input.0, &key.logical_key, key.text.as_deref()) {
            match gesture_command(&line) {
                Some(Some(kind)) => {
                    gestures.write(GestureChosen(kind));
                }
                Some(None) => {
                    meldingen.write(Melding::let_op(tekst!(
                        OnbekendGebaar,
                        list = all_commands()
                    )));
                }
                None => {
                    typed.write(ChatTyped(line));
                }
            }
        }
    }
}

fn spawn_balloons(
    mut commands: Commands,
    mut said: MessageReader<ChatSaid>,
    speakers: Query<(&AvatarView, &AvatarName, &Look, &Transform)>,
    mut balloons: Query<(Entity, &mut Balloon)>,
) {
    for chat in said.read() {
        let Some((_, name, look, at)) = speakers.iter().find(|(view, ..)| view.id == chat.from)
        else {
            continue;
        };
        let to = chat.whisper.map(|target| {
            speakers
                .iter()
                .find(|(view, ..)| view.id == target)
                .map_or("", |(_, name, ..)| name.0.as_str())
        });
        let mut older: Vec<_> = balloons.iter_mut().collect();
        older.sort_by(|a, b| a.1.age.total_cmp(&b.1.age));
        for (i, (entity, balloon)) in older.iter_mut().enumerate() {
            balloon.target_y += BALLOON_RISE;
            if i + 1 >= MAX_BALLOONS {
                commands.entity(*entity).despawn();
            }
        }
        // A cloud in the speaker's colour (design 2.2), paler for a
        // whisper.
        let body = body_colour(&look.0);
        let background = if chat.loud {
            palette::lighter(body, 0.45)
        } else if chat.whisper.is_some() {
            palette::lighter(body, 0.85)
        } else {
            palette::lighter(body, 0.65)
        };
        let y = at.translation.y + BALLOON_START;
        let text = balloon_text(&name.0, &chat.text, chat.loud, to);
        commands.spawn((
            Balloon {
                age: 0.0,
                target_y: y,
                background,
            },
            Text2d::new(text),
            TextFont::from_font_size(13.0),
            TextColor(palette::INK),
            TextBackgroundColor(background),
            bevy::sprite::Anchor::BOTTOM_CENTER,
            Transform::from_xyz(at.translation.x, y, BALLOON_DEPTH),
        ));
    }
}

/// The text of a balloon: `name` says `text`, shouted when `loud`, or
/// whispered to the player named `to`.
pub fn balloon_text(name: &str, text: &str, loud: bool, to: Option<&str>) -> String {
    match to {
        Some("") => format!(" {} ", tekst!(Fluistert, name, text)),
        Some(to) => format!(" {} ", tekst!(BallonFluistertTegen, name, to, text)),
        None if loud => format!(" {name}: {} ", text.to_uppercase()),
        None => format!(" {name}: {text} "),
    }
}

fn age_balloons(
    mut commands: Commands,
    time: Res<Time>,
    mut balloons: Query<(
        Entity,
        &mut Balloon,
        &mut Transform,
        &mut TextColor,
        &mut TextBackgroundColor,
    )>,
) {
    let dt = time.delta_secs();
    for (entity, mut balloon, mut transform, mut color, mut background) in &mut balloons {
        balloon.age += dt;
        if balloon.age >= BALLOON_SECONDS {
            commands.entity(entity).despawn();
            continue;
        }
        let y = &mut transform.translation.y;
        *y += (balloon.target_y - *y) * (SLIDE_SPEED * dt).min(1.0);
        let alpha = balloon_alpha(balloon.age);
        color.0 = palette::INK.with_alpha(alpha);
        background.0 = balloon.background.with_alpha(alpha);
    }
}

fn spawn_chat_bar(mut commands: Commands) {
    commands
        .spawn((
            // Never on the werkbalk: `mobiel` places the row.
            crate::mobiel::ChatRow,
            crate::mobiel::StepsAside,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(crate::mobiel::CHAT_BOTTOM),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                crate::ui_hit::Solid,
                crate::mobiel::ChatBar,
                crate::uikit::Look::Field,
                Node {
                    width: Val::Px(crate::mobiel::CHAT_WIDTH),
                    max_width: Val::Percent(crate::mobiel::CHAT_SHARE * 100.0),
                    padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                    column_gap: Val::Px(10.0),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|bar| {
                bar.spawn(crate::uikit::icon_node(crate::uikit::PixelIcon::Praat, 2.0));
                // What is typed, then the cursor, then the placeholder.
                bar.spawn((
                    ChatBarText,
                    Text::new(""),
                    TextFont::from_font_size(15.0),
                    TextColor(palette::PANEL_TEXT),
                ))
                .with_children(|text| {
                    text.spawn((
                        ChatCaret,
                        TextSpan::new("|"),
                        TextFont::from_font_size(15.0),
                        TextColor(palette::PANEL_TEXT),
                    ));
                    text.spawn((
                        ChatPlaceholder,
                        TextSpan::new(PLACEHOLDER.tekst()),
                        TextFont::from_font_size(15.0),
                        TextColor(palette::PANEL_HINT),
                    ));
                });
            });
        });
}

fn show_input(
    input: Res<ChatInput>,
    mut bars: Query<&mut Text, With<ChatBarText>>,
    mut placeholders: Query<&mut TextSpan, With<ChatPlaceholder>>,
    mut fields: Query<&mut crate::uikit::On, With<crate::mobiel::ChatBar>>,
) {
    if !input.is_changed() {
        return;
    }
    for mut on in &mut fields {
        on.set_if_neq(crate::uikit::On(!input.0.is_empty()));
    }
    for mut text in &mut bars {
        if text.0 != input.0 {
            text.0.clone_from(&input.0);
        }
    }
    let placeholder = if input.0.is_empty() {
        PLACEHOLDER.tekst()
    } else {
        ""
    };
    for mut span in &mut placeholders {
        if span.0 != placeholder {
            span.0 = placeholder.to_owned();
        }
    }
}

/// The cursor blinks, and shows at once after each key press.
fn blink_caret(
    time: Res<Time>,
    input: Res<ChatInput>,
    mut since: Local<f32>,
    mut carets: Query<&mut TextColor, With<ChatCaret>>,
) {
    if input.is_changed() {
        *since = 0.0;
    } else {
        *since += time.delta_secs();
    }
    let colour = if caret_visible(*since) {
        palette::PANEL_TEXT
    } else {
        Color::NONE
    };
    for mut c in &mut carets {
        c.set_if_neq(TextColor(colour));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_commands_are_gestures() {
        assert_eq!(gesture_command("/zwaai"), Some(Some(GestureKind::Wave)));
        assert_eq!(gesture_command(" /Dans "), Some(Some(GestureKind::Dance)));
        assert_eq!(gesture_command("/wave"), Some(Some(GestureKind::Wave)));
        assert_eq!(gesture_command("/zzz"), Some(Some(GestureKind::Sleep)));
        assert_eq!(gesture_command("/salto"), Some(None));
        assert_eq!(gesture_command("hoi /zwaai"), None);
        assert_eq!(gesture_command("hoi"), None);
        // Every gesture has a command that leads back to it.
        for kind in GestureKind::ALL {
            assert_eq!(gesture_command(command_of(kind)), Some(Some(kind)));
        }
        assert!(all_commands().is_ascii());
    }

    #[test]
    fn typing_builds_a_line_and_enter_sends_it() {
        let mut line = String::new();
        for c in ["H", "o", "i", " ", "!"] {
            assert_eq!(
                apply_key(&mut line, &Key::Character(c.into()), Some(c)),
                None
            );
        }
        assert_eq!(line, "Hoi !");
        apply_key(&mut line, &Key::Space, None);
        apply_key(&mut line, &Key::Character("x".into()), None);
        assert_eq!(line, "Hoi ! x");
        apply_key(&mut line, &Key::Backspace, None);
        apply_key(&mut line, &Key::Backspace, None);
        apply_key(&mut line, &Key::Backspace, None);
        assert_eq!(line, "Hoi ");
        assert_eq!(
            apply_key(&mut line, &Key::Enter, None),
            Some("Hoi".to_owned())
        );
        assert!(line.is_empty());
    }

    #[test]
    fn empty_lines_and_control_keys_send_nothing() {
        let mut line = "   ".to_owned();
        assert_eq!(apply_key(&mut line, &Key::Enter, None), None);
        apply_key(&mut line, &Key::Tab, Some("\t"));
        assert!(line.is_empty());
        line.push_str("weg");
        apply_key(&mut line, &Key::Escape, None);
        assert!(line.is_empty());
    }

    #[test]
    fn lines_stop_at_the_limit() {
        let mut line = String::new();
        for _ in 0..MAX_CHARS + 10 {
            apply_key(&mut line, &Key::Character("é".into()), Some("é"));
        }
        assert_eq!(line.chars().count(), MAX_CHARS);
    }

    #[test]
    fn an_at_and_a_name_whisper_and_the_name_stays() {
        assert_eq!(whisper_parts("@Noor hoi daar"), Some(("Noor", "hoi daar")));
        assert_eq!(whisper_parts("  @Noor   hoi "), Some(("Noor", "hoi")));
        assert_eq!(whisper_parts("@Noor"), Some(("Noor", "")));
        assert_eq!(whisper_parts("@ hoi"), None);
        assert_eq!(whisper_parts("hoi @Noor"), None);

        let mut line = "@Noor hoi".to_owned();
        assert_eq!(
            apply_key(&mut line, &Key::Enter, None),
            Some("@Noor hoi".to_owned())
        );
        assert_eq!(line, "@Noor ");
        // Without text nothing goes, and the name stays.
        assert_eq!(apply_key(&mut line, &Key::Enter, None), None);
        assert_eq!(line, "@Noor ");
        // Escape stops whispering.
        apply_key(&mut line, &Key::Escape, None);
        assert!(line.is_empty());
    }

    #[test]
    fn balloons_say_who_whispers_to_whom() {
        assert_eq!(balloon_text("Mira", "hoi", false, None), " Mira: hoi ");
        assert_eq!(balloon_text("Mira", "hoi", true, None), " Mira: HOI ");
        assert_eq!(
            balloon_text("Mira", "hoi", false, Some("Noor")),
            " Mira fluistert tegen Noor: hoi "
        );
        assert_eq!(
            balloon_text("Mira", "hoi", false, Some("")),
            " Mira fluistert: hoi "
        );
    }

    #[test]
    fn the_cursor_blinks() {
        assert!(caret_visible(0.0));
        assert!(!caret_visible(CARET_BLINK + 0.01));
        assert!(caret_visible(2.0 * CARET_BLINK + 0.01));
    }

    #[test]
    fn balloons_fade_in_the_last_second() {
        assert_eq!(balloon_alpha(0.0), 1.0);
        assert_eq!(balloon_alpha(BALLOON_SECONDS - 1.0), 1.0);
        assert!((balloon_alpha(BALLOON_SECONDS - 0.5) - 0.5).abs() < 1e-5);
        assert_eq!(balloon_alpha(BALLOON_SECONDS), 0.0);
    }
}
