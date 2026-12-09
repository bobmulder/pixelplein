//! Pictures of spul for the panels (the Markt and the rugzak). Every item
//! is drawn with the same code that draws it in a plek ([`crate::spul`]),
//! then painted into a small image on the CPU, in flat colours without
//! blending, so it stays pixel art next to the world.
//!
//! Items that fit are painted at one pixel per world unit, exactly as big as
//! in a plek at the normal zoom. Bigger items (a table, a rug) are made
//! smaller to fit; their ink outline is kept so they keep the same look.
//!
//! A UI node with [`ItemIcon`] gets the picture of that kind of spul;
//! change the key to show another one.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use pixelplein_protocol::{Interaction, ItemDef};

use crate::blok;
use crate::shape::ShapeBuilder;
use crate::spul::{catalogue, flat_tile_shape, is_flat, item_shape};

/// Sub-samples per pixel along each axis.
const SUB: usize = 4;

/// Free pixels around the picture.
const MARGIN: f32 = 2.0;

/// Shows the picture of a kind of spul (a key from `spul.ron`) in this UI
/// node, or nothing for `None`.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ItemIcon {
    pub def: Option<String>,
    /// Width and height of the picture, in logical pixels.
    pub size: u32,
}

impl ItemIcon {
    pub fn new(def: Option<&str>, size: u32) -> Self {
        Self {
            def: def.map(str::to_owned),
            size,
        }
    }
}

/// Pictures made so far, by kind of spul and size.
#[derive(Resource, Default)]
pub struct ItemIcons(HashMap<(String, u32), Handle<Image>>);

/// Puts pictures of spul in UI nodes with [`ItemIcon`].
pub struct IconPlugin;

impl Plugin for IconPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ItemIcons>()
            .add_systems(PostUpdate, show_icons);
    }
}

/// The state an item is shown in: a lamp that is on, a dice showing five.
fn icon_state(def: &ItemDef) -> u8 {
    match def.interaction {
        // A parasol shows itself open, as it stands at first.
        Interaction::Toggle if def.base() == "parasol" => 0,
        Interaction::Toggle | Interaction::Cycle(_) => 1,
        Interaction::Dice => 5,
        _ => 0,
    }
}

/// The whole drawing of an item as it stands in a plek, unturned. Flat
/// items are drawn per tile in a plek; here their tiles are put together.
pub fn icon_shape(def: &ItemDef) -> ShapeBuilder {
    if !is_flat(def) {
        return item_shape(def, 0, icon_state(def));
    }
    let (w, l) = (i16::from(def.width), i16::from(def.length));
    let mut shape = ShapeBuilder::new();
    for dx in 0..w {
        for dy in 0..l {
            let tile = flat_tile_shape(def, w, l, dx, dy, 0);
            shape.append(&tile, blok::point(f32::from(dx), f32::from(dy), 0.0));
        }
    }
    shape
}

/// Whether `p` lies in the triangle `t` (edges included), either winding.
fn inside(t: &[Vec2; 3], p: Vec2) -> bool {
    let d0 = (t[1] - t[0]).perp_dot(p - t[0]);
    let d1 = (t[2] - t[1]).perp_dot(p - t[1]);
    let d2 = (t[0] - t[2]).perp_dot(p - t[2]);
    let neg = d0 < 0.0 || d1 < 0.0 || d2 < 0.0;
    let pos = d0 > 0.0 || d1 > 0.0 || d2 > 0.0;
    !(neg && pos)
}

fn same_colour(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
}

