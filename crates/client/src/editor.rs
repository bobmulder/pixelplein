//! The look editor (design M6) and the actions menu. A button
//! "Uiterlijk" at the bottom left opens a panel to change skin, body
//! colour, pattern, hat and eyes. The button "Acties" next to it opens a
//! panel with every gesture: waving, dancing, sitting, jumping, clapping,
//! pointing, the faces and sleeping. The chat knows them too, as `/zwaai`
//! and so on ([`crate::chat::gesture_command`]).
//!
//! A change shows on the player's own avatar at once. The new look goes to
//! the server ([`LookChosen`]) a moment after the last click, so clicking
//! through the colours sends one message, not ten. In the browser the look
//! is also saved, so it is still there next time.

use bevy::prelude::*;
use pixelplein_protocol::{Appearance, BODY_COLOURS, Eyes, GestureKind, Hat, Pattern, SKIN_TONES};

use crate::palette;
use crate::room::{self, CurrentRoom, GestureChosen, LookChosen, MyLook};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Seconds without clicks before a new look is sent.
pub const SEND_DELAY: f32 = 0.35;

/// One property of the look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Skin,
    Body,
    Pattern,
    Hat,
    Eyes,
}

impl Field {
    pub const ALL: [Self; 5] = [Self::Skin, Self::Body, Self::Pattern, Self::Hat, Self::Eyes];

    /// The label in the editor.
    pub fn label(self) -> &'static str {
        match self {
            Self::Skin => Tekst::Huid.tekst(),
            Self::Body => Tekst::Lijf.tekst(),
            Self::Pattern => Tekst::Patroon.tekst(),
            Self::Hat => Tekst::Hoofd.tekst(),
            Self::Eyes => Tekst::Ogen.tekst(),
        }
    }
}

/// `appearance` with `field` moved `delta` choices on, wrapping around.
pub fn step(appearance: Appearance, field: Field, delta: i32) -> Appearance {
    fn wrap(index: usize, len: usize, delta: i32) -> usize {
        (index as i64 + i64::from(delta)).rem_euclid(len as i64) as usize
    }
    let mut next = appearance;
    match field {
        Field::Skin => {
            next.skin = wrap(usize::from(appearance.skin), usize::from(SKIN_TONES), delta) as u8;
        }
        Field::Body => {
            next.body = wrap(
                usize::from(appearance.body),
                usize::from(BODY_COLOURS),
                delta,
            ) as u8;
        }
        Field::Pattern => {
            let at = Pattern::ALL.iter().position(|p| *p == appearance.pattern);
            next.pattern = Pattern::ALL[wrap(at.unwrap_or(0), Pattern::ALL.len(), delta)];
        }
        Field::Hat => {
            let at = Hat::ALL.iter().position(|h| *h == appearance.hat);
            next.hat = Hat::ALL[wrap(at.unwrap_or(0), Hat::ALL.len(), delta)];
        }
        Field::Eyes => {
            let at = Eyes::ALL.iter().position(|e| *e == appearance.eyes);
            next.eyes = Eyes::ALL[wrap(at.unwrap_or(0), Eyes::ALL.len(), delta)];
        }
    }
    next
}

/// What the editor shows as the current choice for `field`.
pub fn value_name(appearance: &Appearance, field: Field) -> String {
    match field {
        Field::Skin => tekst!(Tint, n = appearance.skin + 1),
        Field::Body => palette::BODY_NAMES
            .get(usize::from(appearance.body))
            .map_or("?", |name| name.tekst())
            .to_owned(),
        Field::Pattern => match appearance.pattern {
            Pattern::Plain => Tekst::Effen.tekst(),
            Pattern::Stripes => Tekst::Strepen.tekst(),
            Pattern::Dots => Tekst::Stippen.tekst(),
        }
        .to_owned(),
        Field::Hat => match appearance.hat {
            Hat::None => Tekst::Niets.tekst(),
            Hat::Cap => Tekst::Pet.tekst(),
            Hat::Beanie => Tekst::Muts.tekst(),
            Hat::Crown => Tekst::Kroontje.tekst(),
            Hat::Headphones => Tekst::Koptelefoon.tekst(),
        }
        .to_owned(),
        Field::Eyes => match appearance.eyes {
            Eyes::Dots => Tekst::Stipjes.tekst(),
            Eyes::Round => Tekst::Rond.tekst(),
            Eyes::Sleepy => Tekst::Slaperig.tekst(),
            Eyes::Happy => Tekst::Blij.tekst(),
        }
        .to_owned(),
    }
}

/// What a button in the editor does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorButton {
    Toggle,
    /// Opens and closes the actions menu.
    Actions,
    Previous(Field),
    Next(Field),
    Gesture(GestureKind),
}

