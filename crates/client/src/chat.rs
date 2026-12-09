//! Chat: the input bar at the bottom of the screen and the balloons above
//! the plek (design 3.7).
//!
//! Typing goes straight into the bar; Enter sends the line as
//! [`ChatTyped`], Escape empties it. A line that starts with `@naam`
//! whispers to that player; the `@naam ` stays in the bar afterwards, so
//! the next line whispers too. A line such as `/zwaai` or `/dans` makes a
//! gesture instead of saying something ([`gesture_command`]); while such a
//! command is being typed, [`crate::suggesties`] shows the gestures that
//! fit above the bar.
//! A line that starts with `/denk` is a thought, and a beheerder
//! announces with `/omroep` ([`chat_command`]). Every [`ChatSaid`]
//! becomes a cloud above the speaker, in the UI style of the game: a block
//! in the speaker's colour with an ink rim, a hard shadow and a pixel tail
//! that points at the speaker ([`cloud_style`]). Shouting, whispering,
//! thinking and announcing each have their own cloud. A new cloud pushes
//! the older ones up ([`cloud_rises`]), a cloud stays on the screen
//! ([`cloud_left`]). Every [`STEP_SECONDS`] all clouds go one step up,
//! also when nobody says anything, until they leave the top of the screen.
//! Clouds are UI, so their letters stay the same size at every zoom and
//! stay readable on a phone.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::avatar::{AvatarName, AvatarView, HEAD_TOP, Look, body_colour};
use crate::camera::WorldCamera;
use crate::melding::Melding;
use crate::room::{self, ChatSaid, ChatTyped, GestureChosen, SaidKind};
use crate::{palette, uikit};
use pixelplein_protocol::{ChatMode, GestureKind};
use pixelplein_tekst::{Tekst, tekst};

/// Most characters in one chat line, the same limit as the server's.
pub const MAX_CHARS: usize = pixelplein_protocol::MAX_CHAT_CHARS;
/// The longest a cloud stays, in seconds; normally it has gone off the top
/// of the screen long before.
pub const BALLOON_SECONDS: f32 = 120.0;
/// Every so many seconds all clouds go one step up, also without a new
/// line; a new line starts the wait again.
pub const STEP_SECONDS: f32 = 3.0;
/// How far one step is: about one cloud of one line.
pub const STEP_HEIGHT: f32 = 28.0;
/// Most balloons on screen; the oldest goes first.
pub const MAX_BALLOONS: usize = 12;
/// Where the tail of the lowest cloud points: just above the name label.
const BALLOON_START: f32 = HEAD_TOP + 20.0;
/// How quickly a balloon slides to its place (per second).
const SLIDE_SPEED: f32 = 10.0;
/// Text shown in the empty chat bar.
pub const PLACEHOLDER: Tekst = Tekst::TypPratenDrukEnter;

/// What the player is typing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ChatInput(pub String);

/// A chat cloud.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Balloon {
    /// Seconds since it appeared.
    pub age: f32,
    /// What it says, in words ([`balloon_text`]).
    pub line: String,
    /// How far above the speaker it is now, in screen pixels.
    rise: f32,
    /// The point in the plek where the speaker stood, above the head.
    anchor: Vec3,
    style: CloudStyle,
    /// Has had its place on screen once.
    placed: bool,
    /// The [`ChatSteps`] count when it appeared.
    born: u32,
}

/// The clock that moves the clouds up step by step.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct ChatSteps {
    /// Seconds since the last step or the last new cloud.
    pub since: f32,
    /// Steps taken so far.
    pub count: u32,
}

impl ChatSteps {
    /// Lets `dt` seconds pass: a step every [`STEP_SECONDS`].
    pub fn tick(&mut self, dt: f32) {
        self.since += dt;
        while self.since >= STEP_SECONDS {
            self.since -= STEP_SECONDS;
            self.count = self.count.wrapping_add(1);
        }
    }

    /// A new line: the wait for the next step starts again, so a cloud
    /// does not jump right after it has been pushed up.
    pub fn restart(&mut self) {
        self.since = 0.0;
    }
}

