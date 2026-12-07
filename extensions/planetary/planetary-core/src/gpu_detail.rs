//! GPU terrain detail and normals (Phase 30, ADR-0045): the planetary kernel in `gpu_detail.wgsl`,
//! its CPU-side input preparation, the CPU twin (the existing f64 mesh builder), the parity
//! tolerance table and the flag.
//!
//! The kernel is cosmetic and off unless asked for: collision, `surface_radius_at`, caches and
//! goldens use the f64 functions and never call this module. What the kernel evaluates (and what
//! stays on the CPU) is described in ADR-0045 and `.planning/phases/30-*/30-CONTEXT.md`:
//!
//! * mode 0, generator v3 procedural: the `detail` and `hills` fBm layers, composed with the CPU
//!   terms exactly as `compose_v3_raw` does;
//! * mode 1, dataset arm: the invented detail noise over the CPU gate;
//! * both: origin-relative positions and height-derived normals (interior grid stencil and the
//!   face-independent border stencil of `border_normal_at`).
//!
//! # Parity table (`GPU_DETAIL_PARITY`)
//!
//! The reference is `build_patch_data`: grid positions relative to the patch origin and unit
//! normals, rounded to f32 like the mesh vertices. The GPU twin differs through f32 directions
//! (a position error of at most `eps * R`, about 0.4 m, that moves the noise sample), top-24-bit
//! hash values instead of 53, fused multiply-add and f32 height rounding. Measured values and
//! the machines are recorded in ADR-0045 and in the parity tests.

use core::f64::consts::FRAC_PI_2;

use engine_sdk::{
    ComputePath, ComputeProgram, ComputeWorkload, DVec3, GpuCapabilities, ProgramBinding,
    ProgramBuffer, ProgramPass, ProgramRun, RenderError, Tolerance, run_with_fallback,
};

use crate::heights::{DETAIL_MACRO_WAVE_M, DETAIL_OCTAVES, level_offset};
use crate::lod::LodModel;
use crate::mapping::{patch_center_dir, vertex_dir};
use crate::mesh::{build_patch_data, vcross, vnormalize, vsub};
use crate::patch_id::PatchId;
use crate::terrain::PlanetTerrain;

/// WGSL source of the kernel (both entry points).
pub const WGSL: &str = include_str!("gpu_detail.wgsl");
/// Storage bindings of both programs.
pub const STORAGE_BUFFERS: u32 = 6;
/// Workgroup size of both entry points.
pub const WORKGROUP: u32 = 64;
/// Words of one tile descriptor.
const DESC_WORDS: usize = 64;
/// f32 words of one node.
const NODE_WORDS: usize = 28;
/// 32-bit words of one stencil.
const STENCIL_WORDS: usize = 12;

static BINDINGS: [ProgramBinding; 6] = [
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadWrite,
    ProgramBinding::ReadWrite,
    ProgramBinding::ReadWrite,
];

/// Pass 1: node heights.
pub static HEIGHTS_PROGRAM: ComputeProgram = ComputeProgram {
    name: "planet_terrain_heights",
    wgsl: WGSL,
    entry: "heights_main",
    bindings: &BINDINGS,
};

/// Pass 2: normals and origin-relative positions.
pub static NORMALS_PROGRAM: ComputeProgram = ComputeProgram {
    name: "planet_terrain_normals",
    wgsl: WGSL,
    entry: "normals_main",
    bindings: &BINDINGS,
};

/// Index of the node-height buffer in [`PatchBatch::buffers`].
pub const BUF_HEIGHTS: usize = 3;
/// Index of the position buffer (`vec4`: origin-relative xyz and the height).
pub const BUF_POS: usize = 4;
/// Index of the normal buffer (`vec4`: unit xyz and a zero).
pub const BUF_NORMAL: usize = 5;

/// Whether the GPU terrain path is on by default. The Phase 30 benchmark verdict decides it
/// (ADR-0045); `ARC_GPU_TERRAIN=1` or `0` overrides.
pub const DEFAULT_ON: bool = false;

/// Environment variable that switches the GPU terrain path.
pub const ENV_FLAG: &str = "ARC_GPU_TERRAIN";

