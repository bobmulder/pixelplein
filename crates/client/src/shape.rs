//! A small builder for flat-coloured 2D meshes with one colour per vertex.
//!
//! All room geometry (floor slabs, walls, the door, the hover marker) is
//! built from quads with this builder, so one plain white material draws
//! all of it.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Collects triangles, then turns into a [`Mesh`].
#[derive(Default, Debug, Clone)]
pub struct ShapeBuilder {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl ShapeBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// A convex polygon, filled with `color`. The corners may be in either
    /// winding order.
    pub fn polygon(&mut self, corners: &[Vec2], color: Color) -> &mut Self {
        if corners.len() < 3 {
            return self;
        }
        let base = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        let rgba = color.to_linear().to_f32_array();
        // Wind counter-clockwise, so the triangles face the camera.
        let clockwise = signed_area(corners) < 0.0;
        let ordered: Vec<Vec2> = if clockwise {
            corners.iter().rev().copied().collect()
        } else {
            corners.to_vec()
        };
        for corner in &ordered {
            self.positions.push([corner.x, corner.y, 0.0]);
            self.colors.push(rgba);
        }
        for i in 1..ordered.len() - 1 {
            let i = u32::try_from(i).unwrap_or(u32::MAX);
            self.indices.extend([base, base + i, base + i + 1]);
        }
        self
    }

    /// Four corners in order around the quad.
    pub fn quad(&mut self, a: Vec2, b: Vec2, c: Vec2, d: Vec2, color: Color) -> &mut Self {
        self.polygon(&[a, b, c, d], color)
    }

    /// A one-pixel line from `a` to `b`, as thick as `across` (usually one
    /// world unit up, down or sideways), for the seams, rims and outlines
    /// of the pixel style.
    pub fn line(&mut self, a: Vec2, b: Vec2, across: Vec2, color: Color) -> &mut Self {
        self.quad(a, b, b + across, a + across, color)
    }

    /// A "marble": an ellipse with a one-pixel coloured outline, a darker
    /// crescent on the lower right and a 2 by 2 glint on the upper left,
    /// lit from the top left like every round thing in Pixelplein.
    pub fn marble(&mut self, centre: Vec2, rx: f32, ry: f32, color: Color) -> &mut Self {
        use crate::palette::{darker, lighter, outline};
        self.ellipse(centre, rx + 1.0, ry + 1.0, outline(color));
        self.ellipse(centre, rx, ry, darker(color, 0.28));
        self.ellipse(centre + Vec2::new(-1.5, 1.5), rx - 1.5, ry - 1.5, color);
        let glint = centre + Vec2::new(-rx * 0.6, ry * 0.55);
        self.quad(
            glint,
            glint + Vec2::X * 2.0,
            glint + Vec2::new(2.0, 2.0),
            glint + Vec2::Y * 2.0,
            lighter(color, 0.75),
        )
    }

    /// An ellipse around `centre` with radii `rx` and `ry`, as a polygon
    /// with [`ELLIPSE_SEGMENTS`] corners.
    pub fn ellipse(&mut self, centre: Vec2, rx: f32, ry: f32, color: Color) -> &mut Self {
        self.polygon(&ellipse_points(centre, rx, ry, 0.0, TAU), color)
    }

    /// The part of an ellipse from angle `from` to `to` (radians, 0 is to
    /// the right, counter-clockwise), closed by a straight line.
    pub fn ellipse_part(
        &mut self,
        centre: Vec2,
        rx: f32,
        ry: f32,
        from: f32,
        to: f32,
        color: Color,
    ) -> &mut Self {
        self.polygon(&ellipse_points(centre, rx, ry, from, to), color)
    }

    /// A curved band between two ellipses around `centre` (inner radii
    /// `inner`, outer radii `outer`), from angle `from` to `to`.
    pub fn arc_band(
        &mut self,
        centre: Vec2,
        inner: Vec2,
        outer: Vec2,
        from: f32,
        to: f32,
        color: Color,
    ) -> &mut Self {
        let a = ellipse_points(centre, inner.x, inner.y, from, to);
        let b = ellipse_points(centre, outer.x, outer.y, from, to);
        for i in 0..a.len() - 1 {
            self.quad(a[i], a[i + 1], b[i + 1], b[i], color);
        }
        self
    }

    /// Mirrors everything so far left to right around `x = 0`, keeping the
    /// triangles facing the camera.
    pub fn mirror_x(&mut self) -> &mut Self {
        for p in &mut self.positions {
            p[0] = -p[0];
        }
        for tri in self.indices.chunks_mut(3) {
            tri.swap(1, 2);
        }
        self
    }

    /// Copies the triangles of `other` in, moved by `offset`, on top of
    /// what is there already.
    pub fn append(&mut self, other: &ShapeBuilder, offset: Vec2) -> &mut Self {
        let base = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        self.positions.extend(
            other
                .positions
                .iter()
                .map(|p| [p[0] + offset.x, p[1] + offset.y, p[2]]),
        );
        self.colors.extend_from_slice(&other.colors);
        self.indices.extend(other.indices.iter().map(|i| i + base));
        self
    }

    /// The smallest rectangle around every corner, as its lower left and
    /// upper right corner; `None` for an empty shape.
    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let mut points = self.positions.iter().map(|p| Vec2::new(p[0], p[1]));
        let first = points.next()?;
        Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// Every triangle in drawing order (later ones cover earlier ones),
    /// with its colour in linear RGBA.
    pub fn triangles(&self) -> impl Iterator<Item = ([Vec2; 3], [f32; 4])> + '_ {
        self.indices.as_chunks::<3>().0.iter().map(|tri| {
            let corner = |i: u32| {
                let p = self.positions[i as usize];
                Vec2::new(p[0], p[1])
            };
            (
                [corner(tri[0]), corner(tri[1]), corner(tri[2])],
                self.colors[tri[0] as usize],
            )
        })
    }

    /// Number of triangles so far.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn build(&self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors.clone())
        .with_inserted_indices(Indices::U32(self.indices.clone()))
    }
}

/// Corners of a full ellipse.
pub const ELLIPSE_SEGMENTS: usize = 24;

const TAU: f32 = std::f32::consts::TAU;

/// Points on an ellipse from angle `from` to `to`, both ends included.
fn ellipse_points(centre: Vec2, rx: f32, ry: f32, from: f32, to: f32) -> Vec<Vec2> {
    let full = (to - from).abs() >= TAU - 1e-4;
    let steps = ((ELLIPSE_SEGMENTS as f32 * (to - from).abs() / TAU).ceil() as usize).max(2);
    // A full ellipse would repeat its first point at the end.
    let count = if full { steps } else { steps + 1 };
    (0..count)
        .map(|i| {
            let angle = from + (to - from) * i as f32 / steps as f32;
            centre + Vec2::new(angle.cos() * rx, angle.sin() * ry)
        })
        .collect()
}

/// Twice the signed area: positive for counter-clockwise corners.
fn signed_area(corners: &[Vec2]) -> f32 {
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| a.perp_dot(*b))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quads_become_counter_clockwise_triangles() {
        let mut shape = ShapeBuilder::new();
        // Clockwise on purpose.
        shape.quad(
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 0.0),
            Color::WHITE,
        );
        assert_eq!(shape.triangle_count(), 2);
        let p: Vec<Vec2> = shape
            .positions
            .iter()
            .map(|p| Vec2::new(p[0], p[1]))
            .collect();
        for tri in shape.indices.chunks(3) {
            let corners = [p[tri[0] as usize], p[tri[1] as usize], p[tri[2] as usize]];
            assert!(signed_area(&corners) > 0.0);
        }
    }
}