/// How far a cloud is above its speaker: its place in the stack plus the
/// steps taken since it appeared.
pub fn cloud_rise(stack: f32, steps: u32) -> f32 {
    stack + steps as f32 * STEP_HEIGHT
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
            .init_resource::<ChatSteps>()
            .add_systems(
                Update,
                (
                    type_chat.in_set(room::RoomSystems::Sources),
                    (spawn_balloons, age_balloons, place_balloons, show_input)
                        .chain()
                        .in_set(room::RoomSystems::Overlays),
                ),
            )
            .add_systems(Startup, load_tails);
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
    if chat_command(line).is_some() || crate::net::flag_command(line).is_some() {
        return None;
    }
    let word = line.trim().strip_prefix('/')?;
    let word = word.split_whitespace().next().unwrap_or("").to_lowercase();
    Some(
        GestureKind::ALL
            .into_iter()
            .chain([GestureKind::Throw, GestureKind::Punch])
            .find(|&kind| command_words(kind).contains(&word.as_str())),
    )
}

/// A line that is said in another way: `/denk tekst` is a thought,
/// `/omroep tekst` an announcement (only beheerders may). `None` for
/// other lines, and when nothing comes after the command.
pub fn chat_command(line: &str) -> Option<(ChatMode, &str)> {
    let rest = line.trim().strip_prefix('/')?;
    let (word, text) = rest.split_once(char::is_whitespace)?;
    let mode = match word.to_lowercase().as_str() {
        "denk" | "denken" | "think" => ChatMode::Think,
        "omroep" => ChatMode::Announce,
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty()).then_some((mode, text))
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

/// Where the clouds of the plek hang: a layer over the plek, under every
/// window.
#[derive(Component)]
struct BalloonLayer;

/// The tail or the thought dots under a cloud: only the lowest cloud has
/// them, so it points at the speaker.
#[derive(Component)]
struct Tail;

/// The two pixel triangles of a tail: the ink one and the filling.
#[derive(Resource, Clone)]
struct TailImages {
    ink: Handle<Image>,
    fill: Handle<Image>,
}

/// Width and height of the ink triangle of a tail.
const TAIL_SIZE: UVec2 = UVec2::new(16, 8);
/// Width and height of the filling inside it.
const TAIL_FILL: UVec2 = UVec2::new(10, 5);

/// A stepped pixel triangle pointing down, `size` wide and high.
pub fn tail_pixels(size: UVec2) -> Vec<bool> {
    let (w, h) = (size.x as i32, size.y as i32);
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        // Each row is one pixel narrower on both sides.
        let inset = y * w / (2 * h);
        for x in 0..w {
            pixels.push(x >= inset && x < w - inset);
        }
    }
    pixels
}

fn tail_image(size: UVec2) -> Image {
    let data = tail_pixels(size)
        .into_iter()
        .flat_map(|on| if on { [255; 4] } else { [255, 255, 255, 0] })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn load_tails(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    commands.insert_resource(TailImages {
        ink: images.add(tail_image(TAIL_SIZE)),
        fill: images.add(tail_image(TAIL_FILL)),
    });
}

/// The colours and letters of a cloud of one kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudStyle {
    pub background: Color,
    pub rim: Color,
    /// Width of the rim.
    pub rim_width: f32,
    /// The hard shadow to the bottom right, if any.
    pub shadow: Option<Color>,
    pub text: Color,
    pub name: Color,
    pub font_size: f32,
    /// Thought dots instead of a tail.
    pub dots: bool,
}