/// The panel that opens and closes.
#[derive(Component)]
struct EditorPanel;

/// The actions menu.
#[derive(Component)]
struct ActionsPanel;

/// The label of `kind` on its button in the actions menu.
pub fn gesture_label(kind: GestureKind) -> &'static str {
    match kind {
        GestureKind::Wave => Tekst::Zwaai,
        GestureKind::Dance => Tekst::Dans,
        GestureKind::Sit => Tekst::Zit,
        GestureKind::Jump => Tekst::Spring,
        GestureKind::Clap => Tekst::Klap,
        GestureKind::Point => Tekst::Wijs,
        GestureKind::Laugh => Tekst::Lach,
        GestureKind::Wink => Tekst::Knipoog,
        GestureKind::Surprised => Tekst::Verbaasd,
        GestureKind::Sad => Tekst::Verdrietig,
        GestureKind::Angry => Tekst::Boos,
        GestureKind::Sleep => Tekst::Slaap,
        GestureKind::Throw => Tekst::Gooi,
        GestureKind::Punch => Tekst::Stoot,
    }
    .tekst()
}

/// Buttons in one row of the actions menu.
const ACTION_COLUMNS: usize = 3;
/// Width of a button in the actions menu.
const ACTION_WIDTH: f32 = 92.0;

/// The text that shows the current choice of a field.
#[derive(Component)]
struct FieldValue(Field);

/// A look waiting to be sent, with the time since the last change.
#[derive(Resource, Default)]
struct PendingLook(Option<f32>);

/// The editor panel and its button.
pub struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.init_resource::<PendingLook>()
            .add_systems(Startup, spawn_editor)
            .add_systems(
                Update,
                (press_buttons, colour_tools, send_when_settled, show_values)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            );
    }
}

fn button(label: &str, action: EditorButton, width: f32) -> impl Bundle {
    (
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(28.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        crate::uikit::Look::Button,
        children![(
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(palette::PANEL_TEXT),
        )],
    )
}

fn spawn_editor(
    mut commands: Commands,
    look: Res<MyLook>,
    bars: Option<Res<crate::uikit::Toolbars>>,
) {
    use crate::uikit::{Bar, PixelIcon, slot, spawn_tool};
    for (action, icon, place, label) in [
        (
            EditorButton::Toggle,
            PixelIcon::Uiterlijk,
            slot::UITERLIJK,
            Tekst::Uiterlijk.tekst(),
        ),
        (
            EditorButton::Actions,
            PixelIcon::Ster,
            slot::ACTIES,
            Tekst::Acties.tekst(),
        ),
    ] {
        let tool = spawn_tool(
            &mut commands,
            bars.as_deref(),
            Bar::Bottom,
            place,
            icon,
            action,
        );
        commands.entity(tool).with_child((
            Text::new(label),
            TextFont::from_font_size(14.0),
            TextColor(palette::PANEL_TEXT),
        ));
    }
    // The editor and the actions menu, just above the werkbalk.
    commands
        .spawn((Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            bottom: Val::Px(crate::uikit::ABOVE_TOOLBAR),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexStart,
            row_gap: Val::Px(8.0),
            ..default()
        },))
        .with_children(|column| {
            column
                .spawn((
                    EditorPanel,
                    Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    crate::uikit::Look::Panel,
                ))
                .with_children(|panel| {
                    for field in Field::ALL {
                        panel
                            .spawn(Node {
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|row| {
                                row.spawn((
                                    Text::new(field.label()),
                                    TextFont::from_font_size(14.0),
                                    TextColor(palette::PANEL_HINT),
                                    Node {
                                        width: Val::Px(64.0),
                                        ..default()
                                    },
                                ));
                                row.spawn(button("<", EditorButton::Previous(field), 28.0));
                                row.spawn((
                                    FieldValue(field),
                                    Text::new(value_name(&look.0, field)),
                                    TextFont::from_font_size(14.0),
                                    TextColor(palette::PANEL_TEXT),
                                    TextLayout::justify(Justify::Center),
                                    Node {
                                        width: Val::Px(104.0),
                                        ..default()
                                    },
                                ));
                                row.spawn(button(">", EditorButton::Next(field), 28.0));
                            });
                    }
                });
            column
                .spawn((
                    ActionsPanel,
                    Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(12.0)),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    let gap = 6.0;
                    let width = ACTION_COLUMNS as f32 * (ACTION_WIDTH + gap) - gap;
                    panel
                        .spawn(Node {
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(gap),
                            row_gap: Val::Px(gap),
                            width: Val::Px(width),
                            ..default()
                        })
                        .with_children(|grid| {
                            for kind in GestureKind::ALL {
                                grid.spawn(button(
                                    gesture_label(kind),
                                    EditorButton::Gesture(kind),
                                    ACTION_WIDTH,
                                ));
                            }
                        });
                    panel.spawn((
                        Text::new(Tekst::ActiesHint.tekst()),
                        TextFont::from_font_size(12.0),
                        TextColor(palette::PANEL_HINT),
                        Node {
                            width: Val::Px(width),
                            ..default()
                        },
                    ));
                });
        });
}

