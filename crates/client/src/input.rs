//! Pointer input: which tile is under the cursor, and clicks on tiles.
//! On a touch screen a finger is the cursor (see [`crate::touch`]).
//!
//! A press and release of the left button that stays within
//! [`CLICK_SLOP`] pixels is a click; a longer drag pans the camera instead
//! (see [`crate::camera`]). While building, clicks go to
//! [`crate::build`] instead of walking.
//!
//! Two clicks on the same tile within [`DOUBLE_CLICK`] seconds use the
//! spul there (design M13): switch a lamp, roll a dice, go through a
//! teleport. A click on spul you cannot walk onto but can use does not
//! walk.
//!
//! Online, a click on an avatar opens its visitekaartje
//! ([`crate::kaartje`]) instead of walking: see [`AvatarClicked`].

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use pixelplein_world::TilePos;

use crate::avatar::{AvatarTile, AvatarView, HEAD_TOP};
use crate::camera::WorldCamera;
use crate::dieren::{DierHoogte, DierView, dier_at};
use crate::iso::world_to_screen;
use crate::room::{self, BuildRequest, CurrentRoom, RoomSpul};
use crate::touch::{TouchPointer, pointer};
use crate::ui_hit::PointerOnUi;

/// How far, in logical pixels, the pointer may move between press and
/// release for it to still count as a click.
pub const CLICK_SLOP: f32 = 6.0;

/// The tile under the cursor, if any.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoveredTile(pub Option<TilePos>);

/// The player clicked on a floor tile.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileClicked(pub TilePos);

/// The player clicked on a floor tile while building
/// ([`crate::build::Building::open`]): not to walk there.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildClicked(pub TilePos);

/// The player clicked on an avatar, while [`AvatarsClickable`] is there.
/// `cursor` is where, in logical pixels from the top left of the window.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct AvatarClicked {
    pub id: u32,
    pub cursor: Vec2,
}

/// Een klik op een huisdier in de plek, net als [`AvatarClicked`].
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct DierClicked {
    pub id: u64,
    pub cursor: Vec2,
}

/// While this resource exists, a click on an avatar sends
/// [`AvatarClicked`] and does not walk. Offline there is nothing to show,
/// so the click walks as before.
#[derive(Resource, Default)]
pub struct AvatarsClickable;

/// Half the width of the area around an avatar that takes a click.
pub const AVATAR_HALF_WIDTH: f32 = 13.0;

/// The avatar drawn at `world` (a Bevy world point), from avatars at
/// their feet's translations. Where two overlap, the one in front (the
/// highest `z`) wins.
pub fn avatar_at(world: Vec2, avatars: impl IntoIterator<Item = (u32, Vec3)>) -> Option<u32> {
    avatars
        .into_iter()
        .filter(|(_, at)| {
            (world.x - at.x).abs() <= AVATAR_HALF_WIDTH
                && world.y >= at.y - 4.0
                && world.y <= at.y + HEAD_TOP
        })
        .max_by(|a, b| a.1.z.total_cmp(&b.1.z))
        .map(|(id, _)| id)
}

/// Whether `tile` holds spul you use by standing on it (a teleportplaat,
/// a deurmat, a kleedhokje). Your own avatar then stands over it and would
/// catch every click, so a click on yourself there goes to the floor: a
/// double click uses the spul, as it does from further away.
pub fn underfoot_spul(spul: &RoomSpul, tile: TilePos) -> bool {
    use pixelplein_protocol::Interaction;
    spul.usable_at(tile).is_some_and(|(_, def)| {
        matches!(
            def.interaction,
            Interaction::Teleport | Interaction::Doormat | Interaction::Kleedhokje
        )
    })
}

/// Where the left button went down, while it is held.
#[derive(Resource, Default)]
pub struct PressStart(pub Option<Vec2>);

/// Most seconds between the two clicks of a double click.
pub const DOUBLE_CLICK: f64 = 0.45;

