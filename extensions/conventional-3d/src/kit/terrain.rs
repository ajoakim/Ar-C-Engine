//! Ground for the kit: a heightfield with metre-scale UVs and a ribbon laid over it (streets).

use engine_sdk::{Vec3, VertexPosNormalUv};

use super::builder::MeshBuilder;
use crate::import::ImportedMesh;

/// A square heightfield spanning `+-half_extent` with `cells` x `cells` quads, normals from
/// central differences, and UV in metres over `tile` so a texture repeats every `tile` metres.
#[must_use]
pub fn tiled_terrain(
    half_extent: f32,
    cells: u32,
    tile: f32,
    height: &dyn Fn(f32, f32) -> f32,
) -> ImportedMesh {
    let cells = cells.max(1);
    let step = 2.0 * half_extent / cells as f32;
    let mut vertices = Vec::with_capacity(((cells + 1) * (cells + 1)) as usize);
    for j in 0..=cells {
        for i in 0..=cells {
            let (x, z) = (
                -half_extent + i as f32 * step,
                -half_extent + j as f32 * step,
            );
            let e = step * 0.5;
            let dx = height(x + e, z) - height(x - e, z);
            let dz = height(x, z + e) - height(x, z - e);
            let n = Vec3::new(-dx / step, 1.0, -dz / step).normalize();
            vertices.push(VertexPosNormalUv {
                position: [x, height(x, z), z],
                normal: n.to_array(),
                uv: [x / tile, z / tile],
            });
        }
    }
    let mut indices = Vec::with_capacity((cells * cells * 6) as usize);
    for j in 0..cells {
        for i in 0..cells {
            let a = j * (cells + 1) + i;
            let (b, c, d) = (a + 1, a + cells + 1, a + cells + 2);
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    ImportedMesh {
        vertices,
        indices,
        material: None,
        tangents: None,
    }
}

/// A ribbon `width` wide along the polyline `points` (x, z), draped on `height` plus `lift`, with
/// UV in metres over `tile` (u across, v along). Faces up.
#[must_use]
pub fn ribbon(
    points: &[[f32; 2]],
    width: f32,
    tile: f32,
    lift: f32,
    height: &dyn Fn(f32, f32) -> f32,
) -> MeshBuilder {
    let mut m = MeshBuilder::new();
    let mut along = 0.0;
    let mut rows: Vec<(Vec3, Vec3, f32)> = Vec::new();
    for (k, p) in points.iter().enumerate() {
        let (a, b) = (
            points[k.saturating_sub(1)],
            points[(k + 1).min(points.len() - 1)],
        );
        let dir = Vec3::new(b[0] - a[0], 0.0, b[1] - a[1]).normalize_or_zero();
        let side = Vec3::new(-dir.z, 0.0, dir.x) * (width * 0.5);
        if k > 0 {
            let q = points[k - 1];
            along += ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
        }
        let c = |s: f32| {
            let (x, z) = (p[0] + side.x * s, p[1] + side.z * s);
            Vec3::new(x, height(x, z) + lift, z)
        };
        rows.push((c(-1.0), c(1.0), along));
    }
    for w in rows.windows(2) {
        let ((l0, r0, a0), (l1, r1, a1)) = (w[0], w[1]);
        // Counter-clockwise from above: left0, left1, right1, right0 with the ribbon's left
        // being -side; the up normal is computed from the winding below.
        let n = Vec3::Y;
        let uv = |u: f32, a: f32| [u * width / tile, a / tile];
        m.quad_uv(
            [l0, r0, r1, l1],
            n,
            [uv(0.0, a0), uv(1.0, a0), uv(1.0, a1), uv(0.0, a1)],
        );
    }
    m
}
