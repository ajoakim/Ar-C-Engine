//! Instanced drawing input, extraction and the CPU twin of the instance cull (Phase 24).
//! No GPU API types.
//!
//! An app describes many copies of one mesh and material as an [`InstanceBatch`] in f64 world
//! space; [`extract_instances`] turns it into camera-relative f32 models like [`crate::extract`]
//! does for single items. The backend draws one bucket per batch. [`cull_instances`] is the
//! reference of the GPU cull kernel (`instance_cull.wgsl`, the same `f32` arithmetic): a
//! bounding-sphere test against the six view planes and an optional distance limit.

use engine_math::{FrameRegistry, Vec3, WorldPos};
use glam::{Mat4, Quat, Vec4};

use crate::camera::Camera;
use crate::compute::{ComputeWorkload, GpuCapabilities};
use crate::error::RenderError;
use crate::handles::{MeshHandle, PipelineId, TextureId};
use crate::material::{MaterialId, MaterialTable};

/// Workgroup size of the instance cull kernel.
pub const INSTANCE_CULL_WORKGROUP: u32 = 64;
/// Most batches (draw buckets) one frame can carry.
pub const MAX_INSTANCE_BATCHES: usize = 256;

/// Most shadow proxies one batch can carry.
pub const MAX_SHADOW_LODS: usize = 3;

/// A cheaper mesh a far shadow cascade may draw in place of a batch's own (v1.41, ADR-0154).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLod {
    /// The proxy (indexed, lit layout, same local space as the batch's mesh).
    pub mesh: MeshHandle,
    /// Largest distance in metres, in the mesh's local space (times the instance scale), by which
    /// the proxy's surface may lie from the batch's own mesh.
    pub error: f32,
}

/// One placed copy of a batch's mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceTransform {
    /// World position.
    pub position: WorldPos,
    /// Rotation.
    pub rotation: Quat,
    /// Scale.
    pub scale: Vec3,
}

/// Many instances of one mesh and material (app input, world space).
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceBatch {
    /// Mesh to draw (indexed, lit layout).
    pub mesh: MeshHandle,
    /// Material.
    pub material: MaterialId,
    /// Centre of the mesh's local bounding sphere.
    pub bound_center: Vec3,
    /// Radius of the mesh's local bounding sphere.
    pub bound_radius: f32,
    /// The instances.
    pub items: Vec<InstanceTransform>,
    /// Proxies for the far shadow cascades (`ShadowSettings::lod_angle`); at most
    /// [`MAX_SHADOW_LODS`] are used. Empty draws the batch's own mesh in every cascade.
    pub shadow_lods: Vec<ShadowLod>,
}

/// Bounding sphere (centre of the box, farthest vertex) of mesh positions.
#[must_use]
pub fn bounding_sphere(positions: impl Iterator<Item = [f32; 3]> + Clone) -> (Vec3, f32) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in positions.clone() {
        lo = lo.min(Vec3::from(p));
        hi = hi.max(Vec3::from(p));
    }
    if lo.x > hi.x {
        return (Vec3::ZERO, 0.0);
    }
    let c = (lo + hi) * 0.5;
    (
        c,
        positions
            .map(|p| (Vec3::from(p) - c).length())
            .fold(0.0, f32::max),
    )
}

/// One extracted bucket: camera-relative models and the resolved material.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedBatch {
    /// Mesh.
    pub mesh: MeshHandle,
    /// Instanced pipeline.
    pub pipeline: PipelineId,
    /// Linear RGBA base colour.
    pub base_color: [f32; 4],
    /// Base colour texture.
    pub texture: Option<TextureId>,
    /// Local bounding sphere centre.
    pub bound_center: Vec3,
    /// Local bounding sphere radius.
    pub bound_radius: f32,
    /// Camera-relative model matrices.
    pub models: Vec<Mat4>,
    /// Proxies for the far shadow cascades, at most [`MAX_SHADOW_LODS`].
    pub shadow_lods: Vec<ShadowLod>,
}

/// How the backend draws the extracted batches. Everything is off by default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceSettings {
    /// Projection times rotation-only view (the scene's `view_proj`).
    pub view_proj: Mat4,
    /// Cull on the GPU into indirect draws; off culls with the CPU twin and issues direct draws.
    pub gpu_cull: bool,
    /// Drop instances farther than this many metres (0 disables).
    pub max_distance: f32,
    /// Two-phase occlusion culling against a depth pyramid (needs `gpu_cull`; default off).
    pub occlusion: bool,
    /// Cull the shadow casters of every shadow layer (cascade or light face) against that
    /// layer's own frustum on the GPU, so a layer draws only the instances it can shade (needs
    /// `gpu_cull` and indirect first-instance support; default off, which draws every instance
    /// into every layer).
    pub shadow_cull: bool,
    /// Skip the non-instanced draws whose mesh bounds (`RenderBackend::set_mesh_bounds`) lie
    /// outside the camera frustum in the scene pass (default off: every draw is recorded).
    pub draw_cull: bool,
}

