//! Offline mode: the client runs its own [`Room`] without a server (design
//! 3.7). A click on a tile plans a route with the world crate's A*, and the
//! room walks the avatar in parts of [`TICK_SECONDS`], just like the
//! server does: a straight step in one tick, a diagonal one a bit longer.
//! Start it with `--offline` (native) or `?offline` (browser).
//! The offline plek has some spul, and the player may build in it.

use std::time::Duration;

use bevy::prelude::*;
use std::collections::BTreeMap;

use pixelplein_protocol::{GestureKind, Interaction, ItemId, ItemState, place_error_text};
use pixelplein_world::{PlaceError, Room, RoomLayout, Step, TilePos};

use crate::input::TileClicked;
use crate::melding::Melding;
use crate::room::{
    self, AvatarAppeared, AvatarGestured, AvatarRestyled, AvatarStepped, BuildRequest, ChatSaid,
    ChatTyped, CurrentRoom, GestureChosen, LookChosen, MyLook, RoomSpul,
};
use crate::spul::catalogue;
use pixelplein_tekst::Tekst;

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

/// Spul in the demo plek: catalogue key, tile and rotation.
pub const DEMO_SPUL: &[(&str, TilePos, u8)] = &[
    ("kleed", TilePos::new(1, 6), 0),
    ("tafel", TilePos::new(6, 2), 0),
    ("stoel", TilePos::new(5, 2), 6),
    ("stoel", TilePos::new(8, 3), 2),
    ("bank", TilePos::new(2, 0), 0),
    ("plant", TilePos::new(0, 0), 0),
    ("lamp", TilePos::new(8, 0), 0),
    ("dobbelsteen", TilePos::new(7, 2), 0),
];

/// The room the client simulates on its own.
#[derive(Resource)]
pub struct LocalRoom {
    pub room: Room<u32>,
    /// Catalogue key of every item, by id.
    pub defs: BTreeMap<u64, String>,
    /// What items show (design M13), by id; 0 if missing.
    pub states: BTreeMap<u64, u8>,
    next_item: u64,
    /// The player sits because it stands on a seat.
    on_seat: bool,
    /// Throws so far, for the next number the dice shows.
    throws: u32,
}

impl LocalRoom {
    /// A room from `layout` with the player standing on the door.
    pub fn new(layout: RoomLayout) -> Self {
        let mut room = Room::new(layout);
        // A fresh room is empty, so adding the player cannot fail.
        let _ = room.add_avatar(PLAYER);
        Self {
            room,
            defs: BTreeMap::new(),
            states: BTreeMap::new(),
            next_item: 1,
            on_seat: false,
            throws: 0,
        }
    }

    /// The demo plek from [`DEMO_LAYOUT`], with [`DEMO_SPUL`].
    pub fn demo() -> Self {
        let mut local = match RoomLayout::parse(DEMO_LAYOUT) {
            Ok(layout) => Self::new(layout),
            // Covered by a unit test; never happens at run time.
            Err(err) => panic!("demo layout is invalid: {err}"),
        };
        for &(def, pos, rot) in DEMO_SPUL {
            if let Err(err) = local.place(def, pos, rot) {
                warn!("demospul {def} past niet: {err}");
            }
        }
        local
    }

    /// Puts a new item down, as the server would.
    pub fn place(&mut self, def: &str, pos: TilePos, rot: u8) -> Result<ItemState, PlaceError> {
        let item = catalogue().get(def).ok_or(PlaceError::Unknown)?;
        let id = self.next_item;
        self.room.place_item(id, item.shape(), pos, rot)?;
        self.next_item += 1;
        self.defs.insert(id, item.key.clone());
        self.item(id).ok_or(PlaceError::Unknown)
    }

    /// An item as the server would describe it.
    pub fn item(&self, id: u64) -> Option<ItemState> {
        let item = self.room.furniture().get(id)?;
        Some(ItemState {
            id: ItemId(id),
            def: self.defs.get(&id)?.clone(),
            pos: item.pos,
            z: item.z,
            rot: item.rot,
            state: self.states.get(&id).copied().unwrap_or(0),
            target: None,
        })
    }