/// Whether the GPU terrain path is requested: `ARC_GPU_TERRAIN=1` on, `0` off, else [`DEFAULT_ON`].
#[must_use]
pub fn enabled() -> bool {
    match std::env::var(ENV_FLAG).as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => DEFAULT_ON,
    }
}

/// Per-field tolerance of the kernel against the CPU twin (`height` and `position` in metres,
/// `normal` unitless), before the grid-spacing term of [`parity_table`].
///
/// Measured (Intel Arc B580, Vulkan, and WARP, ADR-0045): height within 0.0009 m, position within
/// 1 ulp of the origin-relative f32 value (0.5 m on a level-0 patch of an Earth-sized planet,
/// 0.001 m from level 12), normals within 1.4e-3 for grid spacings of 0.3 m and 5e-3 at 0.08 m on
/// a cliff. The error floor is f32 rounding of node heights relative to the tile reference
/// (about 5e-4 m across a 5 km drop), which a normal divides by the grid spacing.
pub const GPU_DETAIL_PARITY: [Tolerance; 3] = [
    Tolerance {
        field: "height",
        abs: 0.005,
        rel: 2.0e-6,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "position",
        abs: 0.01,
        rel: 4.0e-7,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "normal",
        abs: 1.0e-3,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
];

/// Metres of f32 height error that a normal component is allowed per metre of grid spacing: the
/// normal tolerance is `abs + NORMAL_HEIGHT_ERR_M / spacing_m`.
pub const NORMAL_HEIGHT_ERR_M: f64 = 1.0e-3;

/// [`GPU_DETAIL_PARITY`] for a grid of `spacing_m` metres between vertices.
#[must_use]
pub fn parity_table(spacing_m: f64) -> [Tolerance; 3] {
    let mut t = GPU_DETAIL_PARITY;
    t[2].abs += NORMAL_HEIGHT_ERR_M / spacing_m.max(1.0e-3);
    t
}

/// Grid spacing in metres of patches of `level` on `terrain`.
#[must_use]
pub fn grid_spacing_m(terrain: &PlanetTerrain, level: u8) -> f64 {
    FRAC_PI_2 / f64::from(terrain.cells_per_edge()) / f64::from(1u32 << level)
        * terrain.params().radius
}

/// Why the GPU kernel cannot handle a terrain (the CPU path then runs).
pub fn unsupported_reason(terrain: &PlanetTerrain) -> Option<&'static str> {
    // A dataset without detail is supported too: the kernel then only derives positions and normals.
    (terrain.params().generator_version < 3).then_some("generator version below 3")
}

/// One patch of the grid: what the GPU kernel returns and the CPU twin produces.
#[derive(Debug, Clone, PartialEq)]
pub struct PatchGrid {
    /// The patch.
    pub id: PatchId,
    /// Planet-space origin the positions are relative to (f64, as in the mesh).
    pub origin: DVec3,
    /// `(n + 1)^2` origin-relative positions, row-major.
    pub positions: Vec<[f32; 3]>,
    /// Unit normals of the same vertices.
    pub normals: Vec<[f32; 3]>,
    /// Heights above the reference radius (metres).
    pub heights: Vec<f32>,
}

/// The CPU twin of one patch: the existing f64 builder rounded to f32 like the mesh.
#[must_use]
pub fn cpu_grid(terrain: &PlanetTerrain, model: &LodModel, id: PatchId) -> PatchGrid {
    let n = terrain.cells_per_edge();
    let count = ((n + 1) * (n + 1)) as usize;
    let Some(data) = build_patch_data(terrain, model, id, &|| false) else {
        return PatchGrid {
            id,
            origin: DVec3::new(0.0, 0.0, 0.0),
            positions: Vec::new(),
            normals: Vec::new(),
            heights: Vec::new(),
        };
    };
    let r = terrain.params().radius;
    let v = &data.mesh.vertices[..count];
    PatchGrid {
        id,
        origin: data.mesh.origin,
        positions: v.iter().map(|x| x.position).collect(),
        normals: v.iter().map(|x| x.normal).collect(),
        heights: data
            .pos
            .iter()
            .zip(&data.dirs)
            .map(|(p, d)| (p.x * d.x + p.y * d.y + p.z * d.z - r) as f32)
            .collect(),
    }
}