/// How a cloud of `kind` looks for a speaker in `body` colour (design 2.2:
/// clouds in the speaker's colour).
pub fn cloud_style(kind: SaidKind, body: Color) -> CloudStyle {
    let normal = CloudStyle {
        background: palette::lighter(body, 0.72),
        rim: uikit::INK,
        rim_width: 3.0,
        shadow: Some(uikit::INK),
        text: uikit::INK,
        name: uikit::INK,
        font_size: 14.0,
        dots: false,
    };
    match kind {
        SaidKind::Say => normal,
        SaidKind::Shout => CloudStyle {
            background: palette::lighter(body, 0.35),
            font_size: 16.0,
            ..normal
        },
        SaidKind::Whisper(_) => CloudStyle {
            background: uikit::WHITE.with_alpha(0.88),
            rim: uikit::MUTED,
            rim_width: 2.0,
            shadow: None,
            text: uikit::MUTED,
            name: uikit::MUTED,
            font_size: 13.0,
            ..normal
        },
        SaidKind::Think => CloudStyle {
            background: palette::lighter(uikit::colour::VIOLET.light, 0.7),
            dots: true,
            ..normal
        },
        SaidKind::Announce => CloudStyle {
            background: uikit::INK,
            shadow: Some(uikit::colour::YELLOW.base),
            text: uikit::LIGHT_TEXT,
            name: uikit::colour::YELLOW.base,
            ..normal
        },
    }
}

/// Widest a cloud gets before its text goes on to the next line.
const CLOUD_WIDTH: f32 = 250.0;
/// Room between two clouds above each other.
const CLOUD_GAP: f32 = 6.0;
/// Distance from the screen's edge a cloud keeps.
const CLOUD_MARGIN: f32 = 6.0;
/// The hard shadow of a cloud.
const CLOUD_DROP: f32 = 4.0;
/// Corners of a cloud with round corners.
const CLOUD_ROUND: f32 = 12.0;
/// Room under the lowest cloud for its tail.
const TAIL_ROOM: f32 = TAIL_SIZE.y as f32;

