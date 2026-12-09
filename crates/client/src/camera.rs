//! The 2D camera: starts centred on the room, pans when dragged with the
//! left mouse button or a finger and zooms with the scroll wheel (pinching
//! on a touch screen is in [`crate::touch`]).
//!
//! Pixel style (design 2.2): the world camera does not draw to the window
//! but to a canvas image of one pixel per logical screen pixel, without
//! anti-aliasing. A second camera, the [`ScreenCamera`], shows that canvas
//! in the window with nearest-neighbour sampling, together with the UI. On
//! a high-DPI screen every pixel of the world is a crisp 2 by 2 block. The
//! world camera keeps its usual meaning (one world unit per logical pixel
//! at zoom 1), so picking and panning work as before.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::image::ImageSampler;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;
use pixelplein_world::{RoomLayout, tile_to_screen};

use crate::input::{CLICK_SLOP, PressStart};
use crate::iso::screen_to_world;
use crate::palette::BACKGROUND;
use crate::room::{self, CurrentRoom};

/// Closest zoom (smaller scale is larger on screen).
pub const MIN_SCALE: f32 = 0.5;
/// Farthest zoom.
pub const MAX_SCALE: f32 = 2.5;
/// Scale change per scroll-wheel line.
const ZOOM_STEP: f32 = 1.1;
/// Pixels that make up one scroll-wheel line on touchpads.
const PIXELS_PER_LINE: f32 = 40.0;

/// Camera set-up, panning and zooming.
pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.init_resource::<Dragging>()
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (
                    centre_on_room.in_set(room::RoomSystems::Views),
                    pan,
                    zoom,
                    fit_canvas,
                    tint_canvas.in_set(room::RoomSystems::Views),
                ),
            );
    }
}

/// Whether the current left-button press has become a drag.
#[derive(Resource, Default)]
struct Dragging {
    active: bool,
    last: Option<Vec2>,
    /// The press began on a panel (drawing on a whiteboard, say): it
    /// never moves the room.
    on_ui: bool,
}

/// Centre of the room's floor in world space.
pub fn room_centre(layout: &RoomLayout) -> Vec2 {
    room_bounds(layout).center()
}

/// The tile centres of the room's floor in world space.
pub fn room_bounds(layout: &RoomLayout) -> Rect {
    let mut bounds: Option<Rect> = None;
    for (pos, z) in layout.tiles() {
        let p = screen_to_world(tile_to_screen(pos, z));
        bounds = Some(match bounds {
            Some(rect) => rect.union_point(p),
            None => Rect::from_center_size(p, Vec2::ZERO),
        });
    }
    bounds.unwrap_or_default()
}

/// Room around the floor that should stay in view as well: walls above,
/// half a tile at the sides.
const ROOM_MARGIN: Vec2 = Vec2::new(96.0, 200.0);
/// A room that does not fit is zoomed out up to this scale, so tiles stay
/// large enough to tap; pinch or scroll for the rest.
pub const FIT_MAX_SCALE: f32 = MAX_SCALE;

/// The scale at which a room with floor `bounds` fits in a window of
/// `window` logical pixels: 1 when it fits already, at most
/// [`FIT_MAX_SCALE`].
pub fn fit_scale(bounds: Vec2, window: Vec2) -> f32 {
    if window.x <= 0.0 || window.y <= 0.0 {
        return 1.0;
    }
    let need = (bounds + ROOM_MARGIN) / window;
    need.max_element().clamp(1.0, FIT_MAX_SCALE)
}

/// The camera that shows the pixel canvas and the UI in the window. Every
/// other `Camera2d` is the world camera.
#[derive(Component)]
pub struct ScreenCamera;

/// Query filter for the world camera.
pub type WorldCamera = (With<Camera2d>, Without<ScreenCamera>);

/// The sprite that shows the world camera's canvas.
#[derive(Component)]
struct PixelCanvas;

/// The image the world camera draws into.
#[derive(Resource)]
struct CanvasImage(Handle<Image>);

/// Layer of the canvas sprite, seen only by the [`ScreenCamera`]. The
/// world lives on the default layer 0.
const SCREEN_LAYER: usize = 1;

