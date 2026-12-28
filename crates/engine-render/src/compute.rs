//! GPU compute facility types shared by backends: negotiated capabilities and the culling
//! contract with its CPU reference (ADR-0028). No GPU API types.
//!
//! Rule (pillar GC of the advanced roadmap): a CPU function stays the single source of truth for
//! anything gameplay reads. The GPU kernels here only decide what to draw; they never feed back.
//! Every kernel has a CPU twin in this file that runs the same arithmetic in `f32`, used as the
//! fallback when the adapter cannot run compute and as the parity reference in tests.

/// What the adapter and device can do, negotiated once when the backend is created. All flags are
/// false for backends that cannot run compute (the null backend, GL without compute).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GpuCapabilities {
    /// Graphics API name, for example `Vulkan`, `Dx12`, `Metal`, `Gl`; empty when unknown.
    pub backend: String,
    /// Adapter name as the driver reports it; empty when unknown.
    pub adapter: String,
    /// The adapter is a software rasteriser (WARP, lavapipe): correct but not a performance
    /// reference.
    pub software: bool,
    /// Compute shaders and storage buffers are available (downlevel `COMPUTE_SHADERS`).
    pub compute: bool,
    /// Indirect draw and dispatch commands are available (downlevel `INDIRECT_EXECUTION`).
    pub indirect: bool,
    /// Timestamp queries can time passes (`TIMESTAMP_QUERY` enabled on the device).
    pub timestamp_query: bool,
    /// Indirect draws may carry a non-zero first instance (native only, not GL).
    pub indirect_first_instance: bool,
    /// One call can issue many indirect draws (native only; the CPU loop is the fallback).
    pub multi_draw_indirect: bool,
    /// Subgroup (wave) operations in compute shaders (native only).
    pub subgroups: bool,
    /// Hardware ray queries (experimental, opt-in with `ARC_RT=1`).
    pub ray_query: bool,
    /// BC block-compressed textures can be created (desktop GPUs). Colour payloads may use them;
    /// absent means the uncompressed path (DEC-05).
    pub texture_bc: bool,
    /// ASTC block-compressed textures can be created (mobile and Apple GPUs). Same fallback.
    pub texture_astc: bool,
    /// `Rgba8Unorm` can be written as a storage texture from compute (the tile array texture
    /// output; otherwise kernels write a buffer, see `choose_tile_output`).
    pub storage_rgba8: bool,
    /// Largest `workgroup_size.x` of a compute shader.
    pub max_workgroup_size_x: u32,
    /// Largest number of invocations of one workgroup.
    pub max_invocations_per_workgroup: u32,
    /// Largest storage buffer binding in bytes.
    pub max_storage_buffer_binding: u64,
    /// Storage buffers one shader stage can bind.
    pub max_storage_buffers_per_stage: u32,
}

impl GpuCapabilities {
    /// Every optional capability with whether it is on and what the engine does when it is off
    /// (CAP-02). The default render path needs none of them: compute and indirect execution are
    /// base wgpu features, not listed here.
    #[must_use]
    pub fn fallbacks(&self) -> [(&'static str, bool, &'static str); 7] {
        [
            (
                "timestamp queries",
                self.timestamp_query,
                "CPU timers (encode time per pass)",
            ),
            (
                "indirect first instance",
                self.indirect_first_instance,
                "draw per instance range",
            ),
            (
                "multi-draw indirect",
                self.multi_draw_indirect,
                "one indirect draw per call",
            ),
            ("subgroups", self.subgroups, "workgroup-shared reductions"),
            ("ray query", self.ray_query, "raster shadows and AO"),
            (
                "texture compression BC",
                self.texture_bc,
                "uncompressed textures",
            ),
            (
                "texture compression ASTC",
                self.texture_astc,
                "uncompressed textures",
            ),
        ]
    }