#[allow(clippy::too_many_arguments)]
fn spawn_balloons(
    mut commands: Commands,
    mut said: MessageReader<ChatSaid>,
    speakers: Query<(&AvatarView, &AvatarName, &Look, &Transform)>,
    mut balloons: Query<(Entity, &Balloon)>,
    layers: Query<Entity, With<BalloonLayer>>,
    tails: Option<Res<TailImages>>,
    corners: Option<Res<uikit::Corners>>,
    mut steps: ResMut<ChatSteps>,
) {
    let round = corners.is_none_or(|c| c.round);
    let mut layer = layers.iter().next();
    for chat in said.read() {
        let Some((_, name, look, at)) = speakers.iter().find(|(view, ..)| view.id == chat.from)
        else {
            continue;
        };
        let to = match chat.kind {
            SaidKind::Whisper(target) => Some(
                speakers
                    .iter()
                    .find(|(view, ..)| view.id == target)
                    .map_or("", |(_, name, ..)| name.0.as_str()),
            ),
            _ => None,
        };
        let mut older: Vec<_> = balloons.iter_mut().collect();
        older.sort_by(|a, b| a.1.age.total_cmp(&b.1.age));
        for (entity, _) in older.iter().skip(MAX_BALLOONS - 1) {
            commands.entity(*entity).despawn();
        }
        let layer = *layer.get_or_insert_with(|| {
            commands
                .spawn((
                    BalloonLayer,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    // Under every window and bar.
                    GlobalZIndex(-10),
                    Pickable::IGNORE,
                ))
                .id()
        });
        steps.restart();
        let style = cloud_style(chat.kind, body_colour(&look.0));
        let line = balloon_text(&name.0, &chat.text, chat.kind, to);
        let (who, what) = balloon_parts(&name.0, &chat.text, chat.kind, to);
        let anchor = at.translation + Vec3::Y * BALLOON_START;
        let radius = if round {
            BorderRadius::all(Val::Px(CLOUD_ROUND))
        } else {
            BorderRadius::ZERO
        };
        let shadow = style.shadow.map_or_else(BoxShadow::default, |colour| {
            BoxShadow::new(
                colour,
                Val::Px(CLOUD_DROP),
                Val::Px(CLOUD_DROP),
                Val::ZERO,
                Val::ZERO,
            )
        });
        let cloud = commands
            .spawn((
                Balloon {
                    age: 0.0,
                    rise: 0.0,
                    anchor,
                    line,
                    style,
                    placed: false,
                    born: steps.count,
                },
                Node {
                    position_type: PositionType::Absolute,
                    max_width: Val::Px(CLOUD_WIDTH),
                    padding: UiRect::new(Val::Px(10.0), Val::Px(10.0), Val::Px(5.0), Val::Px(6.0)),
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    border_radius: radius,
                    ..default()
                },
                BackgroundColor(style.background),
                Outline::new(
                    Val::Px(style.rim_width),
                    Val::Px(-style.rim_width),
                    style.rim,
                ),
                shadow,
                // Hidden until it has its place on screen.
                Visibility::Hidden,
                Pickable::IGNORE,
                ChildOf(layer),
            ))
            .id();
        commands.entity(cloud).with_children(|cloud| {
            if chat.kind == SaidKind::Announce {
                // A yellow star: from the game itself, not from a player.
                cloud.spawn((
                    Node {
                        padding: UiRect::all(Val::Px(2.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(uikit::colour::YELLOW.base),
                    BorderColor::all(uikit::INK),
                    Pickable::IGNORE,
                    children![(
                        uikit::icon_node(uikit::PixelIcon::Ster, 1.0),
                        Pickable::IGNORE
                    )],
                ));
            }
            if chat.kind == SaidKind::Shout {
                cloud.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(5.0), Val::ZERO),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(uikit::colour::TERRA.base),
                    BorderColor::all(uikit::INK),
                    UiTransform::from_rotation(Rot2::degrees(-8.0)),
                    Pickable::IGNORE,
                    children![(
                        Text::new("!"),
                        TextFont::from_font_size(style.font_size).with_font_weight(uikit::BOLD),
                        TextColor(uikit::LIGHT_TEXT),
                    )],
                ));
            }
            cloud
                .spawn((
                    Text::new(""),
                    TextFont::from_font_size(style.font_size),
                    TextColor(style.text),
                    Pickable::IGNORE,
                ))
                .with_children(|text| {
                    text.spawn((
                        TextSpan::new(who),
                        TextFont::from_font_size(style.font_size).with_font_weight(uikit::BOLD),
                        TextColor(style.name),
                    ));
                    text.spawn((
                        TextSpan::new(what),
                        TextFont::from_font_size(style.font_size).with_font_weight(FontWeight(
                            if chat.kind == SaidKind::Shout {
                                800
                            } else {
                                600
                            },
                        )),
                        TextColor(style.text),
                    ));
                });
            if style.dots {
                // Two thought dots, the small one nearest the speaker.
                for (size, x, y) in [(10.0, -2.0, 2.0), (6.0, 6.0, 12.0)] {
                    cloud.spawn((
                        Tail,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            bottom: Val::Px(-y - size),
                            margin: UiRect::left(Val::Px(x - size / 2.0)),
                            width: Val::Px(size),
                            height: Val::Px(size),
                            border_radius: if round {
                                BorderRadius::MAX
                            } else {
                                BorderRadius::ZERO
                            },
                            ..default()
                        },
                        BackgroundColor(style.background),
                        Outline::new(Val::Px(2.0), Val::Px(-2.0), style.rim),
                        Visibility::Hidden,
                        Pickable::IGNORE,
                    ));
                }
            } else if let Some(tails) = tails.as_deref() {
                let inset = style.rim_width;
                for (image, size, colour, top) in [
                    (&tails.ink, TAIL_SIZE, style.rim, 0.0),
                    (&tails.fill, TAIL_FILL, style.background, -inset - 0.5),
                ] {
                    cloud.spawn((
                        Tail,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(0.0),
                            bottom: Val::Px(top - size.y as f32 + inset),
                            margin: UiRect::left(Val::Px(-(size.x as f32) / 2.0)),
                            width: Val::Px(size.x as f32),
                            height: Val::Px(size.y as f32),
                            ..default()
                        },
                        ImageNode::new(image.clone()).with_color(colour),
                        Visibility::Hidden,
                        Pickable::IGNORE,
                    ));
                }
            }
        });
    }
}