/// The last click on the floor and when it was, to spot a double click.
#[derive(Resource, Default)]
pub struct LastClick(pub Option<(TilePos, f64)>);

/// What a click on `tile` at `now` (seconds) does outside building: use
/// the spul there, walk, or nothing.
pub fn floor_click(
    last: &mut LastClick,
    spul: &RoomSpul,
    tile: TilePos,
    now: f64,
) -> Option<FloorAction> {
    let usable = spul.usable_at(tile);
    let double = last
        .0
        .is_some_and(|(at, when)| at == tile && now - when <= DOUBLE_CLICK);
    if double {
        last.0 = None;
        if let Some((id, _)) = usable {
            return Some(FloorAction::Use(id));
        }
    } else {
        last.0 = Some((tile, now));
    }
    match usable {
        Some((_, def)) if !def.walkable => None,
        _ => Some(FloorAction::Walk),
    }
}

/// See [`floor_click`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloorAction {
    Walk,
    Use(u64),
}

/// Hover and click handling on the room's tiles.
pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.init_resource::<HoveredTile>()
            .init_resource::<PressStart>()
            .init_resource::<LastClick>()
            .add_message::<TileClicked>()
            .add_message::<BuildClicked>()
            .add_message::<AvatarClicked>()
            .add_message::<DierClicked>()
            .add_systems(
                PreUpdate,
                (hover_tile, click_tile)
                    .chain()
                    .after(crate::ui_hit::hit_test),
            );
    }
}

/// The world point under `cursor` (logical pixels from the top left of a
/// window of `window_size`), for a 2D camera at `camera` with orthographic
/// `scale` and the default window-size scaling.
pub fn cursor_to_world(cursor: Vec2, window_size: Vec2, camera: Vec2, scale: f32) -> Vec2 {
    let from_centre = Vec2::new(
        cursor.x - window_size.x / 2.0,
        window_size.y / 2.0 - cursor.y,
    );
    camera + from_centre * scale
}

/// The pointer (cursor or finger) in world space, if it is over the window.
fn cursor_world(
    window: &Window,
    touch: Option<&TouchPointer>,
    camera: (&GlobalTransform, &Projection),
) -> Option<Vec2> {
    let cursor = pointer(window, touch)?;
    let (transform, projection) = camera;
    let scale = match projection {
        Projection::Orthographic(ortho) => ortho.scale,
        _ => 1.0,
    };
    Some(cursor_to_world(
        cursor,
        window.size(),
        transform.translation().truncate(),
        scale,
    ))
}

fn hover_tile(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&GlobalTransform, &Projection), WorldCamera>,
    touch: Option<Res<TouchPointer>>,
    current: Res<CurrentRoom>,
    mut hovered: ResMut<HoveredTile>,
) {
    let tile = windows
        .single()
        .ok()
        .zip(cameras.single().ok())
        .and_then(|(window, camera)| cursor_world(window, touch.as_deref(), camera))
        .and_then(|world| current.layout.as_ref()?.pick(world_to_screen(world)));
    hovered.set_if_neq(HoveredTile(tile));
}

/// The avatars on screen and where their feet are.
type AvatarSpots<'w, 's> = Query<'w, 's, (&'static AvatarView, &'static Transform)>;

