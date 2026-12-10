//! GPU-built cell attributes (Phase 34, ADR-0049): the surface attribute (`uv`) of the grid
//! vertices of a cube-sphere cell and its geomorph target (position, uv and normal at the parent
//! level), computed by `gpu_cell.wgsl` from CPU-prepared inputs, with CPU twins.
//!
//! * The uv twin is the CPU builder's own rule ([`uv_rule_cpu`] is `uv_v2`, f64). The rule
//!   constants are the `pub const`s of `mesh.rs`; [`wgsl_prelude`] writes them into the shader, so
//!   one table feeds both sides.
//! * The morph twin is [`morph_from_lattice`] (f64). It reads the same parent lattice as the
//!   kernel and equals `cube_morph_targets`, which is not changed (a test pins the equality).
//! * Inputs ([`CellInputs`]) come from the CPU patch data; the worker that prepares them still
//!   samples the parent vertices and builds the CPU mesh (ADR-0049 lists this as what stays CPU).
//!
//! Supported: generator v3 earth-like procedural terrain and dataset planets. Desert, ice and
//! airless surfaces need noise fields in their uv column and keep CPU cells.

use core::f64::consts::FRAC_PI_2;
use std::sync::OnceLock;

use engine_sdk::{
    ComputeProgram, DVec3, ParityReport, ProgramBinding, ProgramBuffer, ProgramPass, ProgramRun,
    RenderError, Tolerance, compare_field,
};

use crate::lod::LodModel;
use crate::mesh::{
    CLIM_BASE, CLIM_BELT_C, CLIM_BELT_K, CLIM_BELT_W, CLIM_MASK_K, CLIM_WET_K, CLIM_WET_S,
    CLIMATE_SPAN_M, COAST_ROCK_FADE_M, COLD_M, EARTH_BASE, EARTH_BELT_C, EARTH_BELT_K,
    EARTH_BELT_W, EARTH_WET_K, EARTH_WET_S, LAND_X0, LAND_X1, RAMP_DRY_W, RAMP_ROCK_W, RAMP_ROWS,
    ROCK_SLOPE_HI_V3, ROCK_SLOPE_LO_V3, SHORE_RAMP_M, WATER_X, build_patch_data, uv_v2,
};
use crate::morph::{
    EDGE_SNAP_M, Ext, MorphHit, MorphStats, blend_ext, blend_uv, chord_target_ext, ext_normal,
    project_to_triangle,
};
use crate::patch_id::PatchId;
use crate::terrain::{PlanetTerrain, Surface};
use crate::topology::Topology;
use crate::topology::cube::{CubeSphere, cube_morph_lattice};

/// Workgroup size of the kernel.
pub const WORKGROUP: u32 = 64;
/// Storage buffers of the program (descriptors, own records, lattice, output).
pub const STORAGE_BUFFERS: u32 = 4;
/// u32 words of a tile descriptor.
pub const DESC_WORDS: usize = 16;
/// f32 words of an own-vertex record.
pub const OWN_WORDS: usize = 12;
/// f32 words of a lattice record.
pub const LAT_WORDS: usize = 16;
/// u32 words of an output record.
pub const OUT_WORDS: usize = 12;
/// Word offset of the own uv (2) in an output record.
pub const OUT_UV: u32 = 0;
/// Word offset of the morph position (3).
pub const OUT_MPOS: u32 = 2;
/// Word offset of the morph uv (2).
pub const OUT_MUV: u32 = 5;
/// Word offset of the packed morph normal (2 words, snorm16 x y | z).
pub const OUT_MNRM: u32 = 7;
/// Index of the output buffer in [`CellBatch::buffers`].
pub const BUF_OUT: usize = 3;

/// WGSL source of the kernel body (the constants come from [`wgsl_prelude`]).
pub const WGSL: &str = include_str!("gpu_cell.wgsl");

