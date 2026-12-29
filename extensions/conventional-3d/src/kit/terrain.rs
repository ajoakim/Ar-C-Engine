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

/// A worn footpath along `points` (x, z), `width` wide on average, draped on `height` plus `lift`,
/// UV: `u` runs across the path from 0 (left edge) to 1 (right), so a texture can fade its alpha
/// to the edges; `v` is metres along over `tile`. The two edges wander independently by up to 35 percent of the width
/// (smooth noise along the path, so the verge looks trodden, not ruled) and the far end tapers, so a
/// path laid under a slightly wider one of another ground reads as worn into the grass.
#[must_use]
pub fn worn_path(
    points: &[[f32; 2]],
    width: f32,
    seed: u32,
    tile: f32,
    lift: f32,
    height: &dyn Fn(f32, f32) -> f32,
) -> MeshBuilder {
    // Smooth 1D value noise: hashed lattice values, cosine-blended, one lattice cell per 2.5 m.
    let noise = |s: f32, salt: u32| {
        let (i, f) = (s.floor(), s - s.floor());
        let h = |k: f32| super::hash01(seed.wrapping_mul(31).wrapping_add(salt), k as i32 as u32);
        let t = 0.5 - 0.5 * (f * std::f32::consts::PI).cos();
        h(i) + (h(i + 1.0) - h(i)) * t
    };
    let mut pts: Vec<([f32; 2], f32)> = Vec::new();
    let mut along = 0.0f32;
    for w in points.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let n = (l / 0.7).ceil().max(1.0) as u32;
        for i in 0..n {
            let t = i as f32 / n as f32;
            pts.push((
                [
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                ],
                along + l * t,
            ));
        }
        along += l;
    }
    if let Some(&last) = points.last() {
        pts.push((last, along));
    }
    let mut m = MeshBuilder::new();
    let mut rows: Vec<(Vec3, Vec3, f32)> = Vec::new();
    for (k, &(p, a)) in pts.iter().enumerate() {
        let (q, r) = (
            pts[k.saturating_sub(1)].0,
            pts[(k + 1).min(pts.len() - 1)].0,
        );
        let dir = Vec3::new(r[0] - q[0], 0.0, r[1] - q[1]).normalize_or_zero();
        let side = Vec3::new(-dir.z, 0.0, dir.x);
        // Only the far end tapers: the start joins paving at full width, not in a wedge.
        let taper = ((along - a) / 2.0).clamp(0.25, 1.0);
        let edge = |s: f32, salt: u32| {
            let half = width * 0.5 * (0.65 + 0.7 * noise(a / 2.5, salt)) * taper;
            let (x, z) = (p[0] + side.x * half * s, p[1] + side.z * half * s);
            Vec3::new(x, height(x, z) + lift, z)
        };
        rows.push((edge(-1.0, 1), edge(1.0, 2), a));
    }
    for w in rows.windows(2) {
        let ((l0, r0, a0), (l1, r1, a1)) = (w[0], w[1]);
        m.quad_uv(
            [l0, r0, r1, l1],
            Vec3::Y,
            [
                [0.0, a0 / tile],
                [1.0, a0 / tile],
                [1.0, a1 / tile],
                [0.0, a1 / tile],
            ],
        );
    }
    m
}