/// Inputs of a batch of patches of one terrain, ready for the two passes.
pub struct PatchBatch {
    ids: Vec<PatchId>,
    origins: Vec<DVec3>,
    descs: Vec<u8>,
    nodes: Vec<u8>,
    stencils: Vec<u8>,
    nodes_per_tile: usize,
    verts_per_tile: usize,
    max_nodes: u32,
}

fn push_f(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn words_f(out: &mut [u32], i: usize, v: f32) {
    out[i] = v.to_bits();
}

fn seed_words(out: &mut [u32], k: usize, seed: u64) {
    out[20 + 2 * k] = seed as u32;
    out[21 + 2 * k] = (seed >> 32) as u32;
}

/// Node inputs `(c0, w_d, w_h, off)` at `d` for the terrain's arm.
struct Parts {
    c0: f64,
    wd: f64,
    wh: f64,
    off: f64,
}

impl PatchBatch {
    /// Prepares `ids` (all of one terrain) for the kernel: node directions and CPU terms for the
    /// grid and the border stencil taps, the stencils and the descriptors.
    ///
    /// # Errors
    /// Fails when [`unsupported_reason`] names a reason.
    pub fn new(terrain: &PlanetTerrain, ids: &[PatchId]) -> Result<Self, &'static str> {
        if let Some(why) = unsupported_reason(terrain) {
            return Err(why);
        }
        let n = terrain.cells_per_edge();
        let w = (n + 1) as usize;
        let verts = w * w;
        let taps = 16 * n as usize;
        let nodes_per_tile = verts + taps;
        let p = terrain.params();
        let angle0 = FRAC_PI_2 / f64::from(n);
        let arm = terrain.dataset_arm();
        let dsc = arm.map(|a| a.gpu_consts());
        let mut me = Self {
            ids: ids.to_vec(),
            origins: Vec::with_capacity(ids.len()),
            descs: Vec::with_capacity(ids.len() * DESC_WORDS * 4),
            nodes: Vec::with_capacity(ids.len() * nodes_per_tile * NODE_WORDS * 4),
            stencils: Vec::with_capacity(ids.len() * verts * STENCIL_WORDS * 4),
            nodes_per_tile,
            verts_per_tile: verts,
            max_nodes: nodes_per_tile as u32,
        };
        for (t, &id) in ids.iter().enumerate() {
            let level = id.level();
            let origin = terrain.surface_point_lv(patch_center_dir(id), level, angle0);
            me.origins.push(origin);
            let k = level.saturating_add(level_offset(angle0).0);
            let parts = |d: DVec3| -> Parts {
                match arm {
                    None => {
                        let v = terrain.v3_parts(d);
                        Parts {
                            c0: v.c0,
                            wd: v.w_detail,
                            wh: v.w_hills,
                            off: v.off,
                        }
                    }
                    Some(a) => {
                        let s = a.sample_parts(d, k);
                        match s.gate {
                            Some(g) => Parts {
                                c0: s.height,
                                wd: g.damp0,
                                wh: g.ridge,
                                off: 0.0,
                            },
                            None => Parts {
                                c0: s.height,
                                wd: 0.0,
                                wh: 0.0,
                                off: 0.0,
                            },
                        }
                    }
                }
            };
            // Layer A and B frequencies: detail and hills, or the dataset octave 0 and district.
            let freqs = match &dsc {
                None => (p.detail_frequency, p.hills_frequency),
                Some(c) => (
                    (1u64 << c.kmax) as f64 / FRAC_PI_2,
                    c.radius / DETAIL_MACRO_WAVE_M,
                ),
            };
            // Heights are carried relative to the centre node's height (f64 subtraction here).
            let href = parts(vertex_dir(id, n, n / 2, n / 2)).c0;
            let node = |d: DVec3, rel: Option<DVec3>, out: &mut Vec<u8>| {
                let pt = parts(d);
                for f in [
                    d.x as f32,
                    d.y as f32,
                    d.z as f32,
                    (pt.c0 - href) as f32,
                    pt.wd as f32,
                    pt.wh as f32,
                    pt.off as f32,
                    0.0,
                ] {
                    push_f(out, f);
                }
                let r = rel.unwrap_or(DVec3::new(0.0, 0.0, 0.0));
                for f in [r.x as f32, r.y as f32, r.z as f32, 0.0] {
                    push_f(out, f);
                }
                // Noise coordinates at octave 0 as double-single pairs (hi, then lo).
                for f in [freqs.0, freqs.1] {
                    for part in 0..2 {
                        for c in [d.x, d.y, d.z] {
                            let v = c * f;
                            let hi = v as f32;
                            push_f(
                                out,
                                if part == 0 {
                                    hi
                                } else {
                                    (v - f64::from(hi)) as f32
                                },
                            );
                        }
                        push_f(out, 0.0);
                    }
                }
            };
            // Grid nodes, row-major, then the 4 taps of every border vertex in grid order.
            let mut dirs: Vec<DVec3> = Vec::with_capacity(verts);
            for j in 0..=n {
                for i in 0..=n {
                    let d = vertex_dir(id, n, i, j);
                    let rh = p.radius + href;
                    let rel = DVec3::new(
                        d.x * rh - origin.x,
                        d.y * rh - origin.y,
                        d.z * rh - origin.z,
                    );
                    node(d, Some(rel), &mut me.nodes);
                    dirs.push(d);
                }
            }
            let at = |i: u32, j: u32| (j * (n + 1) + i) as usize;
            let delta = angle0 / f64::from(1u32 << level);
            let mut next_tap = verts as u32;
            let mut stens: Vec<u8> = Vec::with_capacity(verts * STENCIL_WORDS * 4);
            for j in 0..=n {
                for i in 0..=n {
                    let d = dirs[at(i, j)];
                    let border = i == 0 || j == 0 || i == n || j == n;
                    let (idx, da, db) = if border {
                        let (ax, ay, az) = (d.x.abs(), d.y.abs(), d.z.abs());
                        let e = if ax <= ay && ax <= az {
                            DVec3::new(1.0, 0.0, 0.0)
                        } else if ay <= az {
                            DVec3::new(0.0, 1.0, 0.0)
                        } else {
                            DVec3::new(0.0, 0.0, 1.0)
                        };
                        let c = vcross(d, e);
                        let t1 = vnormalize(c.x, c.y, c.z);
                        let t2 = vcross(d, t1);
                        let tap = |t: DVec3, s: f64| {
                            vnormalize(d.x + s * t.x, d.y + s * t.y, d.z + s * t.z)
                        };
                        let q = [
                            tap(t1, delta),
                            tap(t1, -delta),
                            tap(t2, delta),
                            tap(t2, -delta),
                        ];
                        for qd in q {
                            node(qd, None, &mut me.nodes);
                        }
                        let idx = [next_tap, next_tap + 1, next_tap + 2, next_tap + 3];
                        next_tap += 4;
                        (idx, vsub(q[0], q[1]), vsub(q[2], q[3]))
                    } else {
                        let (a1, a0) = (at(i + 1, j), at(i - 1, j));
                        let (b1, b0) = (at(i, j + 1), at(i, j - 1));
                        (
                            [a1 as u32, a0 as u32, b1 as u32, b0 as u32],
                            vsub(dirs[a1], dirs[a0]),
                            vsub(dirs[b1], dirs[b0]),
                        )
                    };
                    for x in idx {
                        push_u(&mut stens, x);
                    }
                    for f in [da.x as f32, da.y as f32, da.z as f32] {
                        push_f(&mut stens, f);
                    }
                    push_f(&mut stens, if border { 1.0 } else { 0.0 });
                    for f in [db.x as f32, db.y as f32, db.z as f32, 0.0] {
                        push_f(&mut stens, f);
                    }
                }
            }
            debug_assert_eq!(next_tap as usize, nodes_per_tile);
            me.stencils.extend_from_slice(&stens);

            let mut d = [0u32; DESC_WORDS];
            d[0] = u32::from(arm.is_some());
            d[1] = n;
            d[2] = nodes_per_tile as u32;
            d[3] = (t * nodes_per_tile) as u32;
            d[4] = (t * verts) as u32;
            d[5] = (t * verts) as u32;
            d[6] = verts as u32;
            words_f(&mut d, 7, href as f32);
            words_f(&mut d, 8, (p.radius + href) as f32);
            words_f(&mut d, 9, (p.sea_level - href) as f32);
            if let Some(c) = &dsc {
                let oct = if c.enabled && k > c.kmax {
                    (u32::from(k) - u32::from(c.kmax)).min(DETAIL_OCTAVES)
                } else {
                    0
                };
                d[16] = oct;
                words_f(&mut d, 18, c.cap as f32);
                for (o, s) in c.octave_seeds.iter().enumerate() {
                    seed_words(&mut d, 2 + o, *s);
                }
                for (o, s) in c.shape_seeds.iter().enumerate() {
                    seed_words(&mut d, 8 + o, *s);
                }
            } else {
                words_f(&mut d, 12, p.detail_amplitude as f32);
                words_f(&mut d, 13, p.hills_amplitude as f32);
                d[14] = p.detail_octaves;
                d[15] = p.hills_octaves;
                seed_words(&mut d, 0, terrain.seeds().detail);
                seed_words(&mut d, 1, terrain.seeds().hills);
            }
            for x in d {
                push_u(&mut me.descs, x);
            }
        }
        Ok(me)
    }

    /// Patches of the batch, in output order.
    #[must_use]
    pub fn ids(&self) -> &[PatchId] {
        &self.ids
    }

    /// The six run buffers (descriptors, nodes, stencils, node heights, positions, normals).
    #[must_use]
    pub fn buffers(&self) -> [ProgramBuffer<'_>; 6] {
        let tiles = self.ids.len() as u64;
        [
            ProgramBuffer::Input(&self.descs),
            ProgramBuffer::Input(&self.nodes),
            ProgramBuffer::Input(&self.stencils),
            ProgramBuffer::Output(tiles * self.nodes_per_tile as u64 * 4),
            ProgramBuffer::Output(tiles * self.verts_per_tile as u64 * 16),
            ProgramBuffer::Output(tiles * self.verts_per_tile as u64 * 16),
        ]
    }

    /// The two passes (heights, then normals and positions).
    #[must_use]
    pub fn passes(&self) -> Vec<ProgramPass> {
        let tiles = self.ids.len() as u32;
        let all = vec![0, 1, 2, 3, 4, 5];
        vec![
            ProgramPass {
                program: &HEIGHTS_PROGRAM,
                buffers: all.clone(),
                groups: [self.max_nodes.div_ceil(WORKGROUP), tiles, 1],
            },
            ProgramPass {
                program: &NORMALS_PROGRAM,
                buffers: all,
                groups: [(self.verts_per_tile as u32).div_ceil(WORKGROUP), tiles, 1],
            },
        ]
    }

    /// Bytes of GPU outputs that stay resident for this batch (positions and normals).
    #[must_use]
    pub fn resident_bytes(&self) -> u64 {
        2 * self.ids.len() as u64 * self.verts_per_tile as u64 * 16
    }

    /// Splits the read-back buffers (node heights, positions, normals) into patches.
    #[must_use]
    pub fn decode(&self, _node_heights: &[u8], pos: &[u8], nrm: &[u8]) -> Vec<PatchGrid> {
        let f = |b: &[u8], i: usize| {
            f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]])
        };
        let nv = self.verts_per_tile;
        self.ids
            .iter()
            .enumerate()
            .map(|(t, &id)| PatchGrid {
                id,
                origin: self.origins[t],
                positions: (0..nv)
                    .map(|k| {
                        let o = (t * nv + k) * 4;
                        [f(pos, o), f(pos, o + 1), f(pos, o + 2)]
                    })
                    .collect(),
                normals: (0..nv)
                    .map(|k| {
                        let o = (t * nv + k) * 4;
                        [f(nrm, o), f(nrm, o + 1), f(nrm, o + 2)]
                    })
                    .collect(),
                // Absolute heights come with the positions (`w`); the node buffer is relative.
                heights: (0..nv).map(|k| f(pos, (t * nv + k) * 4 + 3)).collect(),
            })
            .collect()
    }

    /// Runs the batch with `run` (a blocking program runner such as
    /// `WgpuBackend::run_program`) and returns the grids.
    ///
    /// # Errors
    /// Whatever `run` reports.
    pub fn run_blocking(
        &self,
        run: impl FnOnce(
            &[ProgramBuffer<'_>],
            &[ProgramPass],
            &[usize],
        ) -> Result<ProgramRun, RenderError>,
    ) -> Result<(Vec<PatchGrid>, ProgramRun), RenderError> {
        let r = run(
            &self.buffers(),
            &self.passes(),
            &[BUF_HEIGHTS, BUF_POS, BUF_NORMAL],
        )?;
        if r.read.len() != 3 {
            return Err(RenderError::Backend(
                "terrain kernel returned no data".into(),
            ));
        }
        let grids = self.decode(&r.read[0], &r.read[1], &r.read[2]);
        Ok((grids, r))
    }
}

