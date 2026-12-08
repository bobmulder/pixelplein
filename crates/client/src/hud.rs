//! The status line at the top of the screen: the connection, the plek and
//! how many are there.

use bevy::prelude::*;

use crate::avatar::AvatarView;
use crate::palette;
use crate::room::{self, CurrentRoom, StatusLine};
use pixelplein_tekst::{Tekst, tekst};

/// Shows [`StatusLine`] with the plek's name and the number of avatars.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_systems(Startup, spawn_status)
            .add_systems(Update, show_status);
    }
}

#[derive(Component)]
struct StatusText;

/// The text of the status line.
pub fn status_text(status: &str, room: &str, present: usize) -> String {
    let mut parts = Vec::new();
    if !status.is_empty() {
        parts.push(status.to_owned());
    }
    if !room.is_empty() {
        parts.push(room.to_owned());
        parts.push(match present {
            1 => Tekst::EenAanwezig.tekst().to_owned(),
            n => tekst!(Aanwezig, n),
        });
    }
    parts.join("  |  ")
}

fn spawn_status(mut commands: Commands) {
    commands
        .spawn((
            // On a phone: at the bottom, above the chat bar.
            crate::mobiel::Verschuif::bottom(crate::mobiel::STATUS_BOTTOM_COMPACT),
            // Under the panels, which on a phone can reach this far down,
            // and out of sight when one does.
            GlobalZIndex(-1),
            crate::mobiel::StepsAside,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Px(12.0),
                // On a phone the line wraps instead of running off screen.
                max_width: Val::Percent(94.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                border_radius: BorderRadius::all(Val::Px(12.0)),
                ..default()
            },
            BackgroundColor(palette::PANEL),
        ))
        .with_children(|panel| {
            panel.spawn((
                StatusText,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextColor(palette::PANEL_TEXT),
            ));
        });
}

fn show_status(
    status: Res<StatusLine>,
    current: Res<CurrentRoom>,
    avatars: Query<(), With<AvatarView>>,
    mut texts: Query<&mut Text, With<StatusText>>,
) {
    let line = status_text(&status.0, &current.name, avatars.iter().count());
    for mut text in &mut texts {
        if text.0 != line {
            text.0.clone_from(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_reads_well() {
        assert_eq!(status_text("Verbinden...", "", 0), "Verbinden...");
        assert_eq!(
            status_text("Je bent binnen als Mira", "Het Plein", 3),
            "Je bent binnen als Mira  |  Het Plein  |  3 aanwezig"
        );
        assert_eq!(status_text("", "Proefplek", 1), "Proefplek  |  1 aanwezig");
    }
}