/// Per-field tolerance of the kernel against the CPU (`abs + rel * |cpu|`; positions in metres),
/// before the extent term of [`parity_table`].
///
/// Measured (Intel Arc B580, Vulkan, procedural cells from level 0 to 20, `tests/gpu_cell_parity.rs`,
/// recorded in ADR-0049 and the parity table): uv and morph uv within 4e-7, morph normal within
/// the snorm16 rounding (1.6e-5), morph position within 1e-7 of the cell extent (0.25 m on a
/// level-1 cell, 8e-3 m at level 6, below 1e-5 m from level 16).
pub const GPU_CELL_PARITY: [Tolerance; 4] = [
    Tolerance {
        field: "uv",
        abs: 1.0e-3,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "morph_position",
        abs: 1.0e-3,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "morph_uv",
        abs: 1.0e-3,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "morph_normal",
        abs: 2.0e-4,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
];

/// f32 rounding of origin-relative coordinates grows with the extent of the cell: the morph
/// position tolerance adds this fraction of the largest origin-relative coordinate.
pub const POSITION_EXTENT_REL: f64 = 1.5e-7;

/// [`GPU_CELL_PARITY`] for a cell whose largest origin-relative coordinate is `extent_m`.
#[must_use]
pub fn parity_table(extent_m: f64) -> [Tolerance; 4] {
    let mut t = GPU_CELL_PARITY;
    t[1].abs += POSITION_EXTENT_REL * extent_m;
    t
}

/// The rule constants of `uv_v2` that the kernel reads, from the Rust consts of `mesh.rs`.
fn rule_consts() -> [(&'static str, f64); 25] {
    [
        ("EARTH_BELT_C", EARTH_BELT_C),
        ("EARTH_BELT_W", EARTH_BELT_W),
        ("EARTH_WET_S", EARTH_WET_S),
        ("EARTH_BASE", EARTH_BASE),
        ("EARTH_BELT_K", EARTH_BELT_K),
        ("EARTH_WET_K", EARTH_WET_K),
        ("CLIM_BELT_C", CLIM_BELT_C),
        ("CLIM_BELT_W", CLIM_BELT_W),
        ("CLIM_WET_S", CLIM_WET_S),
        ("CLIM_BASE", CLIM_BASE),
        ("CLIM_MASK_K", CLIM_MASK_K),
        ("CLIM_BELT_K", CLIM_BELT_K),
        ("CLIM_WET_K", CLIM_WET_K),
        ("ROCK_SLOPE_LO_V3", ROCK_SLOPE_LO_V3),
        ("ROCK_SLOPE_HI_V3", ROCK_SLOPE_HI_V3),
        ("RAMP_DRY_W", RAMP_DRY_W),
        ("RAMP_ROCK_W", RAMP_ROCK_W),
        ("RAMP_ROWS", RAMP_ROWS),
        ("COAST_ROCK_FADE_M", COAST_ROCK_FADE_M),
        ("COLD_M", COLD_M),
        ("CLIMATE_SPAN_M", CLIMATE_SPAN_M),
        ("LAND_X0", LAND_X0),
        ("LAND_X1", LAND_X1),
        ("WATER_X", WATER_X),
        ("SHORE_RAMP_M", SHORE_RAMP_M),
    ]
}

/// `const NAME: f32 = value;` lines generated from the Rust rule table.
#[must_use]
pub fn wgsl_prelude() -> String {
    let mut s = String::new();
    for (n, v) in rule_consts() {
        let mut lit = format!("{v:?}");
        if !lit.contains('.') && !lit.contains('e') {
            lit.push_str(".0");
        }
        s.push_str(&format!("const {n}: f32 = {lit};\n"));
    }
    s
}

static BINDINGS: [ProgramBinding; 4] = [
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadWrite,
];

/// The kernel program (prelude plus body).
#[must_use]
pub fn program() -> &'static ComputeProgram {
    static P: OnceLock<ComputeProgram> = OnceLock::new();
    P.get_or_init(|| ComputeProgram {
        name: "planet_cell",
        wgsl: Box::leak((wgsl_prelude() + WGSL).into_boxed_str()),
        entry: "cell_main",
        bindings: &BINDINGS,
    })
}

/// Why the cell kernels cannot handle a terrain (the CPU cells then stay).
#[must_use]
pub fn unsupported_reason(terrain: &PlanetTerrain) -> Option<&'static str> {
    let p = terrain.params();
    if p.generator_version < 3 {
        return Some("generator version below 3");
    }
    if !terrain.is_dataset() && p.surface != Surface::Earthlike {
        return Some("the desert, ice and airless uv columns need noise fields");
    }
    None
}