/// Size of the canvas for a window: one pixel per logical screen pixel.
pub fn canvas_size(window_size: Vec2) -> UVec2 {
    window_size.ceil().max(Vec2::ONE).as_uvec2()
}

/// Where the canvas sprite goes, so its pixels line up with the screen's
/// even when the window is an odd number of pixels wide or high.
fn canvas_offset(size: UVec2) -> Vec3 {
    let half = |n: u32| if n % 2 == 1 { 0.5 } else { 0.0 };
    Vec3::new(half(size.x), -half(size.y), 0.0)
}

fn spawn_camera(
    mut commands: Commands,
    images: Option<ResMut<Assets<Image>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    // Headless (tests): no images, so draw straight to the window.
    let Some(mut images) = images else {
        commands.spawn(Camera2d);
        return;
    };
    let size = canvas_size(
        windows
            .single()
            .map_or(Vec2::new(1280.0, 720.0), Window::size),
    );
    let handle = images.add(new_canvas(size));
    commands.insert_resource(CanvasImage(handle.clone()));

    commands.spawn((
        Camera2d,
        Camera {
            // Draw the world before the screen camera shows it.
            order: -1,
            clear_color: ClearColorConfig::Custom(BACKGROUND),
            ..default()
        },
        RenderTarget::Image(handle.clone().into()),
        Msaa::Off,
    ));
    commands.spawn((
        PixelCanvas,
        Sprite {
            image: handle,
            custom_size: Some(size.as_vec2()),
            ..default()
        },
        Transform::from_translation(canvas_offset(size)),
        RenderLayers::layer(SCREEN_LAYER),
    ));
    commands.spawn((
        Camera2d,
        Msaa::Off,
        ScreenCamera,
        IsDefaultUiCamera,
        RenderLayers::layer(SCREEN_LAYER),
    ));
}

/// A fresh canvas image of `size`.
fn new_canvas(size: UVec2) -> Image {
    let mut canvas = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    canvas.sampler = ImageSampler::nearest();
    canvas
}

/// Keeps the canvas as large as the window: a new image for the world
/// camera and the canvas sprite whenever the window's size changes.
fn fit_canvas(
    windows: Query<&Window, With<PrimaryWindow>>,
    canvas: Option<ResMut<CanvasImage>>,
    images: Option<ResMut<Assets<Image>>>,
    mut targets: Query<&mut RenderTarget, (With<Camera2d>, Without<ScreenCamera>)>,
    mut sprites: Query<(&mut Sprite, &mut Transform), With<PixelCanvas>>,
) {
    let (Some(mut canvas), Some(mut images), Ok(window)) = (canvas, images, windows.single())
    else {
        return;
    };
    let size = canvas_size(window.size());
    if images
        .get(&canvas.0)
        .is_some_and(|image| image.size() == size)
    {
        return;
    }
    let handle = images.add(new_canvas(size));
    images.remove(&canvas.0);
    canvas.0 = handle.clone();
    for mut target in &mut targets {
        *target = RenderTarget::Image(handle.clone().into());
    }
    for (mut sprite, mut transform) in &mut sprites {
        sprite.image = handle.clone();
        sprite.custom_size = Some(size.as_vec2());
        transform.translation = canvas_offset(size);
    }
}

/// Colours the whole plek in the sfeerlicht its owner chose. The UI and
/// the chat stay as they are: they are not on the canvas.
fn tint_canvas(
    details: Res<room::PlekDetails>,
    mut sprites: Query<&mut Sprite, With<PixelCanvas>>,
) {
    if !details.is_changed() {
        return;
    }
    let tint = crate::palette::light_tint(details.info.options.light);
    for mut sprite in &mut sprites {
        if sprite.color != tint {
            sprite.color = tint;
        }
    }
}