    /// Carries out a building request; returns what changed.
    pub fn build(&mut self, request: &BuildRequest) -> Result<SpulChange, PlaceError> {
        match request {
            BuildRequest::Place { def, pos, rot } => {
                self.place(def, *pos, *rot).map(SpulChange::Set)
            }
            BuildRequest::Move { id, pos, rot } => {
                self.room.move_item(*id, *pos, *rot)?;
                self.item(*id)
                    .map(SpulChange::Set)
                    .ok_or(PlaceError::Unknown)
            }
            BuildRequest::Rotate { id } => {
                let item = *self.room.furniture().get(*id).ok_or(PlaceError::Unknown)?;
                self.room.move_item(*id, item.pos, (item.rot + 2) % 8)?;
                self.item(*id)
                    .map(SpulChange::Set)
                    .ok_or(PlaceError::Unknown)
            }
            BuildRequest::Pickup { id } => {
                self.room.remove_item(*id)?;
                self.defs.remove(id);
                self.states.remove(id);
                Ok(SpulChange::Removed(*id))
            }
            BuildRequest::Use { id } => self.use_item(*id),
            // Split into single pickups by the `build` system.
            BuildRequest::PickupAll => Err(PlaceError::Unknown),
            BuildRequest::Target { .. } => Ok(SpulChange::Refused(OFFLINE_TRAVEL.tekst())),
            BuildRequest::PlaceOwned { .. } => {
                Ok(SpulChange::Refused(Tekst::ZonderServerHebGeen.tekst()))
            }
        }
    }

    /// Switches or rolls an item, as the server would; the dice shows its
    /// number at once.
    fn use_item(&mut self, id: u64) -> Result<SpulChange, PlaceError> {
        let def = self
            .defs
            .get(&id)
            .and_then(|key| catalogue().get(key))
            .ok_or(PlaceError::Unknown)?;
        let state = self.states.get(&id).copied().unwrap_or(0);
        let next = match def.interaction {
            Interaction::None => return Ok(SpulChange::Refused(Tekst::DitSpulNietsDoen.tekst())),
            // Without a server the fridge only opens and shuts.
            Interaction::Fridge | Interaction::IceCart => u8::from(state == 0),
            Interaction::Toggle
            | Interaction::Cycle(_)
            | Interaction::Play(_)
            | Interaction::Throw
            | Interaction::Punch => def.interaction.next_state(state),
            Interaction::Dice => {
                // A fixed order that looks random enough for one player.
                const ORDER: [u8; 6] = [4, 2, 6, 1, 5, 3];
                self.throws = self.throws.wrapping_add(1);
                ORDER[self.throws as usize % ORDER.len()]
            }
            Interaction::Teleport
            | Interaction::Doormat
            | Interaction::Kleedhokje
            | Interaction::Springplank
            | Interaction::Rolpad => {
                return Ok(SpulChange::Refused(OFFLINE_TRAVEL.tekst()));
            }
            Interaction::Draw => return Ok(SpulChange::Refused(Tekst::BordAlleenOnline.tekst())),
            Interaction::Bot => return Ok(SpulChange::Refused(Tekst::BotAlleenOnline.tekst())),
            Interaction::Beker => {
                return Ok(SpulChange::Refused(Tekst::BekerAlleenOnline.tekst()));
            }
            Interaction::Ijs => {
                return Ok(SpulChange::Refused(Tekst::SchaatsenAlleenOnline.tekst()));
            }
            Interaction::Bal => return Ok(SpulChange::Refused(Tekst::VoetbalAlleenOnline.tekst())),
            Interaction::Aantrekken => {
                return Ok(SpulChange::Refused(Tekst::AlleenEigenKledingAan.tekst()));
            }
        };
        self.states.insert(id, next);
        self.item(id)
            .map(SpulChange::Set)
            .ok_or(PlaceError::Unknown)
    }

    /// All spul, for the screen.
    pub fn spul(&self) -> RoomSpul {
        let items: Vec<ItemState> = self.defs.keys().filter_map(|&id| self.item(id)).collect();
        RoomSpul::from_items(&items)
    }

    /// Sits down or stands up when the player arrives on or loses a seat;
    /// returns the new gesture if it changed.
    fn update_seat(&mut self) -> Option<Option<GestureKind>> {
        let seated = self.room.is_seated(PLAYER);
        if seated != self.on_seat {
            self.on_seat = seated;
            return Some(seated.then_some(GestureKind::Sit));
        }
        None
    }
}