/// The surface rule on the CPU: exactly the call the mesh builder makes (`uv_v2`, f64).
#[must_use]
pub fn uv_rule_cpu(terrain: &PlanetTerrain, v1: [f32; 2], normal: DVec3, dir: DVec3) -> [f32; 2] {
    uv_v2(v1, normal, dir, terrain)
}

/// One vertex of the parent lattice a cell's morph targets read (see `cube_morph_lattice`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticeVertex {
    /// Planet-space surface position of the parent vertex (f64).
    pub pos: DVec3,
    /// The v1 attribute the surface rule starts from.
    pub v1: [f32; 2],
    /// Unit direction of the vertex.
    pub dir: DVec3,
    /// Normal the surface rule used for the parent-level uv.
    pub nrm_uv: DVec3,
    /// Normal, roughness and slope blended into the target.
    pub ext: Ext,
    /// The uv the CPU morph used (the truth the kernel recomputes from `v1`, `nrm_uv`, `dir`).
    pub uv: [f32; 2],
}

/// Everything the cell kernel and its twin read for one cube cell.
#[derive(Clone, Debug)]
pub struct CellInputs {
    /// The cell.
    pub id: PatchId,
    /// Cells per edge.
    pub n: u32,
    /// Planet-space origin of the mesh offsets.
    pub origin: DVec3,
    /// Grid positions relative to `origin` (the mesh f32 values).
    pub own_pos: Vec<[f32; 3]>,
    /// Grid unit normals (the mesh f32 values).
    pub own_normal: Vec<[f32; 3]>,
    /// Grid uv as built (the CPU truth of the uv kernel).
    pub own_uv: Vec<[f32; 2]>,
    /// The v1 attribute of every grid vertex (input of the surface rule).
    pub v1: Vec<[f32; 2]>,
    /// Grid directions (f64).
    pub dirs: Vec<DVec3>,
    /// Planet-space grid positions (f64), for the twin.
    pub pos: Vec<DVec3>,
    /// The parent lattice, `(n / 2 + 1)^2`, row-major.
    pub lattice: Vec<LatticeVertex>,
}

impl CellInputs {
    /// Builds the inputs from the CPU patch data of `id`; `None` when `id` is not buildable.
    #[must_use]
    pub fn new(terrain: &PlanetTerrain, model: &LodModel, id: PatchId) -> Option<Self> {
        let data = build_patch_data(terrain, model, id, &|| false)?;
        let n = terrain.cells_per_edge();
        let count = ((n + 1) * (n + 1)) as usize;
        let v = &data.mesh.vertices[..count];
        let lattice = if id.level() == 0 {
            Vec::new()
        } else {
            cube_morph_lattice(terrain, id, &data)
        };
        Some(Self {
            id,
            n,
            origin: data.mesh.origin,
            own_pos: v.iter().map(|x| x.position).collect(),
            own_normal: v.iter().map(|x| x.normal).collect(),
            own_uv: v.iter().map(|x| x.uv).collect(),
            v1: data.v1.clone(),
            dirs: data.dirs.clone(),
            pos: data.pos.clone(),
            lattice,
        })
    }

    fn octant(&self) -> (u32, u32) {
        let (x, y) = self.id.xy();
        (x & 1, y & 1)
    }
}

/// One morph target in planet space (f64).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    /// Position.
    pub pos: DVec3,
    /// uv.
    pub uv: [f32; 2],
    /// Unit normal.
    pub normal: DVec3,
}

