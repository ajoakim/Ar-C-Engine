//! Frame-thread GPU uploader: validated v4 decode then a vertex-only upload.

use std::collections::BTreeMap;
use std::fmt;

use engine_sdk::streaming::Uploader;
use engine_sdk::{
    DVec3, MeshHandle, Resources, SdkError, VertexPosNormalUvMorph, VertexPosNormalUvMorphColor,
};
use planetary_core::lod::HeightRange;
use planetary_core::{Topology, decode_cell_payload};

use crate::key::CellKey;

/// A GPU-resident cell owned by the terrain system: one vertex buffer, no index buffer (drawn
/// as an index range of the shared buffer of its vertex class).
pub struct HeldCell<T: Topology> {
    pub key: CellKey<T>,
    pub mesh: MeshHandle,
    pub origin: DVec3,
    /// Measured height range of the cell samples.
    pub range: HeightRange,
    pub vertex_class: u8,
}

impl<T: Topology> Clone for HeldCell<T> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            mesh: self.mesh,
            origin: self.origin,
            range: self.range,
            vertex_class: self.vertex_class,
        }
    }
}

impl<T: Topology> fmt::Debug for HeldCell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeldCell")
            .field("key", &self.key)
            .field("origin", &self.origin)
            .field("range", &self.range)
            .field("vertex_class", &self.vertex_class)
            .finish_non_exhaustive()
    }
}

/// Uploader borrowing the frame's GPU resources and the held-mesh table.
pub struct GpuUploader<'r, 'a, T: Topology> {
    pub resources: &'r mut Resources<'a>,
    pub held: &'r mut BTreeMap<T::Cell, HeldCell<T>>,
    /// Exact vertex count per vertex class (`None` for an unknown class).
    pub vertex_counts: &'r [Option<u32>],
    pub rejected: Vec<CellKey<T>>,
}

impl<T: Topology> Uploader<CellKey<T>> for GpuUploader<'_, '_, T> {
    fn upload(&mut self, key: &CellKey<T>, data: &[u8]) -> bool {
        let counts = self.vertex_counts;
        let Ok(mesh) = decode_cell_payload(data, key.raw(), &|class| {
            counts.get(usize::from(class)).copied().flatten()
        }) else {
            // A corrupt payload must not retry forever; the system evicts it afterwards.
            self.rejected.push(key.clone());
            return true;
        };
        // decode guarantees `morph.len() == vertices.len()` and, when present,
        // `colours.len() == vertices.len()`.
        let uploaded = if mesh.colours.is_empty() {
            self.upload_palette(&mesh)
        } else {
            self.upload_colour(&mesh)
        };
        match uploaded {
            Err(_) => false,
            Ok(h) => {
                let held = HeldCell {
                    key: key.clone(),
                    mesh: h,
                    origin: mesh.origin,
                    range: HeightRange {
                        min: mesh.height_min,
                        max: mesh.height_max,
                    },
                    vertex_class: mesh.vertex_class,
                };
                if let Some(old) = self.held.insert(key.cell, held) {
                    let _ = self.resources.destroy_mesh(old.mesh);
                }
                true
            }
        }
    }
}

/// Period (metres) of the fragment-detail noise lattice, a power of two shared with the shader.
pub const DETAIL_PERIOD_M: f64 = 131_072.0;

impl<T: Topology> GpuUploader<'_, '_, T> {
    fn upload_palette(&mut self, mesh: &planetary_core::CellMesh) -> Result<MeshHandle, SdkError> {
        let verts: Vec<VertexPosNormalUvMorph> = mesh
            .vertices
            .iter()
            .zip(&mesh.morph)
            .map(|(v, t)| VertexPosNormalUvMorph {
                position: v.position,
                normal: v.normal,
                uv: v.uv,
                morph_position: t.position,
                morph_uv: t.uv,
                morph_normal: [0; 4],
            })
            .collect();
        self.resources
            .create_lit_morph_vertices("terrain-cell", &verts)
    }