/// The name part and the text part of a balloon: `name` says `text`,
/// shouted, thought, announced, or whispered to the player named `to`.
pub fn balloon_parts(name: &str, text: &str, kind: SaidKind, to: Option<&str>) -> (String, String) {
    match (kind, to) {
        (SaidKind::Whisper(_), Some(to)) if !to.is_empty() => (
            format!("{} ", tekst!(BallonFluistertNaarNaam, name, to)),
            text.to_owned(),
        ),
        (SaidKind::Whisper(_), _) => (
            format!("{} ", tekst!(BallonFluistertNaam, name)),
            text.to_owned(),
        ),
        (SaidKind::Shout, _) => (format!("{name}: "), text.to_uppercase()),
        (SaidKind::Think, _) => (
            format!("{} ", tekst!(BallonDenktNaam, name)),
            text.to_owned(),
        ),
        _ => (format!("{name}: "), text.to_owned()),
    }
}

/// The whole text of a balloon in words, as a screen reader or a test
/// reads it.
pub fn balloon_text(name: &str, text: &str, kind: SaidKind, to: Option<&str>) -> String {
    match (kind, to) {
        (SaidKind::Whisper(_), Some("") | None) => tekst!(Fluistert, name, text),
        (SaidKind::Whisper(_), Some(to)) => tekst!(BallonFluistertTegen, name, to, text),
        (SaidKind::Shout, _) => format!("{name}: {}", text.to_uppercase()),
        (SaidKind::Think, _) => tekst!(BallonDenkt, name, text),
        _ => format!("{name}: {text}"),
    }
}

/// How far each cloud has to rise above its speaker: the newest stays
/// lowest, every older one goes above the ones that came after it.
/// `heights` are the heights of the clouds from new to old.
pub fn cloud_rises(heights: &[f32]) -> Vec<f32> {
    let mut rise = TAIL_ROOM;
    heights
        .iter()
        .map(|h| {
            let mine = rise;
            rise += h + CLOUD_GAP;
            mine
        })
        .collect()
}

/// Where a cloud of `width` goes across a screen of `screen` width, with its
/// speaker at `x`: centred over the speaker, but never off the screen.
pub fn cloud_left(x: f32, width: f32, screen: f32) -> f32 {
    let max = (screen - width - CLOUD_MARGIN).max(CLOUD_MARGIN);
    (x - width / 2.0).clamp(CLOUD_MARGIN, max)
}

fn age_balloons(
    mut commands: Commands,
    time: Res<Time>,
    mut steps: ResMut<ChatSteps>,
    mut balloons: Query<(Entity, &mut Balloon)>,
) {
    let dt = time.delta_secs();
    steps.tick(dt);
    for (entity, mut balloon) in &mut balloons {
        balloon.age += dt;
        if balloon.age >= BALLOON_SECONDS {
            commands.entity(entity).despawn();
        }
    }
}