/// The CPU twin of the morph kernel: the targets of the grid vertices of a cell from its parent
/// lattice, the same case analysis and functions as `cube_morph_targets` (which it equals).
/// Roots get identity targets.
#[must_use]
pub fn morph_from_lattice(inp: &CellInputs) -> (Vec<Target>, MorphStats) {
    let n = inp.n;
    let w = (n + 1) as usize;
    let half = n / 2;
    let m = (half + 1) as usize;
    let (ox, oy) = inp.octant();
    let mut stats = MorphStats::default();
    let mut out = Vec::with_capacity(w * w);
    for j in 0..=n {
        for i in 0..=n {
            let k = j as usize * w + i as usize;
            stats.vertices += 1;
            let own_n = DVec3::new(
                f64::from(inp.own_normal[k][0]),
                f64::from(inp.own_normal[k][1]),
                f64::from(inp.own_normal[k][2]),
            );
            let identity = Target {
                pos: inp.pos[k],
                uv: inp.own_uv[k],
                normal: own_n,
            };
            if inp.id.level() == 0 {
                out.push(identity);
                continue;
            }
            let (ni, nj) = (ox * n + i, oy * n + j);
            let (qi, qj) = ((ni / 2 - ox * half) as usize, (nj / 2 - oy * half) as usize);
            let at = |a: usize, b: usize| {
                let l = &inp.lattice[b * m + a];
                (l.pos, l.uv, l.ext)
            };
            let d = inp.dirs[k];
            let got: Option<(DVec3, [f32; 2], Ext)> = match (ni & 1, nj & 1) {
                (0, 0) => {
                    stats.copied += 1;
                    Some(at(qi, qj))
                }
                (1, 0) | (0, 1) => {
                    let (a2, b2) = if ni & 1 == 1 {
                        (qi + 1, qj)
                    } else {
                        (qi, qj + 1)
                    };
                    let t = chord_target_ext(at(qi, qj), at(a2, b2), d);
                    if t.is_some() {
                        stats.chord += 1;
                    }
                    t
                }
                _ => {
                    let (v00, v10, v11, v01) = (
                        at(qi, qj),
                        at(qi + 1, qj),
                        at(qi + 1, qj + 1),
                        at(qi, qj + 1),
                    );
                    let h1 = project_to_triangle(v00.0, v10.0, v11.0, d);
                    let h2 = project_to_triangle(v00.0, v11.0, v01.0, d);
                    let score = |h: &Option<MorphHit>| {
                        h.as_ref()
                            .map_or(f64::NEG_INFINITY, MorphHit::min_edge_dist)
                    };
                    let (hit, tri) = if score(&h1) >= score(&h2) {
                        (h1, [v00, v10, v11])
                    } else {
                        (h2, [v00, v11, v01])
                    };
                    hit.and_then(|h| {
                        let md = h.min_edge_dist();
                        if md < -EDGE_SNAP_M {
                            return None;
                        }
                        if md < 0.0 {
                            stats.extrapolated += 1;
                        } else {
                            stats.triangle += 1;
                        }
                        Some((
                            h.point,
                            blend_uv(h.w, [tri[0].1, tri[1].1, tri[2].1]),
                            blend_ext(h.w, [tri[0].2, tri[1].2, tri[2].2]),
                        ))
                    })
                }
            };
            out.push(match got {
                Some((p, uv, e)) => Target {
                    pos: p,
                    uv,
                    normal: ext_normal(e, own_n),
                },
                None => {
                    stats.identity += 1;
                    identity
                }
            });
        }
    }
    (out, stats)
}

/// Kernel output of one grid vertex.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellVertex {
    /// Surface attribute of the vertex.
    pub uv: [f32; 2],
    /// Morph target position, relative to the cell origin.
    pub morph_position: [f32; 3],
    /// Morph target uv.
    pub morph_uv: [f32; 2],
    /// Morph normal as the two packed snorm16 words of the vertex layout.
    pub morph_normal_words: [u32; 2],
}

impl CellVertex {
    /// The packed normal as unit-range floats.
    #[must_use]
    pub fn morph_normal(&self) -> [f32; 3] {
        let q = |w: u32| f32::from(w as u16 as i16) / 32767.0;
        [
            q(self.morph_normal_words[0]),
            q(self.morph_normal_words[0] >> 16),
            q(self.morph_normal_words[1]),
        ]
    }
}

/// Inputs of a batch of cells of one terrain, ready for the kernel.
pub struct CellBatch {
    ids: Vec<PatchId>,
    origins: Vec<DVec3>,
    descs: Vec<u8>,
    own: Vec<u8>,
    lat: Vec<u8>,
    verts: u32,
}

