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

use engine_render::{BufferId, DrawCommand, FramePacket, Mat4, VertexLayout};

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
}

struct BlasEntry {
    blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    stride: u64,
    built: bool,
}

/// Key of a BLAS: vertex buffer, index buffer, first index, index count.
type BlasKey = (BufferId, Option<BufferId>, u32, u32);

#[derive(Default)]
pub(crate) struct RtScene {
    blas: HashMap<BlasKey, BlasEntry>,
    tlas: Option<wgpu::Tlas>,
    tlas_capacity: u32,
    prev_instances: usize,
    stats: RtStats,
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
fn casts(layout: VertexLayout) -> bool {
    !matches!(layout, VertexLayout::PosColor)
}

impl RtScene {
    pub(crate) fn stats(&self) -> RtStats {
        self.stats
    }

    pub(crate) fn tlas(&self) -> Option<&wgpu::Tlas> {
        self.tlas.as_ref()
    }

    /// Drop the acceleration structures that were built from a destroyed vertex buffer.
    pub(crate) fn forget_buffer(&mut self, id: BufferId) {
        self.blas.retain(|k, _| k.0 != id && k.1 != Some(id));
    }

    /// Create missing BLASes, record their builds and the TLAS build for this frame's draws.
    /// Returns false when there is nothing to trace against.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        packet: &FramePacket,
        buffers: &HashMap<BufferId, wgpu::Buffer>,
    ) -> bool {
        let t0 = Instant::now();
        let draws: Vec<&DrawCommand> = packet
            .passes
            .iter()
            .flat_map(|p| p.draws.iter())
            .filter(|d| casts(d.mesh.layout) && d.mesh.vertex_count >= 3)
            .collect();
        let mut stats = RtStats {
            instances: draws.len() as u32,
            ..RtStats::default()
        };
        // 1. Missing BLASes.
        let mut keys: Vec<BlasKey> = Vec::with_capacity(draws.len());
        for d in &draws {
            let m = &d.mesh;
            let key: BlasKey = (
                m.vertex_buffer,
                m.index.map(|i| i.buffer),
                m.index.map_or(0, |i| i.first),
                m.index.map_or(m.vertex_count, |i| i.count),
            );
            keys.push(key);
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
                    stride: m.layout.stride(),
                    built: false,
                },
            );
        }
        // 2. Build the new ones (vertex and index buffers need BLAS_INPUT usage; the backend adds
        // it when ray tracing is active).
        let mut build_keys: Vec<BlasKey> = Vec::new();
        for k in &keys {
            if let Some(e) = self.blas.get(k)
                && !e.built
                && !build_keys.contains(k)
                && buffers.contains_key(&k.0)
                && k.1.is_none_or(|b| buffers.contains_key(&b))
            {
                build_keys.push(*k);
            }
        }
        {
            let mut entries = Vec::with_capacity(build_keys.len());
            for k in &build_keys {
                let e = &self.blas[k];
                let vb = &buffers[&k.0];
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
                stats.triangles_built += u64::from(
                    e.size
                        .index_count
                        .unwrap_or(e.size.vertex_count)
                        / 3,
                );
            }
            stats.blas_built = entries.len();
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

    #[test]
    fn unlit_layout_does_not_cast() {
        assert!(!casts(VertexLayout::PosColor));
        assert!(casts(VertexLayout::PosNormalUvMorphColor));
    }
}