    /// Plain-text lines for telemetry and the overlay: adapter, backend, then one line listing
    /// the negotiated optional capabilities and the fallback of every missing one.
    #[must_use]
    pub fn summary_lines(&self) -> Vec<String> {
        let name = if self.adapter.is_empty() {
            "unknown"
        } else {
            &self.adapter
        };
        let backend = if self.backend.is_empty() {
            "unknown"
        } else {
            &self.backend
        };
        let on: Vec<&str> = self
            .fallbacks()
            .iter()
            .filter(|f| f.1)
            .map(|f| f.0)
            .collect();
        let off: Vec<String> = self
            .fallbacks()
            .iter()
            .filter(|f| !f.1)
            .map(|f| format!("{} -> {}", f.0, f.2))
            .collect();
        let mut lines = vec![
            format!(
                "adapter: {name} ({backend}{})",
                if self.software { ", software" } else { "" }
            ),
            format!("compute: {}  gpu cull: {}", self.compute, self.gpu_cull()),
            format!(
                "optional on: {}",
                if on.is_empty() {
                    "none".into()
                } else {
                    on.join(", ")
                }
            ),
        ];
        lines.extend(off.into_iter().map(|o| format!("fallback: {o}")));
        lines
    }

    /// Whether the instance cull kernel can run (compute, indirect draws, four storage buffers
    /// and a 64-wide workgroup).
    #[must_use]
    pub fn instance_cull(&self) -> bool {
        self.compute
            && self.indirect
            && self.max_storage_buffers_per_stage >= 6
            && self.max_invocations_per_workgroup >= crate::instancing::INSTANCE_CULL_WORKGROUP
            && self.max_workgroup_size_x >= crate::instancing::INSTANCE_CULL_WORKGROUP
    }

    /// Whether the GPU culling kernel can run (compute, indirect draws, three storage buffers and
    /// a 64-wide workgroup).
    #[must_use]
    pub fn gpu_cull(&self) -> bool {
        self.compute
            && self.indirect
            && self.max_storage_buffers_per_stage >= 3
            && self.max_invocations_per_workgroup >= CULL_WORKGROUP
            && self.max_workgroup_size_x >= CULL_WORKGROUP
    }
}

/// Workgroup size of the culling kernel (items per group).
pub const CULL_WORKGROUP: u32 = 64;

/// Frame-level inputs of the culling test. The six view planes are in the camera-relative frame
/// (`[a, b, c, d]`, inward normals, `d` already includes the eye offset), so the test needs no
/// large numbers. The horizon test uses planet-centred values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CullFrame {
    /// View frustum planes, or `None` to skip the frustum test.
    pub planes: Option<[[f32; 4]; 6]>,
    /// Eye position in planet-centred coordinates (metres).
    pub eye: [f32; 3],
    /// Distance of the eye from the planet centre (metres).
    pub eye_radius: f32,
    /// Radius of the spherical occluder inside the terrain (metres); 0 disables the horizon test.
    pub occluder_radius: f32,
}

/// Static culling data of one drawn cell: a cone footprint around `dir` extruded between
/// `min_radius..max_radius`, plus a bounding sphere of radius `bound_radius` centred at
/// `dir * mid_radius`. Everything is set once when the cell's mesh is created.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CullBound {
    /// Unit direction of the cone axis.
    pub dir: [f32; 3],
    /// Cosine of the cone half angle.
    pub cos_delta: f32,
    /// Sine of the cone half angle.
    pub sin_delta: f32,
    /// Radius of the sphere centre shell (mid of the height range).
    pub mid_radius: f32,
    /// Outer radius of the extruded footprint (maximum height).
    pub max_radius: f32,
    /// Bounding sphere radius, already padded for the `f32` rounding of the centre.
    pub bound_radius: f32,
}

/// Slack in cosine added to the horizon comparison so that rounding in `f32` can only keep a
/// cell the exact test would cull, never cull one the exact test keeps.
pub const HORIZON_SLACK: f32 = 2.0e-6;

/// Padding in metres added to the bounding sphere for the rounding of the `f32` centre
/// (`dir * mid_radius - eye` at planet scale has an error of about one metre).
pub const BOUND_PAD_M: f32 = 4.0;

