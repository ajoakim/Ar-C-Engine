//! Acceleration structures for the frame's draws (ADR-0029): one BLAS per distinct mesh geometry
//! (built once, kept while the vertex buffer lives) and one TLAS rebuilt every frame from the
//! camera-relative model matrices of the draws.
//!
//! Why rebuild and not refit the TLAS: the instance transforms are camera-relative, so every
//! instance moves whenever the camera does; a refit would still touch every instance and the
//! bounding volumes would degrade. The TLAS holds one instance per draw (hundreds), so a full
//! build is cheap (measured in the 17-01 summary).
//!
//! Precision: the BLAS vertices are the mesh's local f32 positions (small, centred on the cell)
//! and the instance transform carries the camera-relative offset, so the acceleration structure
//! never sees planet-scale coordinates. Ray origins are camera-relative metres too.

use std::collections::HashMap;
use std::time::Instant;

use engine_render::{BufferId, DrawCommand, Mat4, VertexLayout};

use super::morph::{MorphKernel, is_morph_layout};

/// Counters of the last prepared frame plus running totals.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RtStats {
    /// BLASes alive.
    pub blas_count: usize,
    /// BLASes built this frame.
    pub blas_built: usize,
    /// Triangles in the BLASes built this frame.
    pub triangles_built: u64,
    /// TLAS instances this frame.
    pub instances: u32,
    /// TLAS capacity (instances).
    pub tlas_capacity: u32,
    /// CPU time to record the builds this frame, milliseconds.
    pub record_ms: f64,
    /// Sum of triangles over every BLAS alive.
    pub triangles_total: u64,
    /// Meshes whose BLAS build waits for a later frame (per-frame cap); not in the TLAS yet.
    pub blas_deferred: usize,
    /// BLASes rebuilt this frame because their mesh's blend moved (`morph_blas`); they share the
    /// per-frame cap with new builds and are not in `blas_built`.
    pub blas_rebuilt: usize,
}

struct BlasEntry {
    blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    stride: u64,
    built: bool,
    /// Built from the per-mesh position buffer (`morph_blas`), not the mesh vertex buffer.
    morph: bool,
    /// Blend the BLAS was last built at.
    built_t: f32,
    layout: VertexLayout,
}

/// Per vertex buffer of a morph layout: the geomorphed positions the BLASes are built from.
struct MorphPositions {
    buf: wgpu::Buffer,
    /// Blend the buffer was last written at.
    written_t: f32,
}

/// A morph BLAS is rebuilt when its mesh's blend moved by more than this since its last build.
const MORPH_REBUILD_THRESHOLD: f32 = 0.05;

/// Key of a BLAS: vertex buffer, index buffer, first index, index count.
type BlasKey = (BufferId, Option<BufferId>, u32, u32);

/// BLAS builds per frame. 8 x ~0.13 ms (ADR-0029) keeps the AS build span near 1 ms in a
/// streaming burst (measured in 16-04b); 0 means unlimited.
const DEFAULT_BLAS_BUILDS_PER_FRAME: usize = 8;

pub(crate) struct RtScene {
    blas: HashMap<BlasKey, BlasEntry>,
    tlas: Option<wgpu::Tlas>,
    tlas_capacity: u32,
    prev_instances: usize,
    stats: RtStats,
    blas_cap: usize,
    morph_kernel: Option<MorphKernel>,
    morph_pos: HashMap<BufferId, MorphPositions>,
}

impl Default for RtScene {
    fn default() -> Self {
        let blas_cap = match std::env::var("ARC_RT_BLAS_PER_FRAME") {
            Ok(v) => v.trim().parse().unwrap_or_else(|_| {
                tracing::warn!("ARC_RT_BLAS_PER_FRAME={v:?} is not a count; using the default");
                DEFAULT_BLAS_BUILDS_PER_FRAME
            }),
            Err(_) => DEFAULT_BLAS_BUILDS_PER_FRAME,
        };
        Self {
            blas: HashMap::new(),
            tlas: None,
            tlas_capacity: 0,
            prev_instances: 0,
            stats: RtStats::default(),
            blas_cap,
            morph_kernel: None,
            morph_pos: HashMap::new(),
        }
    }
}

