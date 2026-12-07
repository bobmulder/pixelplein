//! Offline mode: the client runs its own [`Room`] without a server (design
//! 3.7). A click on a tile plans a route with the world crate's A*, and the
//! room moves the avatar one tile every [`TICK_SECONDS`], just like the
//! server does. Start it with `--offline` (native) or `?offline` (browser).

use std::time::Duration;

use bevy::prelude::*;
use pixelplein_protocol::GestureKind;
use pixelplein_world::{Room, RoomLayout, Step, TilePos};

use crate::input::TileClicked;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarRestyled, AvatarStepped, ChatSaid, ChatTyped,
    CurrentRoom, GestureChosen, LookChosen, MyLook,
};

pub use crate::room::TICK_SECONDS;

/// Id of the player's own avatar in the local room.
pub const PLAYER: u32 = 1;

/// The plek the offline client opens: a square with the door in the left
/// wall, a raised stage with a step up at the back right and a hole in the
/// floor to walk around. Drawn for Pixelplein.
pub const DEMO_LAYOUT: &str = "\
00000000011
00000000122
00000000122
00000000000
d0000000000
0000xx00000
0000xx00000
00000000000
00000000000
";

/// The room the client simulates on its own.
#[derive(Resource)]
pub struct LocalRoom {
    pub room: Room<u32>,
}

impl LocalRoom {
    /// A room from `layout` with the player standing on the door.
    pub fn new(layout: RoomLayout) -> Self {
        let mut room = Room::new(layout);
        // A fresh room is empty, so adding the player cannot fail.
        let _ = room.add_avatar(PLAYER);
        Self { room }
    }

    /// The demo plek from [`DEMO_LAYOUT`].
    pub fn demo() -> Self {
        match RoomLayout::parse(DEMO_LAYOUT) {
            Ok(layout) => Self::new(layout),
            // Covered by a unit test; never happens at run time.
            Err(err) => panic!("demo layout is invalid: {err}"),
        }
    }
}

/// Name of the player in the offline room.
pub const PLAYER_NAME: &str = "Jij";

#[derive(Resource)]
struct RoomTick(Timer);

/// Runs the local room: walks on clicks, ticks every [`TICK_SECONDS`].
pub struct OfflinePlugin;

impl Plugin for OfflinePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<LocalRoom>() {
            app.insert_resource(LocalRoom::demo());
        }
        room::register(app);
        app.add_message::<TileClicked>()
            .insert_resource(RoomTick(Timer::from_seconds(
                TICK_SECONDS,
                TimerMode::Repeating,
            )))
            .add_systems(PreStartup, show_room)
            .add_systems(
                Update,
                ((walk_on_click, tick_room).chain(), echo_chat, echo_looks)
                    .in_set(room::RoomSystems::Sources),
            );
    }
}

/// Puts the local room on screen with the player in it.
fn show_room(
    local: Res<LocalRoom>,
    look: Res<MyLook>,
    mut current: ResMut<CurrentRoom>,
    mut appeared: MessageWriter<AvatarAppeared>,
) {
    *current = CurrentRoom::new("Proefplek", local.room.layout().clone());
    current.own = Some(PLAYER);
    for (id, avatar) in local.room.avatars() {
        appeared.write(AvatarAppeared {
            id,
            name: PLAYER_NAME.to_owned(),
            pos: avatar.pos(),
            z: avatar.z(),
            appearance: look.0,
            gesture: None,
        });
    }
}

/// Without a server, the player's chat appears straight away.
fn echo_chat(mut typed: MessageReader<ChatTyped>, mut said: MessageWriter<ChatSaid>) {
    for ChatTyped(text) in typed.read() {
        said.write(ChatSaid {
            from: PLAYER,
            text: text.clone(),
            loud: false,
            quiet: false,
        });
    }
}

/// Without a server, looks and gestures apply straight away.
fn echo_looks(
    mut looks: MessageReader<LookChosen>,
    mut gestures: MessageReader<GestureChosen>,
    mut restyled: MessageWriter<AvatarRestyled>,
    mut gestured: MessageWriter<AvatarGestured>,
    mut local: ResMut<LocalRoom>,
) {
    for LookChosen(appearance) in looks.read() {
        restyled.write(AvatarRestyled {
            id: PLAYER,
            appearance: *appearance,
        });
    }
    for GestureChosen(kind) in gestures.read() {
        if matches!(kind, GestureKind::Dance | GestureKind::Sit) {
            let _ = local.room.stop(PLAYER);
        }
        gestured.write(AvatarGestured {
            id: PLAYER,
            kind: Some(*kind),
        });
    }
}

fn walk_on_click(
    mut clicks: MessageReader<TileClicked>,
    mut local: ResMut<LocalRoom>,
    mut tick: ResMut<RoomTick>,
    mut gestured: MessageWriter<AvatarGestured>,
) {
    let Some(TileClicked(goal)) = clicks.read().last().copied() else {
        return;
    };
    let was_walking = local
        .room
        .avatar(PLAYER)
        .is_some_and(|avatar| avatar.is_walking());
    let walk = local.room.walk_to(PLAYER, goal);
    if walk.is_ok() {
        // Walking ends sitting or dancing, as on the server.
        gestured.write(AvatarGestured {
            id: PLAYER,
            kind: None,
        });
    }
    match walk {
        Ok(steps) if steps > 0 && !was_walking => {
            // Take the first step right away instead of waiting up to a tick.
            let duration = tick.0.duration();
            tick.0
                .set_elapsed(duration.saturating_sub(Duration::from_millis(1)));
        }
        Ok(_) => {}
        Err(err) => debug!("no walk to {goal}: {err}"),
    }
}

fn tick_room(
    time: Res<Time>,
    mut tick: ResMut<RoomTick>,
    mut local: ResMut<LocalRoom>,
    mut stepped: MessageWriter<AvatarStepped>,
) {
    tick.0.tick(time.delta());
    for _ in 0..tick.0.times_finished_this_tick() {
        stepped.write_batch(
            local
                .room
                .tick()
                .into_iter()
                .map(|step: Step<u32>| AvatarStepped {
                    id: step.id,
                    to: step.to,
                    z: step.z,
                }),
        );
    }
}

/// The player's tile, for tests and the camera.
pub fn player_tile(local: &LocalRoom) -> Option<TilePos> {
    local.room.avatar(PLAYER).map(|a| a.pos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_layout_is_valid() {
        let layout = RoomLayout::parse(DEMO_LAYOUT).expect("demo layout parses");
        assert_eq!(layout.door(), TilePos::new(0, 4));
        assert_eq!(layout.height(TilePos::new(10, 1)), Some(4));
        assert!(!layout.is_tile(TilePos::new(4, 5)));
    }

    #[test]
    fn player_starts_on_the_door() {
        let local = LocalRoom::demo();
        assert_eq!(player_tile(&local), Some(TilePos::new(0, 4)));
    }
}