/// The look editor and the actions menu, and which of the two each is.
type Panels<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, Has<ActionsPanel>),
    Or<(With<EditorPanel>, With<ActionsPanel>)>,
>;

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&EditorButton>,
    mut panels: Panels,
    mut look: ResMut<MyLook>,
    mut pending: ResMut<PendingLook>,
    current: Res<CurrentRoom>,
    mut gestures: MessageWriter<GestureChosen>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        match *action {
            EditorButton::Toggle | EditorButton::Actions => {
                // One of the two panels at a time.
                let actions = *action == EditorButton::Actions;
                for (mut node, is_actions) in &mut panels {
                    node.display = if is_actions == actions && node.display == Display::None {
                        Display::Flex
                    } else {
                        Display::None
                    };
                }
            }
            EditorButton::Previous(field) => {
                look.0 = step(look.0, field, -1);
                pending.0 = Some(0.0);
            }
            EditorButton::Next(field) => {
                look.0 = step(look.0, field, 1);
                pending.0 = Some(0.0);
            }
            EditorButton::Gesture(kind) => {
                if current.own.is_some() {
                    gestures.write(GestureChosen(kind));
                }
            }
        }
    }
}

/// The tool of the open panel lights up.
#[allow(clippy::type_complexity)]
fn colour_tools(
    panels: Query<(&Node, Has<ActionsPanel>), Or<(With<EditorPanel>, With<ActionsPanel>)>>,
    mut tools: Query<(&EditorButton, &mut crate::uikit::On)>,
) {
    let open = |actions: bool| {
        panels
            .iter()
            .any(|(node, is_actions)| is_actions == actions && node.display != Display::None)
    };
    for (action, mut on) in &mut tools {
        let active = match action {
            EditorButton::Toggle => open(false),
            EditorButton::Actions => open(true),
            _ => continue,
        };
        on.set_if_neq(crate::uikit::On(active));
    }
}

fn send_when_settled(
    time: Res<Time>,
    look: Res<MyLook>,
    mut pending: ResMut<PendingLook>,
    mut chosen: MessageWriter<LookChosen>,
) {
    let Some(idle) = pending.0.as_mut() else {
        return;
    };
    *idle += time.delta_secs();
    if *idle >= SEND_DELAY {
        pending.0 = None;
        chosen.write(LookChosen(look.0));
        crate::storage::save_look(&look.0);
    }
}

fn show_values(look: Res<MyLook>, mut values: Query<(&FieldValue, &mut Text)>) {
    if !look.is_changed() {
        return;
    }
    for (value, mut text) in &mut values {
        text.0 = value_name(&look.0, value.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_wraps_around() {
        let start = Appearance::default();
        assert_eq!(step(start, Field::Body, -1).body, BODY_COLOURS - 1);
        assert_eq!(step(start, Field::Skin, 1).skin, 1);
        assert_eq!(step(start, Field::Hat, -1).hat, Hat::Headphones);
        assert_eq!(step(start, Field::Pattern, 3).pattern, Pattern::Plain);
        assert_eq!(step(start, Field::Eyes, 1).eyes, Eyes::Round);
        // Every step stays valid.
        let mut look = start;
        for i in 0..50 {
            look = step(look, Field::ALL[i % 5], if i % 3 == 0 { -1 } else { 1 });
            assert!(look.is_valid());
        }
    }

    #[test]
    fn every_gesture_has_a_button() {
        let labels: std::collections::HashSet<_> =
            GestureKind::ALL.iter().map(|&k| gesture_label(k)).collect();
        assert_eq!(labels.len(), GestureKind::ALL.len());
        for label in labels {
            assert!(label.is_ascii(), "{label} needs a character the font lacks");
        }
    }

    #[test]
    fn every_choice_has_a_name() {
        for field in Field::ALL {
            let mut look = Appearance::default();
            let mut names = std::collections::HashSet::new();
            for _ in 0..12 {
                let name = value_name(&look, field);
                assert!(!name.is_empty() && name != "?", "{field:?}");
                assert!(name.is_ascii(), "{name} needs a character the font lacks");
                names.insert(name);
                look = step(look, field, 1);
            }
            assert!(names.len() >= 3, "{field:?}");
        }
    }
}