/// Puts every cloud above its speaker on the screen, stacked: a new cloud
/// pushes the older ones up, and every step of [`ChatSteps`] takes them all
/// up a little further. A cloud that has left the top of the screen goes.
/// Only the lowest cloud shows its tail.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn place_balloons(
    mut commands: Commands,
    time: Res<Time>,
    steps: Res<ChatSteps>,
    cameras: Query<(&Camera, &GlobalTransform), WorldCamera>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    mut balloons: Query<(
        Entity,
        &mut Balloon,
        &mut Node,
        &ComputedNode,
        &mut Visibility,
    )>,
    children: Query<&Children>,
    mut tails: Query<(&mut Visibility, &mut Node), (With<Tail>, Without<Balloon>)>,
) {
    let (Ok((camera, at)), Ok(window)) = (cameras.single(), windows.single()) else {
        return;
    };
    let scale = scale.map_or(1.0, |s| s.0).max(0.01);
    let screen = window.width() / scale;
    let mut order: Vec<_> = balloons.iter_mut().collect();
    order.sort_by(|a, b| a.1.age.total_cmp(&b.1.age));
    let sizes: Vec<Vec2> = order
        .iter()
        .map(|(.., computed, _)| computed.size() * computed.inverse_scale_factor())
        .collect();
    let heights: Vec<f32> = sizes.iter().map(|s| s.y).collect();
    let rises = cloud_rises(&heights);
    let blend = (SLIDE_SPEED * time.delta_secs()).min(1.0);
    for (i, (entity, balloon, node, _, visibility)) in order.iter_mut().enumerate() {
        let Ok(spot) = camera.world_to_viewport(at, balloon.anchor) else {
            continue;
        };
        let spot = spot / scale;
        let size = sizes[i];
        if size.x <= 0.0 {
            // Not laid out yet: next frame.
            continue;
        }
        let target = cloud_rise(rises[i], steps.count.wrapping_sub(balloon.born));
        if balloon.placed {
            balloon.rise += (target - balloon.rise) * blend;
        } else {
            balloon.rise = target;
            balloon.placed = true;
            **visibility = Visibility::Inherited;
        }
        let left = cloud_left(spot.x, size.x, screen);
        let top = spot.y - balloon.rise - size.y;
        if top + size.y < 0.0 {
            // Gone off the top of the screen.
            commands.entity(*entity).despawn();
            continue;
        }
        let px = |v: f32| Val::Px(v.round());
        if node.left != px(left) {
            node.left = px(left);
        }
        if node.top != px(top) {
            node.top = px(top);
        }
        // The tail points at the speaker, also when the cloud had to move
        // aside at the edge of the screen.
        // Once it has gone a step up, it no longer points at anyone.
        let lowest = i == 0 && steps.count == balloon.born;
        let edge = (size.x / 2.0 - 14.0).max(0.0);
        let shift = (spot.x - (left + size.x / 2.0)).clamp(-edge, edge);
        for part in children.iter_descendants(*entity) {
            if let Ok((mut shown, mut tail)) = tails.get_mut(part) {
                shown.set_if_neq(if lowest {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                let at = px(size.x / 2.0 + shift);
                if tail.left != at {
                    tail.left = at;
                }
            }
        }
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
        let say = SaidKind::Say;
        let whisper = SaidKind::Whisper(2);
        assert_eq!(balloon_text("Mira", "hoi", say, None), "Mira: hoi");
        assert_eq!(
            balloon_text("Mira", "hoi", SaidKind::Shout, None),
            "Mira: HOI"
        );
        assert_eq!(
            balloon_text("Mira", "hoi", whisper, Some("Noor")),
            "Mira fluistert tegen Noor: hoi"
        );
        assert_eq!(
            balloon_text("Mira", "hoi", whisper, Some("")),
            "Mira fluistert: hoi"
        );
        assert_eq!(
            balloon_text("Mira", "taart?", SaidKind::Think, None),
            "Mira denkt: taart?"
        );
        assert_eq!(
            balloon_parts("Mira", "hoi", whisper, Some("Noor")),
            ("Mira » Noor: ".to_owned(), "hoi".to_owned())
        );
        assert_eq!(
            balloon_parts("Mira", "hoi", SaidKind::Shout, None),
            ("Mira: ".to_owned(), "HOI".to_owned())
        );
    }

    #[test]
    fn think_and_announce_are_commands_and_not_gestures() {
        assert_eq!(
            chat_command("/denk zou er taart zijn?"),
            Some((ChatMode::Think, "zou er taart zijn?"))
        );
        assert_eq!(
            chat_command(" /Omroep  Het zwembad sluit "),
            Some((ChatMode::Announce, "Het zwembad sluit"))
        );
        assert_eq!(chat_command("/denk"), None);
        assert_eq!(chat_command("/denk   "), None);
        assert_eq!(chat_command("/zwaai hoi"), None);
        assert_eq!(chat_command("denk hoi"), None);
        assert_eq!(gesture_command("/denk hoi"), None);
        assert_eq!(gesture_command("/omroep hoi"), None);
    }

    #[test]
    fn every_kind_of_cloud_reads_well() {
        let body = palette::BODY_COLOURS[0];
        let kinds = [
            SaidKind::Say,
            SaidKind::Shout,
            SaidKind::Whisper(2),
            SaidKind::Think,
            SaidKind::Announce,
        ];
        for kind in kinds {
            let style = cloud_style(kind, body);
            assert!(
                contrast(style.text, style.background) >= 4.5,
                "{kind:?}: text on its cloud"
            );
            assert!(
                contrast(style.name, style.background) >= 4.5,
                "{kind:?}: the name on its cloud"
            );
        }
        // Each kind looks different from the others.
        for (i, a) in kinds.iter().enumerate() {
            for b in &kinds[i + 1..] {
                assert_ne!(cloud_style(*a, body), cloud_style(*b, body));
            }
        }
        // Thoughts have dots, the rest a tail.
        assert!(cloud_style(SaidKind::Think, body).dots);
        assert!(!cloud_style(SaidKind::Say, body).dots);
        // Every body colour gives a readable cloud.
        for body in palette::BODY_COLOURS {
            for kind in [SaidKind::Say, SaidKind::Shout] {
                let style = cloud_style(kind, body);
                assert!(contrast(style.text, style.background) >= 4.5, "{body:?}");
            }
        }
    }

    /// Contrast ratio of two colours (WCAG), from 1 to 21.
    fn contrast(a: Color, b: Color) -> f32 {
        let lum = |c: Color| {
            let c = c.to_linear();
            0.2126 * c.red + 0.7152 * c.green + 0.0722 * c.blue
        };
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn newer_clouds_push_older_ones_up() {
        // The newest sits just above its tail; each older one above the
        // clouds that came after it.
        assert_eq!(cloud_rises(&[]), Vec::<f32>::new());
        assert_eq!(cloud_rises(&[30.0]), vec![TAIL_ROOM]);
        assert_eq!(
            cloud_rises(&[30.0, 50.0, 20.0]),
            vec![
                TAIL_ROOM,
                TAIL_ROOM + 30.0 + CLOUD_GAP,
                TAIL_ROOM + 80.0 + 2.0 * CLOUD_GAP
            ]
        );
    }

    #[test]
    fn clouds_stay_on_the_screen() {
        // Centred over the speaker where there is room.
        assert_eq!(cloud_left(200.0, 100.0, 400.0), 150.0);
        // Pushed in at both edges.
        assert_eq!(cloud_left(10.0, 100.0, 400.0), CLOUD_MARGIN);
        assert_eq!(
            cloud_left(395.0, 100.0, 400.0),
            400.0 - 100.0 - CLOUD_MARGIN
        );
        // Wider than the screen: from the left edge.
        assert_eq!(cloud_left(100.0, 500.0, 300.0), CLOUD_MARGIN);
    }

    #[test]
    fn a_tail_is_a_stepped_triangle() {
        let pixels = tail_pixels(UVec2::new(4, 2));
        assert_eq!(
            pixels,
            vec![true, true, true, true, false, true, true, false]
        );
        let big = tail_pixels(TAIL_SIZE);
        // Full at the top, narrow at the point.
        let row = |y: u32| {
            big[(y * TAIL_SIZE.x) as usize..((y + 1) * TAIL_SIZE.x) as usize]
                .iter()
                .filter(|p| **p)
                .count()
        };
        assert_eq!(row(0), TAIL_SIZE.x as usize);
        assert!(row(TAIL_SIZE.y - 1) <= 4);
        assert!((0..TAIL_SIZE.y - 1).all(|y| row(y) >= row(y + 1)));
    }

    #[test]
    fn the_cursor_blinks() {
        assert!(caret_visible(0.0));
        assert!(!caret_visible(CARET_BLINK + 0.01));
        assert!(caret_visible(2.0 * CARET_BLINK + 0.01));
    }

    #[test]
    fn clouds_go_up_step_by_step() {
        let mut steps = ChatSteps::default();
        steps.tick(STEP_SECONDS - 0.1);
        assert_eq!(steps.count, 0);
        steps.tick(0.2);
        assert_eq!(steps.count, 1);
        // A new line makes the next step wait the whole time again.
        steps.tick(STEP_SECONDS - 0.5);
        steps.restart();
        steps.tick(STEP_SECONDS - 0.1);
        assert_eq!(steps.count, 1);
        steps.tick(2.0 * STEP_SECONDS);
        assert_eq!(steps.count, 3);
        assert_eq!(cloud_rise(10.0, 0), 10.0);
        assert_eq!(cloud_rise(10.0, 2), 10.0 + 2.0 * STEP_HEIGHT);
    }
}