impl Default for InstanceSettings {
    fn default() -> Self {
        Self {
            view_proj: Mat4::IDENTITY,
            gpu_cull: false,
            max_distance: 0.0,
            occlusion: false,
            shadow_cull: false,
            draw_cull: false,
        }
    }
}

/// Extract camera-relative batches; positions are subtracted in f64 before the f32 cast.
///
/// # Errors
/// Fails on a non-finite transform, an unknown material or more than [`MAX_INSTANCE_BATCHES`].
pub fn extract_instances(
    frames: &FrameRegistry,
    camera: &Camera,
    batches: &[InstanceBatch],
    materials: &MaterialTable,
    pipeline: PipelineId,
) -> Result<Vec<ExtractedBatch>, RenderError> {
    if batches.len() > MAX_INSTANCE_BATCHES {
        return Err(RenderError::TooManyDraws {
            count: batches.len(),
            max: MAX_INSTANCE_BATCHES,
        });
    }
    let one = |b: &InstanceBatch| -> Result<ExtractedBatch, RenderError> {
        let material = materials.get(b.material)?;
        let mut models = Vec::with_capacity(b.items.len());
        for t in &b.items {
            let rel = frames.camera_relative_f32(t.position, camera.position)?;
            let m = Mat4::from_scale_rotation_translation(t.scale, t.rotation, rel);
            if !m.is_finite() {
                return Err(RenderError::NonFiniteTransform);
            }
            models.push(m);
        }
        Ok(ExtractedBatch {
            mesh: b.mesh,
            pipeline,
            base_color: material.base_color,
            texture: material.base_color_texture,
            bound_center: b.bound_center,
            bound_radius: b.bound_radius,
            models,
            shadow_lods: b
                .shadow_lods
                .iter()
                .copied()
                .take(MAX_SHADOW_LODS)
                .collect(),
        })
    };
    // One matrix per instance per frame is the largest CPU cost of a crowded scene (89 000
    // instances took 3 ms): the buckets are split over a few threads, in order (v1.37, ADR-0150).
    let total: usize = batches.iter().map(|b| b.items.len()).sum();
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    if total < PARALLEL_EXTRACT_MIN || threads < 2 {
        return batches.iter().map(one).collect();
    }
    // Chunks of about equal instance count, never splitting a bucket.
    let mut cuts = vec![0usize];
    let mut acc = 0usize;
    for (i, b) in batches.iter().enumerate() {
        acc += b.items.len();
        if acc * threads >= total * cuts.len() && i + 1 < batches.len() {
            cuts.push(i + 1);
        }
    }
    cuts.push(batches.len());
    let parts: Vec<Result<Vec<ExtractedBatch>, RenderError>> = std::thread::scope(|s| {
        let handles: Vec<_> = cuts
            .windows(2)
            .map(|w| {
                let chunk = &batches[w[0]..w[1]];
                let one = &one;
                s.spawn(move || chunk.iter().map(one).collect::<Result<Vec<_>, _>>())
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(RenderError::Backend("instance extraction panicked".into()))
                })
            })
            .collect()
    });
    let mut out = Vec::with_capacity(batches.len());
    for p in parts {
        out.extend(p?);
    }
    Ok(out)
}

/// Fewest instances in a frame for which the extraction is split over threads.
const PARALLEL_EXTRACT_MIN: usize = 8192;

/// Frame inputs of the instance cull: six inward view planes (camera-relative, normalised) and
/// the distance limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceCullFrame {
    /// Planes `[a, b, c, d]`, inside is `a x + b y + c z + d >= 0`.
    pub planes: [[f32; 4]; 6],
    /// Distance limit in metres, 0 for none.
    pub max_distance: f32,
}

impl InstanceCullFrame {
    /// Planes of the clip volume of `view_proj` (clip depth 0..w, so the reverse-Z infinite far
    /// plane is `z >= 0`).
    #[must_use]
    pub fn new(view_proj: &Mat4, max_distance: f32) -> Self {
        let r = [
            view_proj.row(0),
            view_proj.row(1),
            view_proj.row(2),
            view_proj.row(3),
        ];
        let raw: [Vec4; 6] = [
            r[3] + r[0],
            r[3] - r[0],
            r[3] + r[1],
            r[3] - r[1],
            r[2],
            r[3] - r[2],
        ];
        let planes = raw.map(|p| {
            let l = p.truncate().length();
            if l > 0.0 {
                (p / l).to_array()
            } else {
                p.to_array()
            }
        });
        Self {
            planes,
            max_distance,
        }
    }
}