/// Centres the camera on a plek when it appears.
/// On a small screen it also zooms out until the plek fits.
fn centre_on_room(
    current: Res<CurrentRoom>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Transform, &mut Projection), WorldCamera>,
) {
    if !current.is_changed() {
        return;
    }
    let Some(layout) = &current.layout else {
        return;
    };
    // A little above the floor's centre, so the walls fit as well.
    let bounds = room_bounds(layout);
    let centre = bounds.center() + Vec2::new(0.0, 24.0);
    let scale = windows
        .single()
        .map_or(1.0, |w| fit_scale(bounds.size(), w.size()));
    for (mut transform, mut projection) in &mut cameras {
        transform.translation = centre.extend(transform.translation.z);
        // A plek that fits keeps the zoom the player chose.
        if scale > 1.0
            && let Projection::Orthographic(ortho) = projection.as_mut()
        {
            ortho.scale = scale;
        }
    }
}

fn pan(
    buttons: Res<ButtonInput<MouseButton>>,
    ui: Option<Res<crate::ui_hit::PointerOnUi>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    touch: Option<Res<crate::touch::TouchPointer>>,
    press: Res<PressStart>,
    mut dragging: ResMut<Dragging>,
    mut cameras: Query<(&mut Transform, &Projection), WorldCamera>,
) {
    let cursor = windows
        .single()
        .ok()
        .and_then(|w| crate::touch::pointer(w, touch.as_deref()));
    if !buttons.pressed(MouseButton::Left) {
        *dragging = Dragging::default();
        return;
    }
    if buttons.just_pressed(MouseButton::Left) && ui.is_some_and(|u| u.any) {
        dragging.on_ui = true;
    }
    if dragging.on_ui {
        return;
    }
    let (Some(cursor), Some(start)) = (cursor, press.0) else {
        return;
    };
    if !dragging.active && cursor.distance(start) > CLICK_SLOP {
        dragging.active = true;
        dragging.last = Some(start);
    }
    if !dragging.active {
        return;
    }
    let delta = cursor - dragging.last.unwrap_or(cursor);
    dragging.last = Some(cursor);
    for (mut transform, projection) in &mut cameras {
        let scale = match projection {
            Projection::Orthographic(ortho) => ortho.scale,
            _ => 1.0,
        };
        // Drag the room along with the pointer.
        transform.translation.x -= delta.x * scale;
        transform.translation.y += delta.y * scale;
    }
}

fn zoom(
    scroll: Res<AccumulatedMouseScroll>,
    pointer: Option<Res<crate::ui_hit::PointerOnUi>>,
    mut projections: Query<&mut Projection, WorldCamera>,
) {
    // Over a panel the wheel scrolls the panel, not the world.
    if pointer.is_some_and(|p| p.any) {
        return;
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_LINE,
    };
    if lines == 0.0 {
        return;
    }
    for mut projection in &mut projections {
        if let Projection::Orthographic(ortho) = projection.as_mut() {
            ortho.scale = (ortho.scale * ZOOM_STEP.powf(-lines)).clamp(MIN_SCALE, MAX_SCALE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_that_does_not_fit_is_zoomed_out() {
        let room = Vec2::new(600.0, 300.0);
        // A laptop: fits as it is.
        assert_eq!(fit_scale(room, Vec2::new(1280.0, 800.0)), 1.0);
        // A phone held upright: zoom out until the width fits.
        let phone = Vec2::new(390.0, 700.0);
        assert!((fit_scale(room, phone) - 696.0 / 390.0).abs() < 1e-5);
        // A huge room stops at the limit; no window, no zoom.
        assert_eq!(fit_scale(room * 10.0, phone), FIT_MAX_SCALE);
        assert_eq!(fit_scale(room, Vec2::ZERO), 1.0);
    }

    #[test]
    fn the_canvas_covers_the_window() {
        assert_eq!(canvas_size(Vec2::new(800.0, 600.0)), UVec2::new(800, 600));
        assert_eq!(canvas_size(Vec2::new(800.5, 599.2)), UVec2::new(801, 600));
        assert_eq!(canvas_size(Vec2::ZERO), UVec2::ONE);
        assert_eq!(canvas_offset(UVec2::new(800, 600)), Vec3::ZERO);
        assert_eq!(
            canvas_offset(UVec2::new(801, 601)),
            Vec3::new(0.5, -0.5, 0.0)
        );
    }
}