/// What a building request changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpulChange {
    Set(ItemState),
    Removed(u64),
    /// Nothing changed, for this reason.
    Refused(&'static str),
}

/// Why teleports and deurmatten do nothing offline.
pub const OFFLINE_TRAVEL: Tekst = Tekst::ZonderServerAnderePlek;

/// Name of the player in the offline room.
pub const PLAYER_NAME: Tekst = Tekst::Jij;

#[derive(Resource)]
struct RoomTick(Timer);

/// Runs the local room: walks on clicks, in parts of [`TICK_SECONDS`].
pub struct OfflinePlugin;

impl Plugin for OfflinePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<LocalRoom>() {
            app.insert_resource(LocalRoom::demo());
        }
        room::register(app);
        app.add_message::<TileClicked>()
            .insert_resource(RoomTick(Timer::from_seconds(
                TICK_SECONDS / f32::from(pixelplein_world::WALK_PARTS),
                TimerMode::Repeating,
            )))
            .add_systems(PreStartup, show_room)
            .add_systems(
                Update,
                (
                    (walk_on_click, tick_room).chain(),
                    echo_chat,
                    echo_looks,
                    build,
                )
                    .in_set(room::RoomSystems::Sources),
            );
    }
}

/// Puts the local room on screen with the player in it.
fn show_room(
    local: Res<LocalRoom>,
    look: Res<MyLook>,
    mut current: ResMut<CurrentRoom>,
    mut spul: ResMut<RoomSpul>,
    mut appeared: MessageWriter<AvatarAppeared>,
) {
    *current = CurrentRoom::new(Tekst::Proefplek.tekst(), local.room.layout().clone());
    current.own = Some(PLAYER);
    current.may_build = true;
    *spul = local.spul();
    for (id, avatar) in local.room.avatars() {
        appeared.write(AvatarAppeared {
            id,
            name: PLAYER_NAME.tekst().to_owned(),
            pos: avatar.pos(),
            z: avatar.z(),
            appearance: look.0,
            gesture: None,
            asleep: false,
            dir: pixelplein_protocol::Direction::South,
        });
    }
}