/// Choose this frame's builds from the pending (key, distance) pairs: each key once (nearest
/// draw), nearest first, ties by key; `cap` 0 means all. Returns the keys and how many are left.
fn schedule_builds(pending: &mut Vec<(BlasKey, f32)>, cap: usize) -> (Vec<BlasKey>, usize) {
    pending.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pending.dedup_by_key(|p| p.0);
    pending.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let take = if cap == 0 {
        pending.len()
    } else {
        cap.min(pending.len())
    };
    (
        pending[..take].iter().map(|p| p.0).collect(),
        pending.len() - take,
    )
}

/// Row-major 3x4 transform of a column-major `Mat4`.
pub(crate) fn transform_3x4(m: &Mat4) -> [f32; 12] {
    let c = m.to_cols_array_2d();
    let mut out = [0.0f32; 12];
    for r in 0..3 {
        for col in 0..4 {
            out[r * 4 + col] = c[col][r];
        }
    }
    out
}

/// Layouts that carry a surface (position first, a normal after).
pub(crate) fn casts(layout: VertexLayout) -> bool {
    !matches!(layout, VertexLayout::PosColor)
}

impl RtScene {
    pub(crate) fn stats(&self) -> RtStats {
        self.stats
    }

    #[cfg(test)]
    pub(crate) fn set_blas_cap(&mut self, cap: usize) {
        self.blas_cap = cap;
    }

    #[cfg(test)]
    pub(crate) fn morph_pos_len(&self) -> usize {
        self.morph_pos.len()
    }

    pub(crate) fn tlas(&self) -> Option<&wgpu::Tlas> {
        self.tlas.as_ref()
    }

    /// Drop the acceleration structures that were built from a destroyed vertex buffer.
    pub(crate) fn forget_buffer(&mut self, id: BufferId) {
        self.blas.retain(|k, _| k.0 != id && k.1 != Some(id));
        self.morph_pos.remove(&id);
    }