/// The culling test in `f32`, line for line the arithmetic of `shaders/cull.wgsl`: `true` when the
/// cell may be visible. Conservative: it keeps every cell the exact `f64` test keeps.
#[must_use]
pub fn cull_visible(frame: &CullFrame, b: &CullBound) -> bool {
    let e_len = frame.eye_radius;
    // The cell under the camera (the eye direction inside its cone) is never culled.
    let cos_t = if e_len > 0.0 {
        (frame.eye[0] * b.dir[0] + frame.eye[1] * b.dir[1] + frame.eye[2] * b.dir[2]) / e_len
    } else {
        1.0
    };
    if e_len <= 0.0 || cos_t >= b.cos_delta - HORIZON_SLACK {
        return true;
    }
    // Horizon (a sphere occluder), skipped inside the occluder or when disabled.
    if frame.occluder_radius > 0.0
        && e_len > frame.occluder_radius
        && b.max_radius > frame.occluder_radius
    {
        let s2 = 1.0 - cos_t * cos_t;
        let sin_t = if s2 > 0.0 { s2.sqrt() } else { 0.0 };
        let cos_phi = cos_t * b.cos_delta + sin_t * b.sin_delta;
        let cos_ae = frame.occluder_radius / e_len;
        let sin_ae = (1.0 - cos_ae * cos_ae).max(0.0).sqrt();
        let cos_a1 = frame.occluder_radius / b.max_radius;
        let sin_a1 = (1.0 - cos_a1 * cos_a1).max(0.0).sqrt();
        let cos_sum = cos_ae * cos_a1 - sin_ae * sin_a1;
        if cos_phi < cos_sum - HORIZON_SLACK {
            return false;
        }
    }
    if let Some(planes) = &frame.planes {
        let c = [
            b.dir[0] * b.mid_radius - frame.eye[0],
            b.dir[1] * b.mid_radius - frame.eye[1],
            b.dir[2] * b.mid_radius - frame.eye[2],
        ];
        for p in planes {
            if p[0] * c[0] + p[1] * c[1] + p[2] * c[2] + p[3] < -b.bound_radius {
                return false;
            }
        }
    }
    true
}

/// Visibility of every bound with the CPU reference (the fallback of the GPU kernel).
pub fn cull_all_cpu(frame: &CullFrame, bounds: &[CullBound], out: &mut Vec<bool>) {
    out.clear();
    out.extend(bounds.iter().map(|b| cull_visible(frame, b)));
}

/// Which implementation of a workload ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputePath {
    /// The GPU kernel.
    Gpu,
    /// The CPU twin (capability missing or the GPU run failed).
    Cpu,
}

/// A compute workload with a CPU twin (COMP-03). The CPU function is the reference: the GPU
/// kernel must match it within the workload's tolerance table, and the engine degrades to it
/// whenever [`ComputeWorkload::supported`] is false, without changing results beyond that
/// tolerance.
pub trait ComputeWorkload {
    /// What the workload reads.
    type Input;
    /// What it produces.
    type Output;
    /// Name for logs and telemetry.
    fn name(&self) -> &'static str;
    /// Whether the GPU kernel can run on this device.
    fn supported(&self, caps: &GpuCapabilities) -> bool;
    /// The CPU twin.
    fn cpu(&self, input: &Self::Input) -> Self::Output;
}

/// Runs `gpu` when the workload is supported and falls back to the CPU twin when it is not or
/// when the GPU run reports an error.
pub fn run_with_fallback<W: ComputeWorkload>(
    workload: &W,
    caps: &GpuCapabilities,
    input: &W::Input,
    gpu: impl FnOnce(&W::Input) -> Result<W::Output, crate::RenderError>,
) -> (W::Output, ComputePath) {
    if workload.supported(caps)
        && let Ok(out) = gpu(input)
    {
        return (out, ComputePath::Gpu);
    }
    (workload.cpu(input), ComputePath::Cpu)
}

/// Input of the culling workload.
#[derive(Debug, Clone, PartialEq)]
pub struct CullInput {
    /// Frame-level culling data.
    pub frame: CullFrame,
    /// One bound per draw.
    pub bounds: Vec<CullBound>,
}

/// The culling kernel as a workload: output is the visibility of each bound.
#[derive(Debug, Clone, Copy, Default)]
pub struct CullWorkload;

impl ComputeWorkload for CullWorkload {
    type Input = CullInput;
    type Output = Vec<bool>;

    fn name(&self) -> &'static str {
        "cull"
    }

    fn supported(&self, caps: &GpuCapabilities) -> bool {
        caps.gpu_cull()
    }

    fn cpu(&self, input: &CullInput) -> Vec<bool> {
        let mut out = Vec::new();
        cull_all_cpu(&input.frame, &input.bounds, &mut out);
        out
    }
}