/// Waar de huisdieren staan, en hoe hoog ze zijn.
type DierSpots<'w, 's> =
    Query<'w, 's, (&'static DierView, &'static Transform, &'static DierHoogte)>;

/// What [`click_tile`] needs to find a clicked avatar.
type AvatarClicking<'w, 's> = (
    Query<'w, 's, (&'static GlobalTransform, &'static Projection), WorldCamera>,
    Option<Res<'w, AvatarsClickable>>,
    AvatarSpots<'w, 's>,
    MessageWriter<'w, AvatarClicked>,
    (
        Res<'w, CurrentRoom>,
        Query<'w, 's, (&'static AvatarView, &'static AvatarTile)>,
    ),
    (DierSpots<'w, 's>, MessageWriter<'w, DierClicked>),
);

#[allow(clippy::too_many_arguments)]
fn click_tile(
    ui: Option<Res<PointerOnUi>>,
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    (cameras, clickable, avatars, mut avatar_clicks, (current, tiles), (dieren, mut dier_clicks)): AvatarClicking,
    touch: Option<Res<TouchPointer>>,
    hovered: Res<HoveredTile>,
    mut press: ResMut<PressStart>,
    building: Option<Res<crate::build::Building>>,
    spul: Res<RoomSpul>,
    time: Option<Res<Time>>,
    mut last: ResMut<LastClick>,
    mut clicks: MessageWriter<TileClicked>,
    mut build_clicks: MessageWriter<BuildClicked>,
    mut uses: MessageWriter<BuildRequest>,
) {
    let cursor = windows
        .single()
        .ok()
        .and_then(|w| pointer(w, touch.as_deref()));
    if buttons.just_pressed(MouseButton::Left) {
        press.0 = cursor;
    }
    if buttons.just_released(MouseButton::Left) {
        let start = press.0.take();
        let is_click = match (start, cursor) {
            (Some(a), Some(b)) => a.distance(b) <= CLICK_SLOP,
            _ => false,
        };
        // A click on a button or panel is not meant for the floor.
        let on_ui = ui.is_some_and(|ui| ui.any);
        let building = building.is_some_and(|b| b.open);
        let mut clicked_tile = None;
        // A click on a huisdier in front of every avatar shows its kaartje,
        // and does not walk.
        if is_click
            && !on_ui
            && !building
            && clickable.is_some()
            && let Some(cursor) = cursor
            && let Some(world) = windows
                .single()
                .ok()
                .zip(cameras.single().ok())
                .and_then(|(window, camera)| cursor_world(window, touch.as_deref(), camera))
            && let Some((id, voor)) = dier_at(
                world,
                dieren
                    .iter()
                    .map(|(view, at, hoog)| (view.id, at.translation, hoog.0)),
            )
            .and_then(|id| {
                dieren
                    .iter()
                    .find(|(view, _, _)| view.id == id)
                    .map(|(_, at, _)| (id, at.translation.z))
            })
            && avatar_at(
                world,
                avatars.iter().map(|(view, at)| (view.id, at.translation)),
            )
            .and_then(|a| avatars.iter().find(|(view, _)| view.id == a))
            .is_none_or(|(_, at)| at.translation.z < voor)
        {
            dier_clicks.write(DierClicked { id, cursor });
            return;
        }
        // A click on an avatar shows who that is, and does not walk.
        if is_click
            && !on_ui
            && !building
            && clickable.is_some()
            && let Some(cursor) = cursor
            && let Some(world) = windows
                .single()
                .ok()
                .zip(cameras.single().ok())
                .and_then(|(window, camera)| cursor_world(window, touch.as_deref(), camera))
            && let Some(id) = avatar_at(
                world,
                avatars.iter().map(|(view, at)| (view.id, at.translation)),
            )
        {
            // Op een teleportplaat of deurmat telt een klik op jezelf als
            // een klik op die tegel; anders opent je eigen kaartje.
            let underfoot = (current.own == Some(id))
                .then(|| tiles.iter().find(|(view, _)| view.id == id))
                .flatten()
                .map(|(_, tile)| tile.0)
                .filter(|&tile| underfoot_spul(&spul, tile));
            match underfoot {
                Some(tile) => clicked_tile = Some(tile),
                None => {
                    avatar_clicks.write(AvatarClicked { id, cursor });
                    return;
                }
            }
        }
        if is_click
            && !on_ui
            && let Some(tile) = clicked_tile.or(hovered.0)
        {
            if building {
                build_clicks.write(BuildClicked(tile));
            } else {
                let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
                match floor_click(&mut last, &spul, tile, now) {
                    Some(FloorAction::Walk) => {
                        clicks.write(TileClicked(tile));
                    }
                    Some(FloorAction::Use(id)) => {
                        uses.write(BuildRequest::Use { id });
                    }
                    None => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{ItemId, ItemState};

    fn spul() -> RoomSpul {
        let item = |id, def: &str, x| ItemState {
            id: ItemId(id),
            def: def.to_owned(),
            pos: TilePos::new(x, 0),
            ..ItemState::default()
        };
        RoomSpul::from_items(&[
            item(1, "lamp", 1),
            item(2, "teleportplaat", 3),
            item(3, "stoel", 5),
        ])
    }

    #[test]
    fn only_spul_you_step_on_lies_underfoot() {
        let spul = spul();
        assert!(underfoot_spul(&spul, TilePos::new(3, 0)), "teleportplaat");
        assert!(!underfoot_spul(&spul, TilePos::new(1, 0)), "lamp");
        assert!(!underfoot_spul(&spul, TilePos::new(5, 0)), "stoel");
        assert!(!underfoot_spul(&spul, TilePos::new(7, 0)), "lege tegel");
    }

    #[test]
    fn a_double_click_uses_spul_and_a_lamp_is_not_walked_into() {
        let spul = spul();
        let mut last = LastClick::default();
        let lamp = TilePos::new(1, 0);
        assert_eq!(floor_click(&mut last, &spul, lamp, 1.0), None);
        assert_eq!(
            floor_click(&mut last, &spul, lamp, 1.3),
            Some(FloorAction::Use(1))
        );
        // A third click starts over.
        assert_eq!(floor_click(&mut last, &spul, lamp, 1.5), None);

        // A plate is walked onto, and used on the second click.
        let plate = TilePos::new(3, 0);
        assert_eq!(
            floor_click(&mut last, &spul, plate, 5.0),
            Some(FloorAction::Walk)
        );
        assert_eq!(
            floor_click(&mut last, &spul, plate, 5.2),
            Some(FloorAction::Use(2))
        );
        // Too slow, or another tile: just walking.
        assert_eq!(
            floor_click(&mut last, &spul, plate, 7.0),
            Some(FloorAction::Walk)
        );
        assert_eq!(
            floor_click(&mut last, &spul, plate, 7.9),
            Some(FloorAction::Walk)
        );
        let chair = TilePos::new(5, 0);
        assert_eq!(
            floor_click(&mut last, &spul, chair, 8.0),
            Some(FloorAction::Walk)
        );
        assert_eq!(
            floor_click(&mut last, &spul, chair, 8.1),
            Some(FloorAction::Walk)
        );
    }

    #[test]
    fn a_click_finds_the_avatar_in_front() {
        let avatars = [
            (1, Vec3::new(0.0, 0.0, 3.0)),
            (2, Vec3::new(8.0, -6.0, 5.0)),
        ];
        // On the head of the first only.
        assert_eq!(
            avatar_at(Vec2::new(-10.0, HEAD_TOP - 1.0), avatars),
            Some(1)
        );
        // Where both stand, the one in front.
        assert_eq!(avatar_at(Vec2::new(4.0, 10.0), avatars), Some(2));
        // Beside them, or above the heads: nobody.
        assert_eq!(avatar_at(Vec2::new(40.0, 10.0), avatars), None);
        assert_eq!(avatar_at(Vec2::new(0.0, HEAD_TOP + 2.0), avatars), None);
    }

    #[test]
    fn cursor_in_the_middle_is_the_camera() {
        let size = Vec2::new(800.0, 600.0);
        let cam = Vec2::new(10.0, -20.0);
        assert_eq!(cursor_to_world(size / 2.0, size, cam, 1.0), cam);
        // Right and down on screen is +x and -y in the world, scaled.
        assert_eq!(
            cursor_to_world(Vec2::new(500.0, 400.0), size, cam, 2.0),
            Vec2::new(210.0, -220.0)
        );
    }
}