/// Paints `shape` into a square of `size` by `size` pixels, centred, at
/// one pixel per world unit or smaller if it does not fit. Returns RGBA
/// bytes (sRGB), row by row from the top.
pub fn paint(shape: &ShapeBuilder, size: u32) -> Vec<u8> {
    let Some((lo, hi)) = shape.bounds() else {
        return vec![0u8; (size * size * 4) as usize];
    };
    let room = size as f32 - 2.0 * MARGIN;
    let extent = (hi - lo).max(Vec2::ONE);
    let scale = (room / extent.x).min(room / extent.y).min(1.0);
    // At full size the pixel grid lines up with whole world units, so one
    // pixel lines stay one pixel.
    let mut centre = (lo + hi) / 2.0;
    if scale >= 1.0 {
        centre = centre.round() + Vec2::splat(if size.is_multiple_of(2) { 0.0 } else { 0.5 });
    }
    paint_window(shape, UVec2::splat(size), centre, scale)
}

/// Paints `shape` into `size` pixels with the world point `centre` in the
/// middle, `scale` pixels per world unit. Returns RGBA bytes (sRGB), row
/// by row from the top. Flat colours, no blending: each pixel takes the
/// colour seen most in it, and ink outlines win when shrunk.
pub fn paint_window(shape: &ShapeBuilder, size: UVec2, centre: Vec2, scale: f32) -> Vec<u8> {
    let (w, h) = (size.x as usize, size.y as usize);
    let mut out = vec![0u8; w * h * 4];
    let half = size.as_vec2() / 2.0;
    let (subs_x, subs_y) = (w * SUB, h * SUB);
    // Which colour is on top at each sub-sample; 0 is nothing.
    let mut colours: Vec<[f32; 4]> = Vec::new();
    let mut grid = vec![0u16; subs_x * subs_y];
    let to_sub = |world: Vec2| {
        let px = (world.x - centre.x) * scale + half.x;
        let py = half.y - (world.y - centre.y) * scale;
        Vec2::new(px, py) * SUB as f32
    };
    for (corners, colour) in shape.triangles() {
        let t = corners.map(to_sub);
        let index = match colours.iter().position(|c| same_colour(*c, colour)) {
            Some(i) => i + 1,
            None => {
                colours.push(colour);
                colours.len()
            }
        };
        let min = t[0].min(t[1]).min(t[2]);
        let max = t[0].max(t[1]).max(t[2]);
        let x0 = min.x.floor().max(0.0) as usize;
        let y0 = min.y.floor().max(0.0) as usize;
        let x1 = (max.x.ceil().max(0.0) as usize).min(subs_x);
        let y1 = (max.y.ceil().max(0.0) as usize).min(subs_y);
        for y in y0..y1 {
            for x in x0..x1 {
                if inside(&t, Vec2::new(x as f32 + 0.5, y as f32 + 0.5)) {
                    grid[y * subs_x + x] = u16::try_from(index).unwrap_or(u16::MAX);
                }
            }
        }
    }
    let ink = blok::INK.to_linear().to_f32_array();
    let ink_index = colours
        .iter()
        .position(|c| same_colour(*c, ink))
        .map(|i| i + 1);
    let mut counts = vec![0usize; colours.len() + 1];
    for py in 0..h {
        for px in 0..w {
            counts.iter_mut().for_each(|c| *c = 0);
            for sy in 0..SUB {
                for sx in 0..SUB {
                    counts[grid[(py * SUB + sy) * subs_x + px * SUB + sx] as usize] += 1;
                }
            }
            let covered = SUB * SUB - counts[0];
            // Outlines survive being made smaller; otherwise the colour
            // seen most wins, if the pixel is at least half covered.
            let pick = match ink_index {
                Some(i) if counts[i] * 5 >= SUB * SUB => Some(i),
                _ if covered * 2 >= SUB * SUB => (1..counts.len()).max_by_key(|&i| counts[i]),
                _ => None,
            };
            if let Some(i) = pick {
                let c = colours[i - 1];
                let srgb = Color::linear_rgba(c[0], c[1], c[2], c[3]).to_srgba();
                let at = (py * w + px) * 4;
                out[at..at + 4].copy_from_slice(&srgb.to_u8_array());
            }
        }
    }
    out
}