/// Tolerance of one output field between the CPU twin and the GPU kernel: a value is a
/// violation when it differs by more than `abs + rel * |cpu|`; the field passes when at most
/// `max_bad_fraction` of its values are violations (0 means exact).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance {
    /// Output field name.
    pub field: &'static str,
    /// Absolute allowance.
    pub abs: f64,
    /// Relative allowance (of the CPU value).
    pub rel: f64,
    /// Fraction of values allowed to violate (rounding at a decision threshold).
    pub max_bad_fraction: f64,
}

/// Outcome of comparing one field.
#[derive(Debug, Clone, PartialEq)]
pub struct ParityReport {
    /// Field name.
    pub field: &'static str,
    /// Values compared.
    pub total: usize,
    /// Values outside the tolerance.
    pub bad: usize,
    /// Largest absolute difference seen.
    pub max_abs_diff: f64,
    /// Whether the field is within its tolerance.
    pub passed: bool,
}

/// Compares one field of a CPU and a GPU result under `tol`. Different lengths fail.
#[must_use]
pub fn compare_field(tol: &Tolerance, cpu: &[f64], gpu: &[f64]) -> ParityReport {
    let mut bad = 0usize;
    let mut max_abs_diff = 0.0f64;
    for (c, g) in cpu.iter().zip(gpu) {
        let d = (c - g).abs();
        max_abs_diff = max_abs_diff.max(d);
        if d.is_nan() || d > tol.abs + tol.rel * c.abs() {
            bad += 1;
        }
    }
    let total = cpu.len();
    ParityReport {
        field: tol.field,
        total,
        bad,
        max_abs_diff,
        passed: cpu.len() == gpu.len() && bad as f64 <= tol.max_bad_fraction * total as f64,
    }
}