/// The kernel as a [`ComputeWorkload`]: the capability test and the CPU twin.
pub struct TerrainDetailWorkload<'a> {
    /// The terrain.
    pub terrain: &'a PlanetTerrain,
    /// The LOD model of the mesh builder (skirt depth only; the grid does not depend on it).
    pub model: &'a LodModel,
}

impl ComputeWorkload for TerrainDetailWorkload<'_> {
    type Input = Vec<PatchId>;
    type Output = Vec<PatchGrid>;

    fn name(&self) -> &'static str {
        "terrain_detail"
    }

    fn supported(&self, caps: &GpuCapabilities) -> bool {
        caps.compute
            && caps.max_storage_buffers_per_stage >= STORAGE_BUFFERS
            && caps.max_invocations_per_workgroup >= WORKGROUP
            && caps.max_workgroup_size_x >= WORKGROUP
            && unsupported_reason(self.terrain).is_none()
    }

    fn cpu(&self, input: &Vec<PatchId>) -> Vec<PatchGrid> {
        input
            .iter()
            .map(|&id| cpu_grid(self.terrain, self.model, id))
            .collect()
    }
}

/// What a [`generate_grids`] call did, for the diagnostics overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuDetailReport {
    /// Which implementation produced the grids.
    pub path: ComputePath,
    /// Why the CPU path ran when the GPU path was not used; `None` when the GPU ran.
    pub notice: Option<String>,
    /// Kernel time (GPU timestamps or CPU timers) of the GPU run.
    pub ms: Option<f64>,
}

