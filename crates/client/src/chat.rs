//! Chat: the input bar at the bottom of the screen and the balloons above
//! the plek (design 3.7).
//!
//! Typing goes straight into the bar; Enter sends the line as
//! [`ChatTyped`], Escape empties it. Every [`ChatSaid`] becomes a balloon
//! above the speaker. A new balloon pushes the older ones up, and each one
//! fades out after [`BALLOON_SECONDS`].

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::avatar::{AvatarName, AvatarView, HEAD_TOP, Look, body_colour};
use crate::palette;
use crate::room::{self, ChatSaid, ChatTyped};
use pixelplein_tekst::Tekst;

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

/// Chat input and balloons.
pub struct ChatPlugin;

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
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
        app.add_systems(Startup, spawn_chat_bar);
    }
}

/// Opacity of a balloon of `age` seconds: solid, then fading out during the
/// last second.
pub fn balloon_alpha(age: f32) -> f32 {
    ((BALLOON_SECONDS - age) / 1.0).clamp(0.0, 1.0)
}

/// Applies one key press to the chat line. Returns the line to send when
/// the key was Enter and the line holds more than spaces.
pub fn apply_key(input: &mut String, key: &Key, text: Option<&str>) -> Option<String> {
    match key {
        Key::Enter => {
            let line = input.trim().to_owned();
            input.clear();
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
    mut typed: MessageWriter<ChatTyped>,
) {
    if taken.any() {
        keys.clear();
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        if let Some(line) = apply_key(&mut input.0, &key.logical_key, key.text.as_deref()) {
            typed.write(ChatTyped(line));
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
        } else if chat.quiet {
            palette::lighter(body, 0.85)
        } else {
            palette::lighter(body, 0.65)
        };
        let y = at.translation.y + BALLOON_START;
        let text = if chat.loud {
            format!(" {}: {} ", name.0, chat.text.to_uppercase())
        } else {
            format!(" {}: {} ", name.0, chat.text)
        };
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
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(16.0),
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                crate::ui_hit::Solid,
                Node {
                    width: Val::Px(520.0),
                    max_width: Val::Percent(92.0),
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                    border_radius: BorderRadius::all(Val::Px(18.0)),
                    ..default()
                },
                BackgroundColor(palette::PANEL),
            ))
            .with_children(|bar| {
                bar.spawn((
                    ChatBarText,
                    Text::new(PLACEHOLDER.tekst()),
                    TextFont::from_font_size(15.0),
                    TextColor(palette::PANEL_HINT),
                ));
            });
        });
}

fn show_input(
    input: Res<ChatInput>,
    mut bars: Query<(&mut Text, &mut TextColor), With<ChatBarText>>,
) {
    if !input.is_changed() {
        return;
    }
    for (mut text, mut color) in &mut bars {
        if input.0.is_empty() {
            text.0 = PLACEHOLDER.tekst().to_owned();
            color.0 = palette::PANEL_HINT;
        } else {
            text.0 = format!("{}|", input.0);
            color.0 = palette::PANEL_TEXT;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn balloons_fade_in_the_last_second() {
        assert_eq!(balloon_alpha(0.0), 1.0);
        assert_eq!(balloon_alpha(BALLOON_SECONDS - 1.0), 1.0);
        assert!((balloon_alpha(BALLOON_SECONDS - 0.5) - 0.5).abs() < 1e-5);
        assert_eq!(balloon_alpha(BALLOON_SECONDS), 0.0);
    }
}