fn push_f(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

impl CellBatch {
    /// Prepares `ids` (all of one terrain) for the kernel from the CPU patch data.
    ///
    /// # Errors
    /// When [`unsupported_reason`] names a reason, the batch is empty or a cell cannot be built.
    pub fn new(
        terrain: &PlanetTerrain,
        model: &LodModel,
        ids: &[PatchId],
    ) -> Result<Self, &'static str> {
        if let Some(why) = unsupported_reason(terrain) {
            return Err(why);
        }
        if ids.is_empty() {
            return Err("empty cell batch");
        }
        let n = terrain.cells_per_edge();
        let verts = (n + 1) * (n + 1);
        let half = n / 2;
        let lat_per = (half + 1) * (half + 1);
        let p = terrain.params();
        let span = (p.max_relief() - p.sea_level) as f32;
        let mut me = Self {
            ids: ids.to_vec(),
            origins: Vec::new(),
            descs: Vec::new(),
            own: Vec::new(),
            lat: Vec::new(),
            verts,
        };
        for (t, &id) in ids.iter().enumerate() {
            let inp = CellInputs::new(terrain, model, id).ok_or("cell could not be built")?;
            let (ox, oy) = inp.octant();
            let root = id.level() == 0;
            for w in [
                n,
                ox,
                oy,
                u32::from(root),
                u32::from(!terrain.is_dataset()),
                t as u32 * verts,
                t as u32 * lat_per,
                t as u32 * verts,
                span.to_bits(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ] {
                push_u(&mut me.descs, w);
            }
            for k in 0..verts as usize {
                for c in inp.own_pos[k].iter().chain(&inp.own_normal[k]) {
                    push_f(&mut me.own, *c);
                }
                for c in [inp.dirs[k].x, inp.dirs[k].y, inp.dirs[k].z] {
                    push_f(&mut me.own, c as f32);
                }
                push_f(&mut me.own, inp.v1[k][0]);
                push_f(&mut me.own, inp.v1[k][1]);
                push_f(&mut me.own, 0.0);
            }
            // A root has no lattice; the slot keeps the batch addressing uniform.
            let o = inp.origin;
            let mut lat = vec![0u8; 0];
            for l in &inp.lattice {
                let r = DVec3::new(l.pos.x - o.x, l.pos.y - o.y, l.pos.z - o.z);
                for c in [r.x, r.y, r.z] {
                    push_f(&mut lat, c as f32);
                }
                push_f(&mut lat, l.v1[0]);
                push_f(&mut lat, l.v1[1]);
                for c in [
                    l.dir.x, l.dir.y, l.dir.z, l.nrm_uv.x, l.nrm_uv.y, l.nrm_uv.z,
                ] {
                    push_f(&mut lat, c as f32);
                }
                for c in [l.ext[0], l.ext[1], l.ext[2]] {
                    push_f(&mut lat, c as f32);
                }
                push_f(&mut lat, 0.0);
                push_f(&mut lat, 0.0);
            }
            lat.resize(lat_per as usize * LAT_WORDS * 4, 0);
            me.lat.extend_from_slice(&lat);
            me.origins.push(inp.origin);
        }
        Ok(me)
    }

    /// Cells of the batch, in output order.
    #[must_use]
    pub fn ids(&self) -> &[PatchId] {
        &self.ids
    }

    /// Grid vertices per cell.
    #[must_use]
    pub fn vertices_per_cell(&self) -> u32 {
        self.verts
    }

    /// Bytes of the kept output.
    #[must_use]
    pub fn output_bytes(&self) -> u64 {
        self.ids.len() as u64 * u64::from(self.verts) * OUT_WORDS as u64 * 4
    }

    /// The four run buffers: descriptors, own records, lattice, zeroed output (index [`BUF_OUT`]).
    #[must_use]
    pub fn buffers(&self) -> [ProgramBuffer<'_>; 4] {
        [
            ProgramBuffer::Input(&self.descs),
            ProgramBuffer::Input(&self.own),
            ProgramBuffer::Input(&self.lat),
            ProgramBuffer::Output(self.output_bytes()),
        ]
    }

    /// The single pass.
    #[must_use]
    pub fn passes(&self) -> Vec<ProgramPass> {
        vec![ProgramPass {
            program: program(),
            buffers: vec![0, 1, 2, 3],
            groups: [self.verts.div_ceil(WORKGROUP), self.ids.len() as u32, 1],
        }]
    }

    /// Splits the read-back output into cells.
    #[must_use]
    pub fn decode(&self, out: &[u8]) -> Vec<Vec<CellVertex>> {
        let w = |i: usize| {
            u32::from_le_bytes([out[i * 4], out[i * 4 + 1], out[i * 4 + 2], out[i * 4 + 3]])
        };
        let f = |i: usize| f32::from_bits(w(i));
        let nv = self.verts as usize;
        (0..self.ids.len())
            .map(|t| {
                (0..nv)
                    .map(|k| {
                        let o = (t * nv + k) * OUT_WORDS;
                        CellVertex {
                            uv: [f(o), f(o + 1)],
                            morph_position: [f(o + 2), f(o + 3), f(o + 4)],
                            morph_uv: [f(o + 5), f(o + 6)],
                            morph_normal_words: [w(o + 7), w(o + 8)],
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// Runs the batch with a blocking runner (such as `WgpuBackend::run_program`).
    ///
    /// # Errors
    /// Whatever `run` reports, or a short readback.
    pub fn run_blocking(
        &self,
        run: impl FnOnce(
            &[ProgramBuffer<'_>],
            &[ProgramPass],
            &[usize],
        ) -> Result<ProgramRun, RenderError>,
    ) -> Result<Vec<Vec<CellVertex>>, RenderError> {
        let r = run(&self.buffers(), &self.passes(), &[BUF_OUT])?;
        let Some(bytes) = r.read.first() else {
            return Err(RenderError::Backend("cell kernel returned no data".into()));
        };
        if bytes.len() as u64 != self.output_bytes() {
            return Err(RenderError::Backend(
                "cell kernel output has the wrong size".into(),
            ));
        }
        Ok(self.decode(bytes))
    }
}

/// Compares kernel output `gpu` (one `Vec` per id of `ids`) with the CPU `CellMesh` of every id,
/// per field of [`GPU_CELL_PARITY`] (the position tolerance scaled per cell by [`parity_table`]),
/// aggregated over the cells: uv, morph position, morph uv, morph normal.
#[must_use]
pub fn compare_with_cpu(
    terrain: &PlanetTerrain,
    model: &LodModel,
    ids: &[PatchId],
    gpu: &[Vec<CellVertex>],
) -> Vec<ParityReport> {
    let n = terrain.cells_per_edge();
    let count = ((n + 1) * (n + 1)) as usize;
    let cube = CubeSphere::new(n);
    let mut total: Vec<ParityReport> = GPU_CELL_PARITY
        .iter()
        .map(|t| ParityReport {
            field: t.field,
            total: 0,
            bad: 0,
            max_abs_diff: 0.0,
            passed: true,
        })
        .collect();
    let f = |v: &[f32]| v.iter().map(|x| f64::from(*x)).collect::<Vec<_>>();
    for (id, g) in ids.iter().zip(gpu) {
        let Some(mesh) = cube.build_mesh(*id, terrain, model, false, &|| false) else {
            continue;
        };
        let extent = mesh.vertices[..count]
            .iter()
            .flat_map(|v| v.position)
            .fold(0.0f64, |a, x| a.max(f64::from(x.abs())));
        let mut cpu: [Vec<f64>; 4] = Default::default();
        let mut got: [Vec<f64>; 4] = Default::default();
        for (k, o) in g.iter().enumerate().take(count) {
            let (v, m) = (&mesh.vertices[k], &mesh.morph[k]);
            cpu[0].extend(f(&v.uv));
            got[0].extend(f(&o.uv));
            cpu[1].extend(f(&m.position));
            got[1].extend(f(&o.morph_position));
            cpu[2].extend(f(&m.uv));
            got[2].extend(f(&o.morph_uv));
            cpu[3].extend(f(&m.normal));
            got[3].extend(f(&o.morph_normal()));
        }
        for (i, t) in parity_table(extent).iter().enumerate() {
            let r = compare_field(t, &cpu[i], &got[i]);
            total[i].total += r.total;
            total[i].bad += r.bad;
            total[i].max_abs_diff = total[i].max_abs_diff.max(r.max_abs_diff);
            total[i].passed &= r.passed;
        }
    }
    total
}

/// Angle of one grid step at level 0, as the builders use it (kept for tests).
#[doc(hidden)]
#[must_use]
pub fn sample_angle0(n: u32) -> f64 {
    FRAC_PI_2 / f64::from(n)
}