    fn upload_colour(&mut self, mesh: &planetary_core::CellMesh) -> Result<MeshHandle, SdkError> {
        // World-fixed noise base of the fragment detail: the cell origin modulo 2^17 m (the
        // period of the shader's lattice), exact in f64 and then rounded once to f32 (under 1 cm).
        let o = mesh.origin;
        let anchor = [
            o.x.rem_euclid(DETAIL_PERIOD_M) as f32,
            o.y.rem_euclid(DETAIL_PERIOD_M) as f32,
            o.z.rem_euclid(DETAIL_PERIOD_M) as f32,
        ];
        let verts: Vec<VertexPosNormalUvMorphColor> = mesh
            .vertices
            .iter()
            .zip(&mesh.morph)
            .zip(&mesh.colours)
            .map(|((v, t), c)| {
                // Slope of the surface against the local vertical, `sin` of the inclination
                // (`sqrt(2 (1 - n . up))`, exact for small angles and 1 at 90 degrees).
                let p = DVec3::new(
                    o.x + f64::from(v.position[0]),
                    o.y + f64::from(v.position[1]),
                    o.z + f64::from(v.position[2]),
                );
                let len = p.length().max(1.0);
                let up = p / len;
                let nd = f64::from(v.normal[0]) * up.x
                    + f64::from(v.normal[1]) * up.y
                    + f64::from(v.normal[2]) * up.z;
                let slope = (2.0 * (1.0 - nd).max(0.0)).sqrt().min(1.0);
                VertexPosNormalUvMorphColor {
                    position: v.position,
                    normal: v.normal,
                    uv: v.uv,
                    morph_position: t.position,
                    morph_uv: t.uv,
                    color_a: [c.land[0], c.land[1], c.land[2], c.mask],
                    color_b: [c.water[0], c.water[1], c.water[2], c.mask_lo],
                    anchor,
                    morph_color_a: [
                        c.morph_land[0],
                        c.morph_land[1],
                        c.morph_land[2],
                        c.morph_mask,
                    ],
                    morph_color_b: [
                        c.morph_water[0],
                        c.morph_water[1],
                        c.morph_water[2],
                        c.morph_mask_lo,
                    ],
                    surface: [
                        c.rough,
                        (slope * 255.0 + 0.5) as u8,
                        255,
                        (drift_field(p) * 255.0 + 0.5) as u8,
                    ],
                    morph_normal: [0; 4],
                    morph_surface: [0; 4],
                }
            })
            .collect();
        self.resources
            .create_lit_morph_color_vertices("terrain-cell-colour", &verts)
    }
}

/// Smooth value noise in `[0, 1]` over world position with a 24 km feature size, from an integer
/// hash (no lattice period): the per-vertex field the fragment detail uses to vary its octave
/// weights across the landscape, so the repeating lattice of the shader never shows as a repeat.
fn drift_field(p: DVec3) -> f64 {
    const CELL: f64 = 24_000.0;
    let (x, y, z) = (p.x / CELL, p.y / CELL, p.z / CELL);
    let (ix, iy, iz) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (x - ix, y - iy, z - iz);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (ux, uy, uz) = (s(fx), s(fy), s(fz));
    let h = |dx: i64, dy: i64, dz: i64| -> f64 {
        let mut v = (ix as i64 + dx) as u64;
        v = v.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((iy as i64 + dy) as u64);
        v = v.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ ((iz as i64 + dz) as u64);
        v = (v ^ (v >> 30)).wrapping_mul(0x94D0_49BB_1331_11EB);
        v ^= v >> 29;
        ((v >> 11) as f64) / ((1u64 << 53) as f64)
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(h(0, 0, 0), h(1, 0, 0), ux);
    let x10 = lerp(h(0, 1, 0), h(1, 1, 0), ux);
    let x01 = lerp(h(0, 0, 1), h(1, 0, 1), ux);
    let x11 = lerp(h(0, 1, 1), h(1, 1, 1), ux);
    lerp(lerp(x00, x10, uy), lerp(x01, x11, uy), uz)
}