/// An image of RGBA bytes from [`paint_window`], drawn with sharp pixels.
pub fn pixel_image(size: UVec2, bytes: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// The picture of an item, `size` pixels square, as an image.
pub fn icon_image(def: &ItemDef, size: u32) -> Image {
    pixel_image(UVec2::splat(size), paint(&icon_shape(def), size))
}

fn show_icons(
    mut commands: Commands,
    mut icons: ResMut<ItemIcons>,
    images: Option<ResMut<Assets<Image>>>,
    nodes: Query<(Entity, &ItemIcon), Changed<ItemIcon>>,
) {
    let Some(mut images) = images else {
        return;
    };
    for (entity, icon) in &nodes {
        // Een patroon (zoals `behang:strepen`) krijgt een voorbeeld.
        if let Some(patroon) = icon
            .def
            .as_deref()
            .and_then(pixelplein_protocol::patroon::met_key)
        {
            let handle = icons
                .0
                .entry((patroon.key(), icon.size))
                .or_insert_with(|| images.add(crate::bekleding::voorbeeld(patroon, icon.size)))
                .clone();
            commands.entity(entity).insert(ImageNode::new(handle));
            continue;
        }
        let def = icon.def.as_deref().and_then(|key| catalogue().get(key));
        let Some(def) = def else {
            commands.entity(entity).remove::<ImageNode>();
            continue;
        };
        let handle = icons
            .0
            .entry((def.key.clone(), icon.size))
            .or_insert_with(|| images.add(icon_image(def, icon.size)))
            .clone();
        commands.entity(entity).insert(ImageNode::new(handle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(bytes: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        bytes[at..at + 4].try_into().expect("four bytes")
    }

    #[test]
    fn every_kind_of_spul_has_a_picture_that_fits() {
        for def in catalogue().iter() {
            let bytes = paint(&icon_shape(def), 72);
            let opaque = bytes.chunks(4).filter(|p| p[3] > 0).count();
            assert!(opaque > 200, "{} is hardly visible ({opaque})", def.key);
            // Nothing touches the edge: the picture is not cut off.
            for i in 0..72 {
                for (x, y) in [(i, 0), (i, 71), (0, i), (71, i)] {
                    assert_eq!(pixel(&bytes, 72, x, y)[3], 0, "{} at {x},{y}", def.key);
                }
            }
        }
    }

    #[test]
    fn pictures_use_only_colours_of_the_drawing() {
        // No blending: every pixel is one of the drawing's own colours.
        let def = catalogue().get("stoel").expect("a chair");
        let shape = icon_shape(def);
        let allowed: Vec<[u8; 4]> = shape
            .triangles()
            .map(|(_, c)| {
                Color::linear_rgba(c[0], c[1], c[2], c[3])
                    .to_srgba()
                    .to_u8_array()
            })
            .collect();
        let bytes = paint(&shape, 72);
        for p in bytes.chunks(4).filter(|p| p[3] > 0) {
            assert!(allowed.iter().any(|a| a == p), "blended colour {p:?}");
        }
    }

    #[test]
    fn big_spul_keeps_its_outline() {
        let def = catalogue().get("tafel").expect("a table");
        let bytes = paint(&icon_shape(def), 72);
        let ink = blok::INK.to_srgba().to_u8_array();
        let inked = bytes.chunks(4).filter(|p| *p == ink).count();
        assert!(inked > 60, "only {inked} ink pixels");
    }

    #[test]
    fn small_spul_is_drawn_at_full_size() {
        let def = catalogue().get("kruk").expect("a stool");
        let shape = icon_shape(def);
        let (lo, hi) = shape.bounds().expect("not empty");
        let bytes = paint(&shape, 72);
        let columns = (0..72)
            .filter(|&x| (0..72).any(|y| pixel(&bytes, 72, x, y)[3] > 0))
            .count() as f32;
        assert!((columns - (hi.x - lo.x)).abs() <= 1.0, "{columns} wide");
    }
}