    /// Create missing BLASes, record their builds and the TLAS build for this frame's draws.
    /// Returns false when there is nothing to trace against.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        draws: &[&DrawCommand],
        buffers: &HashMap<BufferId, wgpu::Buffer>,
        morph_blas: bool,
    ) -> bool {
        let t0 = Instant::now();
        let mut stats = RtStats {
            instances: draws.len() as u32,
            ..RtStats::default()
        };
        // 1. Missing BLASes.
        let mut keys: Vec<BlasKey> = Vec::with_capacity(draws.len());
        for d in draws {
            let m = &d.mesh;
            let key: BlasKey = (
                m.vertex_buffer,
                m.index.map(|i| i.buffer),
                m.index.map_or(0, |i| i.first),
                m.index.map_or(m.vertex_count, |i| i.count),
            );
            keys.push(key);
            let morph = morph_blas && is_morph_layout(m.layout);
            if self.blas.contains_key(&key) {
                continue;
            }
            let size = wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: m.vertex_count,
                index_format: m.index.map(|_| wgpu::IndexFormat::Uint32),
                index_count: m.index.map(|i| i.count),
                flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
            };
            let blas = device.create_blas(
                &wgpu::CreateBlasDescriptor {
                    label: Some("mesh-blas"),
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                },
                wgpu::BlasGeometrySizeDescriptors::Triangles {
                    descriptors: vec![size.clone()],
                },
            );
            self.blas.insert(
                key,
                BlasEntry {
                    blas,
                    size,
                    stride: if morph { 12 } else { m.layout.stride() },
                    built: false,
                    morph,
                    built_t: 0.0,
                    layout: m.layout,
                },
            );
        }
        // 2. Build the new ones, at most `blas_cap` per frame, nearest first (vertex and index
        // buffers need BLAS_INPUT usage; the backend adds it when ray tracing is active).
        let mut pending: Vec<(BlasKey, f32)> = Vec::new();
        // Blend of the nearest draw of each pending key (what the raster draws at).
        let mut want_t: HashMap<BlasKey, (f32, f32)> = HashMap::new();
        for (d, k) in draws.iter().zip(&keys) {
            if let Some(e) = self.blas.get(k)
                && (!e.built || (e.morph && (d.morph - e.built_t).abs() > MORPH_REBUILD_THRESHOLD))
                && buffers.get(&k.0).is_some_and(|b| {
                    !e.morph || b.size() >= d.mesh.layout.stride() * u64::from(d.mesh.vertex_count)
                })
                && k.1.is_none_or(|b| buffers.contains_key(&b))
            {
                let dist = d.model.w_axis.truncate().length();
                pending.push((*k, dist));
                let w = want_t.entry(*k).or_insert((dist, d.morph));
                if dist < w.0 {
                    *w = (dist, d.morph);
                }
            }
        }
        let (build_keys, deferred) = schedule_builds(&mut pending, self.blas_cap);
        stats.blas_deferred = deferred;
        // Morph BLASes: write each vertex buffer's positions once at the blend of its nearest
        // build key, in one compute pass ahead of the builds (same encoder, so wgpu orders the
        // storage write before the BLAS read).
        let mut vb_t: HashMap<BufferId, (f32, f32)> = HashMap::new();
        for k in build_keys.iter().filter(|k| self.blas[*k].morph) {
            let (dist, t) = want_t[k];
            let w = vb_t.entry(k.0).or_insert((dist, t));
            if dist < w.0 {
                *w = (dist, t);
            }
        }
        if !vb_t.is_empty() {
            let kernel = self
                .morph_kernel
                .get_or_insert_with(|| MorphKernel::new(device));
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt-morph-positions"),
                timestamp_writes: None,
            });
            for (vb, (_, t)) in &vb_t {
                let key = build_keys
                    .iter()
                    .find(|k| k.0 == *vb)
                    .expect("vb of a build key");
                let (count, layout) = (self.blas[key].size.vertex_count, self.blas[key].layout);
                let pos = self.morph_pos.entry(*vb).or_insert_with(|| MorphPositions {
                    buf: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("rt-morph-positions"),
                        size: 12 * u64::from(count),
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::BLAS_INPUT,
                        mapped_at_creation: false,
                    }),
                    written_t: f32::NAN,
                });
                if pos.written_t != *t
                    && kernel.dispatch(device, &mut pass, &buffers[vb], &pos.buf, layout, count, *t)
                {
                    pos.written_t = *t;
                }
            }
        }
        {
            let mut entries = Vec::with_capacity(build_keys.len());
            for k in &build_keys {
                let e = &self.blas[k];
                let vb = if e.morph {
                    &self.morph_pos[&k.0].buf
                } else {
                    &buffers[&k.0]
                };
                let ib = k.1.map(|b| &buffers[&b]);
                entries.push(wgpu::BlasBuildEntry {
                    blas: &e.blas,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                        wgpu::BlasTriangleGeometry {
                            size: &e.size,
                            vertex_buffer: vb,
                            first_vertex: 0,
                            vertex_stride: e.stride,
                            index_buffer: ib,
                            first_index: ib.map(|_| k.2),
                            transform_buffer: None,
                            transform_buffer_offset: None,
                        },
                    ]),
                });
                stats.triangles_built +=
                    u64::from(e.size.index_count.unwrap_or(e.size.vertex_count) / 3);
            }
            stats.blas_rebuilt = build_keys.iter().filter(|k| self.blas[*k].built).count();
            stats.blas_built = entries.len() - stats.blas_rebuilt;
            // 3. TLAS: grow when needed, then set this frame's instances.
            let need = draws.len() as u32;
            if self.tlas.is_none() || need > self.tlas_capacity {
                self.tlas_capacity = need.next_power_of_two().max(64);
                self.tlas = Some(device.create_tlas(&wgpu::CreateTlasDescriptor {
                    label: Some("scene-tlas"),
                    max_instances: self.tlas_capacity,
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                }));
                self.prev_instances = 0;
            }
            let tlas = self.tlas.as_mut().expect("tlas created above");
            let mut count = 0usize;
            for (d, k) in draws.iter().zip(&keys) {
                let Some(e) = self.blas.get(k) else { continue };
                if !e.built && !build_keys.contains(k) {
                    continue;
                }
                if let Some(slot) = tlas.get_mut_single(count) {
                    *slot = Some(wgpu::TlasInstance::new(
                        &e.blas,
                        transform_3x4(&d.model),
                        0,
                        0xFF,
                    ));
                    count += 1;
                }
            }
            for i in count..self.prev_instances {
                if let Some(slot) = tlas.get_mut_single(i) {
                    *slot = None;
                }
            }
            self.prev_instances = count;
            stats.instances = count as u32;
            stats.tlas_capacity = self.tlas_capacity;
            if count > 0 {
                encoder.build_acceleration_structures(entries.iter(), std::iter::once(&*tlas));
            }
        }
        for k in &build_keys {
            if let Some(e) = self.blas.get_mut(k) {
                e.built = true;
                if let Some(pos) = self.morph_pos.get(&k.0).filter(|_| e.morph) {
                    e.built_t = pos.written_t;
                }
            }
        }
        stats.blas_count = self.blas.len();
        stats.triangles_total = self
            .blas
            .values()
            .map(|e| u64::from(e.size.index_count.unwrap_or(e.size.vertex_count) / 3))
            .sum();
        stats.record_ms = t0.elapsed().as_secs_f64() * 1.0e3;
        self.stats = stats;
        stats.instances > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_is_row_major_with_translation_last() {
        let m = Mat4::from_translation(glam::Vec3::new(1.0, 2.0, 3.0));
        let t = transform_3x4(&m);
        assert_eq!(t, [1., 0., 0., 1., 0., 1., 0., 2., 0., 0., 1., 3.]);
    }

    fn keys(n: usize) -> Vec<BlasKey> {
        let mut t = engine_render::ResourceTable::new();
        let d = engine_render::BufferDesc {
            label: "k",
            usage: engine_render::BufferUsage::Vertex,
        };
        (0..n)
            .map(|_| (t.alloc_buffer(&d, &[0; 4]).unwrap(), None, 0, 3))
            .collect()
    }

    #[test]
    fn burst_of_100_drains_in_13_frames_nearest_first() {
        let mut left: Vec<(BlasKey, f32)> = keys(100)
            .into_iter()
            .enumerate()
            .map(|(n, k)| (k, n as f32 + 1.0))
            .collect();
        let mut frames = 0;
        let mut last = 0.0f32;
        while !left.is_empty() {
            let (b, deferred) = schedule_builds(&mut left, 8);
            assert!(b.len() <= 8);
            assert_eq!(deferred, left.len() - b.len());
            for k in &b {
                let d = left.iter().find(|p| p.0 == *k).unwrap().1;
                assert!(d > last, "nearest first across frames");
            }
            last = left.iter().find(|p| p.0 == *b.last().unwrap()).unwrap().1;
            left.retain(|p| !b.contains(&p.0));
            frames += 1;
        }
        assert_eq!(frames, 13);
    }

    #[test]
    fn order_ties_dupes_and_unlimited() {
        let k = keys(3);
        let mut p = vec![
            (k[2], 5.0),
            (k[0], 5.0),
            (k[1], 9.0),
            (k[1], 1.0),
            (k[2], 7.0),
        ];
        let (b, d) = schedule_builds(&mut p, 0);
        assert_eq!((b, d), (vec![k[1], k[0], k[2]], 0));
        let mut p = vec![(k[0], 2.0), (k[1], 1.0)];
        assert_eq!(schedule_builds(&mut p, 1), (vec![k[1]], 1));
    }

    #[test]
    fn unlit_layout_does_not_cast() {
        assert!(!casts(VertexLayout::PosColor));
        assert!(casts(VertexLayout::PosNormalUvMorphColor));
    }
}