/// Parity table of the culling kernel's indirect draw arguments. Every argument is an exact
/// integer except `instance_count` (the visibility decision): both sides run the same `f32`
/// arithmetic, only fused multiply-add and square-root rounding differ, so a value within a few
/// ulps of a threshold may flip; 0.1 percent is allowed (measured: 0 flips on the reference
/// scenes).
pub const CULL_PARITY: [Tolerance; 5] = [
    Tolerance {
        field: "index_count",
        abs: 0.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "instance_count",
        abs: 0.0,
        rel: 0.0,
        max_bad_fraction: 0.001,
    },
    Tolerance {
        field: "first_index",
        abs: 0.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "base_vertex",
        abs: 0.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "first_instance",
        abs: 0.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(eye_alt: f32) -> CullFrame {
        let r = 6_371_000.0 + eye_alt;
        CullFrame {
            planes: None,
            eye: [r, 0.0, 0.0],
            eye_radius: r,
            occluder_radius: 6_371_000.0 - 11_000.0,
        }
    }

    fn bound(dir: [f32; 3], half_angle: f32) -> CullBound {
        CullBound {
            dir,
            cos_delta: half_angle.cos(),
            sin_delta: half_angle.sin(),
            mid_radius: 6_371_000.0,
            max_radius: 6_371_000.0 + 8_000.0,
            bound_radius: 1_000.0,
        }
    }

    #[test]
    fn cell_under_the_eye_and_the_far_side() {
        let f = frame(500_000.0);
        assert!(cull_visible(&f, &bound([1.0, 0.0, 0.0], 0.01)));
        assert!(!cull_visible(&f, &bound([-1.0, 0.0, 0.0], 0.01)));
    }

    #[test]
    fn horizon_boundary_matches_geometry() {
        // From 500 km altitude the horizon is at acos(R/(R+h)) ~ 0.3739 rad from the eye axis
        // for an occluder of radius R; with the 8 km terrain top the visible cap grows a little.
        let f = frame(500_000.0);
        let near = 0.30f32;
        let far = 0.60f32;
        assert!(cull_visible(
            &f,
            &bound([near.cos(), near.sin(), 0.0], 0.001)
        ));
        assert!(!cull_visible(
            &f,
            &bound([far.cos(), far.sin(), 0.0], 0.001)
        ));
    }

    #[test]
    fn frustum_rejects_a_sphere_behind_a_plane() {
        let mut f = frame(500_000.0);
        // One plane x >= 0 (in camera-relative terms: the eye is at +x, the plane faces -x).
        let mut planes = [[0.0, 0.0, 0.0, 1.0e9]; 6];
        planes[0] = [-1.0, 0.0, 0.0, 0.0];
        f.planes = Some(planes);
        // Cells off the eye axis (the cell under the eye is never culled). Below the eye the
        // camera-relative x is negative, so the plane distance is positive: kept; moved far above
        // the eye it is rejected.
        let tilt = 0.05f32;
        let dir = [tilt.cos(), tilt.sin(), 0.0];
        assert!(cull_visible(&f, &bound(dir, 0.001)));
        let mut b = bound(dir, 0.001);
        b.mid_radius = 6_371_000.0 + 2_000_000.0;
        assert!(!cull_visible(&f, &b));
    }

    #[test]
    fn every_optional_capability_has_a_fallback_and_the_default_needs_none() {
        let c = GpuCapabilities::default();
        assert!(c.fallbacks().iter().all(|f| !f.1 && !f.2.is_empty()));
        let lines = c.summary_lines();
        assert!(lines[0].starts_with("adapter: unknown"));
        assert_eq!(
            lines.iter().filter(|l| l.starts_with("fallback:")).count(),
            7
        );
        let all = GpuCapabilities {
            timestamp_query: true,
            indirect_first_instance: true,
            multi_draw_indirect: true,
            subgroups: true,
            ray_query: true,
            texture_bc: true,
            texture_astc: true,
            ..GpuCapabilities::default()
        };
        assert!(
            all.summary_lines()
                .iter()
                .all(|l| !l.starts_with("fallback:"))
        );
    }

    #[test]
    fn missing_capability_degrades_to_the_cpu_twin_with_identical_results() {
        let input = CullInput {
            frame: frame(500_000.0),
            bounds: vec![bound([1.0, 0.0, 0.0], 0.01), bound([-1.0, 0.0, 0.0], 0.01)],
        };
        let w = CullWorkload;
        let none = GpuCapabilities::default();
        // The GPU closure must not even be called without the capability.
        let (cpu, path) = run_with_fallback(&w, &none, &input, |_| panic!("gpu ran"));
        assert_eq!((path, cpu.clone()), (ComputePath::Cpu, vec![true, false]));
        let mut caps = none;
        caps.compute = true;
        caps.indirect = true;
        caps.max_storage_buffers_per_stage = 8;
        caps.max_invocations_per_workgroup = 256;
        caps.max_workgroup_size_x = 256;
        let (g, path) = run_with_fallback(&w, &caps, &input, |_| Ok(vec![true, false]));
        assert_eq!((path, g), (ComputePath::Gpu, cpu.clone()));
        // A failing GPU run still returns the CPU answer.
        let (f, path) = run_with_fallback(&w, &caps, &input, |_| {
            Err(crate::RenderError::Backend("lost".into()))
        });
        assert_eq!((path, f), (ComputePath::Cpu, cpu));
    }

    #[test]
    fn tolerance_table_counts_violations_per_field() {
        let tol = Tolerance {
            field: "x",
            abs: 0.5,
            rel: 0.0,
            max_bad_fraction: 0.25,
        };
        let r = compare_field(&tol, &[1.0, 2.0, 3.0, 4.0], &[1.4, 2.0, 3.0, 4.0]);
        assert!(r.passed && r.bad == 0 && (r.max_abs_diff - 0.4).abs() < 1e-9);
        let r = compare_field(&tol, &[1.0, 2.0, 3.0, 4.0], &[2.0, 2.0, 3.0, 4.0]);
        assert!(r.passed && r.bad == 1);
        let r = compare_field(&tol, &[1.0, 2.0, 3.0, 4.0], &[2.0, 3.0, 3.0, 4.0]);
        assert!(!r.passed && r.bad == 2);
        assert!(!compare_field(&tol, &[1.0], &[1.0, 1.0]).passed);
    }

    #[test]
    fn capabilities_gate_the_cull_kernel() {
        let mut c = GpuCapabilities::default();
        assert!(!c.gpu_cull());
        c.compute = true;
        c.indirect = true;
        c.max_storage_buffers_per_stage = 8;
        c.max_invocations_per_workgroup = 256;
        c.max_workgroup_size_x = 256;
        assert!(c.gpu_cull());
        c.max_storage_buffers_per_stage = 2;
        assert!(!c.gpu_cull());
    }
}

/// One row of the milestone parity table (Phase 32, ADR-0047): a GPU kernel, its CPU twin, the
/// tolerance per field and the adapters it was measured on. Kept next to [`CULL_PARITY`]; the
/// planetary kernels list themselves in the extension (`planetary_core::gpu_parity`) with the
/// same row type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelParityRow {
    /// Kernel name as in its timing label.
    pub kernel: &'static str,
    /// Shader file, relative to the repository root.
    pub shader: &'static str,
    /// The CPU twin (the source of truth) the kernel is compared with.
    pub cpu_twin: &'static str,
    /// Tolerance per field, in words, with the constant that holds it.
    pub tolerance: &'static str,
    /// Adapters the parity test ran on and what was measured.
    pub adapters: &'static str,
    /// The parity test file, relative to the repository root.
    pub test: &'static str,
}

