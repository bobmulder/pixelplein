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