/// Without a server, the player's chat appears straight away.
fn echo_chat(mut typed: MessageReader<ChatTyped>, mut said: MessageWriter<ChatSaid>) {
    for ChatTyped(text) in typed.read() {
        // Shouting and thinking work offline too; whispering has nobody.
        let said_line = match crate::net::chat_message(text, |_| None) {
            Ok(pixelplein_protocol::ClientMsg::Chat { text, mode }) => ChatSaid {
                from: PLAYER,
                text,
                kind: mode.into(),
            },
            _ => ChatSaid::say(PLAYER, text.clone()),
        };
        said.write(said_line);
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
        if kind.is_lasting() || *kind == GestureKind::Sleep {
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
        local.on_seat = false;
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

/// Building without a server: the local room checks and carries it out.
fn build(
    mut requests: MessageReader<BuildRequest>,
    mut local: ResMut<LocalRoom>,
    mut spul: ResMut<RoomSpul>,
    mut meldingen: MessageWriter<Melding>,
    mut gestured: MessageWriter<AvatarGestured>,
) {
    for request in requests.read() {
        // Everything at once is one by one here, the top of each stack first.
        let requests = match request {
            BuildRequest::PickupAll => {
                let mut items: Vec<(u64, i16)> = local
                    .room
                    .furniture()
                    .iter()
                    .map(|(id, item)| (id, item.z))
                    .collect();
                items.sort_by_key(|&(id, z)| (std::cmp::Reverse(z), id));
                items
                    .into_iter()
                    .map(|(id, _)| BuildRequest::Pickup { id })
                    .collect()
            }
            other => vec![other.clone()],
        };
        for request in &requests {
            if let Some(why) = build_one(&mut local, &mut spul, request) {
                meldingen.write(Melding::let_op(why));
            }
        }
        if let Some(kind) = local.update_seat() {
            gestured.write(AvatarGestured { id: PLAYER, kind });
        }
    }
}

fn build_one(local: &mut LocalRoom, spul: &mut RoomSpul, request: &BuildRequest) -> Option<String> {
    match local.build(request) {
        Ok(SpulChange::Set(item)) => spul.set(&item),
        Ok(SpulChange::Removed(id)) => spul.remove(id),
        Ok(SpulChange::Refused(why)) => return Some(why.to_owned()),
        Err(err) => return Some(place_error_text(err).to_owned()),
    }
    None
}

fn tick_room(
    time: Res<Time>,
    mut tick: ResMut<RoomTick>,
    mut local: ResMut<LocalRoom>,
    mut stepped: MessageWriter<AvatarStepped>,
    mut gestured: MessageWriter<AvatarGestured>,
) {
    tick.0.tick(time.delta());
    for _ in 0..tick.0.times_finished_this_tick() {
        stepped.write_batch(local.room.walk_part().into_iter().map(|step: Step<u32>| {
            AvatarStepped {
                id: step.id,
                to: step.to,
                z: step.z,
                rolled: false,
            }
        }));
        if let Some(kind) = local.update_seat() {
            gestured.write(AvatarGestured { id: PLAYER, kind });
        }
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

    #[test]
    fn demo_spul_all_fits() {
        let local = LocalRoom::demo();
        assert_eq!(local.defs.len(), DEMO_SPUL.len());
        assert_eq!(local.spul().furniture.len(), DEMO_SPUL.len());
    }

    #[test]
    fn the_lamp_and_the_dice_work_offline() {
        let mut local = LocalRoom::demo();
        let find = |local: &LocalRoom, key: &str| {
            local
                .defs
                .iter()
                .find(|(_, k)| *k == key)
                .map(|(&id, _)| id)
                .expect("in the demo")
        };
        let lamp = find(&local, "lamp");
        for expected in [1, 0, 1] {
            let Ok(SpulChange::Set(item)) = local.build(&BuildRequest::Use { id: lamp }) else {
                panic!("the lamp switches");
            };
            assert_eq!(item.state, expected);
        }
        let dice = find(&local, "dobbelsteen");
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..6 {
            let Ok(SpulChange::Set(item)) = local.build(&BuildRequest::Use { id: dice }) else {
                panic!("the dice rolls");
            };
            seen.insert(item.state);
        }
        assert_eq!(seen, (1..=6).collect());
        let plant = find(&local, "plant");
        assert!(matches!(
            local.build(&BuildRequest::Use { id: plant }),
            Ok(SpulChange::Refused(_))
        ));
        assert_eq!(
            local.build(&BuildRequest::Target { id: plant, room: 1 }),
            Ok(SpulChange::Refused(OFFLINE_TRAVEL.tekst()))
        );
    }

    #[test]
    fn building_offline_follows_the_rules() {
        let mut local = LocalRoom::demo();
        let placed = local
            .build(&BuildRequest::Place {
                def: "kruk".into(),
                pos: TilePos::new(3, 3),
                rot: 0,
            })
            .expect("fits");
        let SpulChange::Set(item) = placed else {
            panic!("expected a new item");
        };
        let id = item.id.0;
        assert_eq!(
            local.build(&BuildRequest::Rotate { id }),
            Ok(SpulChange::Set(ItemState {
                rot: 2,
                ..item.clone()
            }))
        );
        // The door stays free.
        assert_eq!(
            local.build(&BuildRequest::Move {
                id,
                pos: TilePos::new(0, 4),
                rot: 0
            }),
            Err(PlaceError::Door)
        );
        assert_eq!(
            local.build(&BuildRequest::Pickup { id }),
            Ok(SpulChange::Removed(id))
        );
        assert_eq!(
            local.build(&BuildRequest::Pickup { id }),
            Err(PlaceError::Unknown)
        );
    }

    #[test]
    fn walking_onto_a_chair_sits_down() {
        let mut local = LocalRoom::demo();
        let chair = TilePos::new(5, 2);
        local.room.walk_to(PLAYER, chair).expect("route");
        let mut sat = None;
        for _ in 0..40 {
            local.room.tick();
            if let Some(kind) = local.update_seat() {
                sat = Some(kind);
            }
        }
        assert_eq!(player_tile(&local), Some(chair));
        assert_eq!(sat, Some(Some(GestureKind::Sit)));
    }
}
