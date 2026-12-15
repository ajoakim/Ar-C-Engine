//! Procedural fallback geometry and textures (no files required).

use crate::import::{ImportedMaterial, ImportedMesh, ImportedModel, ImportedNode, ImportedTexture};
use engine_sdk::{Transform, VertexPosNormalUv};

/// Axis-aligned cube centered at the origin with edge length `size`.
///
/// 24 vertices (per-face normals), 36 indices, counter-clockwise outward faces.
#[must_use]
pub fn cube_mesh(size: f32) -> ImportedMesh {
    let h = size * 0.5;
    // (normal, u axis, v axis) per face; position = n + u*(+-1) + v*(+-1), with
    // u x v == n so CCW winding faces outward.
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    // Corner signs (u, v) and uvs: (-,-)->(0,1) (+,-)->(1,1) (+,+)->(1,0) (-,+)->(0,0).
    let corners: [(f32, f32, [f32; 2]); 4] = [
        (-1.0, -1.0, [0.0, 1.0]),
        (1.0, -1.0, [1.0, 1.0]),
        (1.0, 1.0, [1.0, 0.0]),
        (-1.0, 1.0, [0.0, 0.0]),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, u, v) in faces {
        let base = vertices.len() as u32;
        for (su, sv, uv) in corners {
            let position = [
                (n[0] + u[0] * su + v[0] * sv) * h,
                (n[1] + u[1] * su + v[1] * sv) * h,
                (n[2] + u[2] * su + v[2] * sv) * h,
            ];
            vertices.push(VertexPosNormalUv {
                position,
                normal: n,
                uv,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    ImportedMesh {
        vertices,
        indices,
        material: None,
        tangents: None,
    }
}

/// Horizontal plane at y = 0, normal +Y, spanning `+-half_extent` in X and Z.
#[must_use]
pub fn plane_mesh(half_extent: f32) -> ImportedMesh {
    let h = half_extent;
    let v = |x: f32, z: f32, uv: [f32; 2]| VertexPosNormalUv {
        position: [x, 0.0, z],
        normal: [0.0, 1.0, 0.0],
        uv,
    };
    ImportedMesh {
        vertices: vec![
            v(-h, h, [0.0, 1.0]),
            v(h, h, [1.0, 1.0]),
            v(h, -h, [1.0, 0.0]),
            v(-h, -h, [0.0, 0.0]),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        material: None,
        tangents: None,
    }
}

/// Checkerboard RGBA8 texture of `size` x `size` texels.
#[must_use]
pub fn checker_texture(size: u32, a: [u8; 4], b: [u8; 4]) -> ImportedTexture {
    let mut rgba8 = Vec::with_capacity((size as usize) * (size as usize) * 4);
    for y in 0..size {
        for x in 0..size {
            rgba8.extend_from_slice(if (x + y) % 2 == 0 { &a } else { &b });
        }
    }
    ImportedTexture {
        width: size,
        height: size,
        rgba8,
    }
}

/// A UV sphere of `radius` at the origin with `rings` x `segments` quads, smooth normals, uv in
/// `[0, 1]` (counter-clockwise outward).
#[must_use]
pub fn sphere_mesh(radius: f32, rings: u32, segments: u32) -> ImportedMesh {
    let (rings, segments) = (rings.max(2), segments.max(3));
    let mut vertices = Vec::with_capacity(((rings + 1) * (segments + 1)) as usize);
    for r in 0..=rings {
        let phi = std::f32::consts::PI * r as f32 / rings as f32;
        for k in 0..=segments {
            let a = std::f32::consts::TAU * k as f32 / segments as f32;
            let n = [phi.sin() * a.cos(), phi.cos(), phi.sin() * a.sin()];
            vertices.push(VertexPosNormalUv {
                position: [n[0] * radius, n[1] * radius, n[2] * radius],
                normal: n,
                uv: [k as f32 / segments as f32, r as f32 / rings as f32],
            });
        }
    }
    let mut indices = Vec::with_capacity((rings * segments * 6) as usize);
    for r in 0..rings {
        for k in 0..segments {
            let a = r * (segments + 1) + k;
            let (b, c, d) = (a + 1, a + segments + 1, a + segments + 2);
            indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    ImportedMesh {
        vertices,
        indices,
        material: None,
        tangents: None,
    }
}

/// A square heightfield spanning `+-half_extent` in X and Z with `cells` x `cells` quads, heights
/// from `height(x, z)`, normals from central differences, uv in `[0, 1]` (counter-clockwise up).
#[must_use]
pub fn terrain_mesh(
    half_extent: f32,
    cells: u32,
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
            let dx = height(x + step * 0.5, z) - height(x - step * 0.5, z);
            let dz = height(x, z + step * 0.5) - height(x, z - step * 0.5);
            let n = [-dx / step, 1.0, -dz / step];
            let len = (n[0] * n[0] + 1.0 + n[2] * n[2]).sqrt();
            vertices.push(VertexPosNormalUv {
                position: [x, height(x, z), z],
                normal: [n[0] / len, 1.0 / len, n[2] / len],
                uv: [i as f32 / cells as f32, j as f32 / cells as f32],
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

/// A noisy RGBA8 texture of `size` x `size` texels around `base`, each channel varying by up to
/// `amount` (deterministic; for ground and fields).
#[must_use]
pub fn noise_texture(size: u32, base: [u8; 3], amount: u8) -> ImportedTexture {
    let mut rgba8 = Vec::with_capacity((size as usize) * (size as usize) * 4);
    let mut h = 0x9E37_79B9u32;
    for _ in 0..size * size {
        h = h.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let k = i32::from((h >> 24) as u8) - 128;
        for c in base {
            let v = i32::from(c) + k * i32::from(amount) / 128;
            rgba8.push(v.clamp(0, 255) as u8);
        }
        rgba8.push(255);
    }
    ImportedTexture {
        width: size,
        height: size,
        rgba8,
    }
}

/// Straw thatch: a colour map and a matching normal map of long stalks running along `v`
/// (deterministic; Phase 90). `size` is the edge in texels.
#[must_use]
pub fn straw_textures(size: u32, base: [u8; 3]) -> (ImportedTexture, ImportedTexture) {
    let n = size as usize;
    let hash = |x: u32, y: u32| {
        let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ 0x1234_5678;
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 13;
        (h & 0xFFFF) as f32 / 65535.0
    };
    // A height map of stalks: a few texels wide across, long along v, each with its own offset.
    let mut height = vec![0.0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            let stalk = hash((x / 2) as u32, 7);
            let along = ((y as f32 + stalk * 60.0) / (14.0 + stalk * 40.0)).fract();
            let cross = ((x % 2) as f32 - 0.5).abs();
            height[y * n + x] =
                0.55 * stalk + 0.35 * along + 0.1 * hash(x as u32, y as u32) - cross * 0.2;
        }
    }
    let mut albedo = Vec::with_capacity(n * n * 4);
    let mut normal = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let h = |dx: usize, dy: usize| height[((y + dy) % n) * n + (x + dx) % n];
            let (gx, gy) = (h(1, 0) - h(n - 1, 0), h(0, 1) - h(0, n - 1));
            let len = (gx * gx * 9.0 + gy * gy * 9.0 + 1.0).sqrt();
            let v = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
            normal.extend_from_slice(&[v(-gx * 3.0 / len), v(-gy * 3.0 / len), v(1.0 / len), 255]);
            let shade = 0.55 + 0.7 * height[y * n + x];
            for c in base {
                albedo.push((f32::from(c) * shade).clamp(0.0, 255.0) as u8);
            }
            albedo.push(255);
        }
    }
    (
        ImportedTexture {
            width: size,
            height: size,
            rgba8: albedo,
        },
        ImportedTexture {
            width: size,
            height: size,
            rgba8: normal,
        },
    )
}

/// A single textured cube model built without any file.
#[must_use]
pub fn procedural_cube_model() -> ImportedModel {
    let mut mesh = cube_mesh(1.0);
    mesh.material = Some(0);
    ImportedModel {
        meshes: vec![mesh],
        materials: vec![ImportedMaterial {
            texture: Some(0),
            ..ImportedMaterial::default()
        }],
        textures: vec![checker_texture(8, [230, 230, 230, 255], [40, 90, 200, 255])],
        nodes: vec![ImportedNode {
            name: Some("cube".to_owned()),
            parent: None,
            local: Transform::IDENTITY,
            meshes: vec![0],
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }
    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    #[test]
    fn cube_mesh_shape() {
        let m = cube_mesh(1.0);
        assert_eq!(m.vertices.len(), 24);
        assert_eq!(m.indices.len(), 36);
        for v in &m.vertices {
            let n = v.normal;
            assert!((dot(n, n) - 1.0).abs() < 1e-6);
            assert_eq!(n.iter().filter(|c| c.abs() == 1.0).count(), 1);
            assert!(v.position.iter().all(|c| c.abs() <= 0.5 + 1e-6));
        }
        for tri in m.indices.chunks(3) {
            let p: Vec<_> = tri.iter().map(|&i| m.vertices[i as usize]).collect();
            let g = cross(
                sub(p[1].position, p[0].position),
                sub(p[2].position, p[0].position),
            );
            assert!(dot(g, p[0].normal) > 0.0, "face not CCW outward");
        }
    }

    #[test]
    fn plane_mesh_shape() {
        let m = plane_mesh(10.0);
        assert_eq!(m.vertices.len(), 4);
        assert!(m.vertices.iter().all(|v| v.normal == [0.0, 1.0, 0.0]));
        for tri in m.indices.chunks(3) {
            let p: Vec<_> = tri.iter().map(|&i| m.vertices[i as usize]).collect();
            let g = cross(
                sub(p[1].position, p[0].position),
                sub(p[2].position, p[0].position),
            );
            assert!(g[1] > 0.0);
        }
    }

    #[test]
    fn sphere_mesh_faces_outward_with_unit_normals() {
        let m = sphere_mesh(2.0, 8, 12);
        for v in &m.vertices {
            let r = (v.position[0].powi(2) + v.position[1].powi(2) + v.position[2].powi(2)).sqrt();
            assert!((r - 2.0).abs() < 1e-4 && (dot(v.normal, v.normal) - 1.0).abs() < 1e-4);
        }
        let mut outward = 0;
        let mut counted = 0;
        for tri in m.indices.chunks(3) {
            let p: Vec<_> = tri.iter().map(|&i| m.vertices[i as usize]).collect();
            let g = cross(
                sub(p[1].position, p[0].position),
                sub(p[2].position, p[0].position),
            );
            if dot(g, g) > 1e-10 {
                counted += 1;
                outward += usize::from(dot(g, p[0].position) > 0.0);
            }
        }
        assert_eq!(outward, counted, "every non-degenerate triangle faces out");
    }

    #[test]
    fn checker_texture_shape() {
        let a = [1, 2, 3, 4];
        let b = [5, 6, 7, 8];
        let t = checker_texture(8, a, b);
        assert_eq!((t.width, t.height, t.rgba8.len()), (8, 8, 256));
        assert_eq!(&t.rgba8[0..4], &a);
        assert_eq!(&t.rgba8[4..8], &b);
    }
}