/// Parity rows of the kernels the engine core owns (no planet types).
pub const CORE_KERNEL_PARITY: [KernelParityRow; 14] = [
    KernelParityRow {
        kernel: "shadow-instanced-cull",
        shader: "crates/engine-render-wgpu/src/shaders/shadow.wgsl",
        cpu_twin: "the uncovered path: every instance drawn into every layer (the cull itself is instance_cull.wgsl with instance_visible, per layer frustum)",
        tolerance: "exact: the picture with shadow and draw culling on is bit identical to the picture with both off",
        adapters: "Intel Arc B580 (Vulkan); skips on software and paravirtual adapters",
        test: "crates/engine-sdk/tests/shadow_cull_gpu.rs",
    },
    KernelParityRow {
        kernel: "cull",
        shader: "crates/engine-render-wgpu/src/shaders/cull.wgsl",
        cpu_twin: "cull_visible",
        tolerance: "CULL_PARITY: every indirect argument exact except instance_count (0.1 percent at the decision threshold)",
        adapters: "WARP (DX12 Basic Render Driver) and Intel Arc B580 (Vulkan): 0 of 3000 outside",
        test: "crates/engine-render-wgpu/tests/compute_parity.rs",
    },
    KernelParityRow {
        kernel: "tile_decode",
        shader: "crates/engine-render-wgpu/src/shaders/tile_decode.wgsl",
        cpu_twin: "decode_tile_payload",
        tolerance: "tile_decode_tolerance: tile_sample abs 2^-22 * max|h|, no bad fraction",
        adapters: "WARP: 0 difference; Intel Arc B580 (Vulkan): 0.00049 m at 8000 m (one ulp)",
        test: "crates/engine-render-wgpu/tests/tile_decode_gpu.rs",
    },
    KernelParityRow {
        kernel: "tile_array_sample",
        shader: "crates/engine-render-wgpu/src/shaders/tile_array_sample.wgsl",
        cpu_twin: "TileArray::sample",
        tolerance: "0.01 of 255 per channel",
        adapters: "WARP and Intel Arc B580 (Vulkan)",
        test: "crates/engine-render-wgpu/tests/tile_array_gpu.rs",
    },
    KernelParityRow {
        kernel: "vertex_scatter",
        shader: "crates/engine-render-wgpu/src/shaders/vertex_scatter.wgsl",
        cpu_twin: "a plain copy of f32 words (the test computes the expected vertex buffer)",
        tolerance: "exact: bit identical words, untouched words unchanged",
        adapters: "WARP and Intel Arc B580 (Vulkan)",
        test: "crates/engine-render-wgpu/tests/stage_gpu.rs",
    },
    KernelParityRow {
        kernel: "vertex_pack_scatter",
        shader: "crates/engine-render-wgpu/src/shaders/vertex_pack_scatter.wgsl",
        cpu_twin: "pack_scatter_cpu",
        tolerance: "exact: bit identical words (integer nearest-texel map), alpha bytes and other words unchanged",
        adapters: "see 33-VERIFICATION.md (hardware run); skips on software and paravirtual adapters",
        test: "crates/engine-render-wgpu/tests/stage_gpu.rs",
    },
    KernelParityRow {
        kernel: "depth_of_field",
        shader: "crates/engine-render-wgpu/src/shaders/dof.wgsl",
        cpu_twin: "DepthOfField::apply_image",
        tolerance: "3 of 255 per channel on the encoded frame (worst seen 0.74: float rounding of the circle of confusion)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver)",
        test: "crates/engine-render-wgpu/tests/finish_gpu.rs",
    },
    KernelParityRow {
        kernel: "screen_space_reflections",
        shader: "crates/engine-render-wgpu/src/shaders/ssr.wgsl",
        cpu_twin: "ScreenSpaceReflections::apply_image",
        tolerance: "1e-4 absolute on the HDR colour (worst seen 1.6e-7: the march is the same fixed-step arithmetic on both sides)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver)",
        test: "crates/engine-render-wgpu/src/ssr.rs",
    },
    KernelParityRow {
        kernel: "light_shafts",
        shader: "crates/engine-render-wgpu/src/shaders/shafts.wgsl",
        cpu_twin: "LightShafts::apply_image",
        tolerance: "1e-4 absolute on the HDR colour (worst seen 2.4e-7 on hardware, 0 on WARP: the same fixed-sample arithmetic on both sides)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver)",
        test: "crates/engine-render-wgpu/src/shafts.rs",
    },
    KernelParityRow {
        kernel: "cumulus_density, cumulus_shear and alto_density",
        shader: "crates/engine-render-wgpu/src/shaders/cloud_shape.wgsl",
        cpu_twin: "cumulus_density, cumulus_shear, alto_density",
        tolerance: "1e-4 absolute on the density, the shear and the upper-deck density (worst seen 1.1e-6 on hardware, 0 on WARP: + - * / and clamp only, a 3575 point grid)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver)",
        test: "crates/engine-render-wgpu/src/cloud_shape.rs",
    },
    KernelParityRow {
        kernel: "ground cloud shadow (mask coordinates, window edge, transmittance)",
        shader: "crates/engine-render-wgpu/src/shaders/cloud_shadow.wgsl",
        cpu_twin: "cloud_shadow_uv, cloud_shadow_edge, cloud_shadow_transmit, cloud_shadow_ambient (the axes come from cloud_shadow_basis on the CPU)",
        tolerance: "1e-4 absolute on the mask coordinates, the edge weight and the transmittance (worst seen 9.5e-7 on hardware, 3e-8 on WARP: dot products, smoothstep and one exp over a 1444 point grid)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver)",
        test: "crates/engine-render-wgpu/src/cloud_shadow.rs",
    },
    KernelParityRow {
        kernel: "foliage wind sway (height weight and displacement)",
        shader: "crates/engine-render-wgpu/src/shaders/wind.wgsl",
        cpu_twin: "wind_weight, wind_weight_low, wind_offset",
        tolerance: "2e-4 metres absolute on the displacement and 1e-5 on the weight (sine arguments stay under 120 rad because the time angle wraps on the CPU)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver)",
        test: "crates/engine-render-wgpu/src/wind.rs",
    },
    KernelParityRow {
        kernel: "anti-tiling (hex tile weights and offsets, large-scale mask)",
        shader: "crates/engine-render-wgpu/src/shaders/anti_tile.wgsl",
        cpu_twin: "hex_tile, hex_offset, macro_mask, macro_gain",
        tolerance: "offsets exact (integer hash); 1e-4 absolute on the weights, the mask and the gain (+ - * / and floor over a 3600 point grid)",
        adapters: "Arc B580 (Vulkan): offsets exact, weights 1.4e-4, mask 1.2e-7; WARP: exact; 3600 points; skips without an adapter",
        test: "crates/engine-render-wgpu/src/anti_tile.rs",
    },
    KernelParityRow {
        kernel: "close-range surface detail (height, albedo gain, fade, slope)",
        shader: "crates/engine-render-wgpu/src/shaders/detail.wgsl",
        cpu_twin: "detail_height, detail_gain, detail_fade, detail_slope",
        tolerance: "2e-4 absolute on the height, the gain, the fade and the slope (value noise of the anti-tiling's integer hash, + - * / floor and one clamp over a 3600 point grid in metres; worst seen 3.8e-7 on the Arc, 1.8e-7 on WARP)",
        adapters: "Intel Arc B580 (Vulkan) and WARP (DX12 Basic Render Driver); skips without an adapter",
        test: "crates/engine-render-wgpu/src/detail.rs",
    },
];