/// Generates the grids of `ids`: the GPU kernel when the flag is on, the adapter and the terrain
/// support it and the run succeeds; otherwise the CPU twin, with a notice that says why.
pub fn generate_grids(
    workload: &TerrainDetailWorkload<'_>,
    caps: &GpuCapabilities,
    ids: &Vec<PatchId>,
    run: impl FnOnce(&[ProgramBuffer<'_>], &[ProgramPass], &[usize]) -> Result<ProgramRun, RenderError>,
) -> (Vec<PatchGrid>, GpuDetailReport) {
    if !enabled() {
        let out = workload.cpu(ids);
        return (
            out,
            GpuDetailReport {
                path: ComputePath::Cpu,
                notice: Some(format!("gpu terrain: off ({ENV_FLAG})")),
                ms: None,
            },
        );
    }
    generate_grids_forced(workload, caps, ids, run)
}

/// [`generate_grids`] without the flag check (tests and the benchmark).
pub fn generate_grids_forced(
    workload: &TerrainDetailWorkload<'_>,
    caps: &GpuCapabilities,
    ids: &Vec<PatchId>,
    run: impl FnOnce(&[ProgramBuffer<'_>], &[ProgramPass], &[usize]) -> Result<ProgramRun, RenderError>,
) -> (Vec<PatchGrid>, GpuDetailReport) {
    let mut why: Option<String> = None;
    let mut ms = None;
    let (out, path) = run_with_fallback(workload, caps, ids, |i| {
        let batch = PatchBatch::new(workload.terrain, i)
            .map_err(|e| RenderError::Backend(e.to_string()))?;
        match batch.run_blocking(run) {
            Ok((g, r)) => {
                ms = r.timing.map(|t| t.ms);
                Ok(g)
            }
            Err(e) => {
                why = Some(format!("dispatch failed: {e}"));
                Err(e)
            }
        }
    });
    let notice = match path {
        ComputePath::Gpu => None,
        ComputePath::Cpu => Some(format!(
            "gpu terrain: CPU fallback ({})",
            why.unwrap_or_else(|| "adapter or terrain not supported".into())
        )),
    };
    (out, GpuDetailReport { path, notice, ms })
}