/// Whether the sphere (`center`, `radius` local) under `model` may be visible. The arithmetic
/// of the kernel: world centre, radius scaled by the largest axis scale, six plane tests,
/// distance from the camera (the origin).
#[must_use]
pub fn instance_visible(
    frame: &InstanceCullFrame,
    center: Vec3,
    radius: f32,
    model: &Mat4,
) -> bool {
    let c = model.transform_point3(center);
    let s = model
        .x_axis
        .truncate()
        .length()
        .max(model.y_axis.truncate().length())
        .max(model.z_axis.truncate().length());
    let r = radius * s;
    for p in &frame.planes {
        if p[0] * c.x + p[1] * c.y + p[2] * c.z + p[3] < -r {
            return false;
        }
    }
    !(frame.max_distance > 0.0 && c.length() - r > frame.max_distance)
}

/// Indices of the visible instances in input order (the CPU twin of the kernel).
#[must_use]
pub fn cull_instances(
    frame: &InstanceCullFrame,
    center: Vec3,
    radius: f32,
    models: &[Mat4],
) -> Vec<u32> {
    models
        .iter()
        .enumerate()
        .filter(|(_, m)| instance_visible(frame, center, radius, m))
        .map(|(i, _)| i as u32)
        .collect()
}

/// Input of the instance cull workload (one bucket).
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceCullInput {
    /// Frame data.
    pub frame: InstanceCullFrame,
    /// Local bounding sphere centre.
    pub center: Vec3,
    /// Local bounding sphere radius.
    pub radius: f32,
    /// Camera-relative models.
    pub models: Vec<Mat4>,
}

/// The instance cull as a workload; the output is the visibility of each instance.
#[derive(Debug, Clone, Copy, Default)]
pub struct InstanceCullWorkload;

impl ComputeWorkload for InstanceCullWorkload {
    type Input = InstanceCullInput;
    type Output = Vec<bool>;

    fn name(&self) -> &'static str {
        "instance-cull"
    }

    fn supported(&self, caps: &GpuCapabilities) -> bool {
        caps.instance_cull()
    }

    fn cpu(&self, input: &InstanceCullInput) -> Vec<bool> {
        input
            .models
            .iter()
            .map(|m| instance_visible(&input.frame, input.center, input.radius, m))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(max_distance: f32) -> InstanceCullFrame {
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 1.0, 0.1);
        InstanceCullFrame::new(&proj, max_distance)
    }

    fn at(x: f32, y: f32, z: f32) -> Mat4 {
        Mat4::from_translation(Vec3::new(x, y, z))
    }

    #[test]
    fn frustum_keeps_inside_and_drops_behind_and_beside() {
        let f = frame(0.0);
        assert!(instance_visible(&f, Vec3::ZERO, 1.0, &at(0.0, 0.0, -10.0)));
        assert!(!instance_visible(&f, Vec3::ZERO, 1.0, &at(0.0, 0.0, 10.0)));
        assert!(!instance_visible(
            &f,
            Vec3::ZERO,
            1.0,
            &at(50.0, 0.0, -10.0)
        ));
        // a sphere straddling the side plane stays
        assert!(instance_visible(&f, Vec3::ZERO, 2.0, &at(7.0, 0.0, -10.0)));
        // very far is kept: the far plane is at infinity
        assert!(instance_visible(&f, Vec3::ZERO, 1.0, &at(0.0, 0.0, -1.0e7)));
    }

    #[test]
    fn distance_limit_and_scale() {
        let f = frame(100.0);
        assert!(instance_visible(&f, Vec3::ZERO, 1.0, &at(0.0, 0.0, -50.0)));
        assert!(!instance_visible(
            &f,
            Vec3::ZERO,
            1.0,
            &at(0.0, 0.0, -150.0)
        ));
        // scale 60 makes the radius reach back under the limit
        let m = at(0.0, 0.0, -150.0) * Mat4::from_scale(Vec3::splat(60.0));
        assert!(instance_visible(&f, Vec3::ZERO, 1.0, &m));
    }

    #[test]
    fn cull_instances_matches_workload() {
        let f = frame(0.0);
        let models: Vec<Mat4> = (0..40)
            .map(|i| at((i as f32 - 20.0) * 3.0, 0.0, -10.0 - i as f32))
            .collect();
        let idx = cull_instances(&f, Vec3::ZERO, 0.5, &models);
        let w = InstanceCullWorkload.cpu(&InstanceCullInput {
            frame: f,
            center: Vec3::ZERO,
            radius: 0.5,
            models,
        });
        let from_w: Vec<u32> = (0..w.len() as u32).filter(|&i| w[i as usize]).collect();
        assert_eq!(idx, from_w);
        assert!(!idx.is_empty() && idx.len() < 40);
    }

    #[test]
    fn bounding_sphere_of_a_cube() {
        let pts = [[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], [1.0, -1.0, 1.0]];
        let (c, r) = bounding_sphere(pts.iter().copied());
        assert_eq!(c, Vec3::ZERO);
        assert!((r - 3.0f32.sqrt()).abs() < 1e-6);
        assert_eq!(bounding_sphere(std::iter::empty()), (Vec3::ZERO, 0.0));
    }
}
