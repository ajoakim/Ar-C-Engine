//! GPU colour-detail synthesis (Phase 31, ADR-0046): a per-patch colour tile built from the colour
//! of the patch's grid vertices plus detail noise, cover-class contrast, slope shedding and a
//! shoreline splat between the land and the water colour of the ADR-0021 sidecar.
//!
//! The CPU twin [`synth_texel`] is the truth; the WGSL kernel (`gpu_colour.wgsl`) must match it
//! within [`GPU_COLOUR_PARITY`]. Both read the SAME rule table: [`RULE_VALUES`] is declared once
//! below, the CPU reads it by the `R_*` indices and the GPU gets it as an `array<f32>` plus
//! index constants generated from [`RULE_NAMES`] and prepended to the kernel source. Nothing here
//! edits the CPU colour path (`VertexColour`, the palettes, the cell payload bytes, `fs_color`).

use std::sync::OnceLock;

use engine_sdk::{
    ComputePath, ComputeProgram, ComputeWorkload, DVec3, GpuCapabilities, ProgramBinding,
    ProgramBuffer, ProgramPass, ProgramRun, RenderError, TileOutput, Tolerance, choose_tile_output,
    run_with_fallback,
};

use crate::heights::SHORE_FIELD_MAX;
use crate::mapping::vertex_dir;
use crate::mesh::PatchMesh;
use crate::patch_id::PatchId;
use crate::terrain::PlanetTerrain;

/// Texels per tile edge (a multiple of 64, see `engine_sdk::TileArrayDesc`).
pub const TILE_SIZE: u32 = 64;
/// Workgroup size of the kernel entry points.
pub const WORKGROUP: u32 = 64;
/// Storage buffers of the buffer program (3 inputs and the output).
pub const STORAGE_BUFFERS: u32 = 4;
/// Period of the noise lattice in metres (ADR-0021: the fragment detail repeats every 2^17 m).
pub const LATTICE_M: f64 = 131_072.0;

macro_rules! rule_table {
    ($($konst:ident = $val:expr),+ $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(usize)]
        enum Idx { $($konst),+ }
        $(
            #[doc = concat!("Index of the rule `", stringify!($konst), "` in the rule table.")]
            pub const $konst: usize = Idx::$konst as usize;
        )+
        /// Names of the rules in table order (the WGSL index constants are generated from them).
        pub const RULE_NAMES: &[&str] = &[$(stringify!($konst)),+];
        /// The rule values: the one spec the CPU twin and the GPU kernel both consume.
        pub const RULE_VALUES: &[f32] = &[$($val),+];
    };
}

rule_table! {
    // Noise octaves: lattice wavelength in metres (powers of two up to 2^17) and weight. An
    // octave is cross-faded by wavelength / texel size: fully on above FADE_HI texels, off below
    // FADE_LO (the texel stand-in of the pixel-footprint rule of `fs_color`).
    R_WAVE0 = 2048.0, R_WAVE1 = 512.0, R_WAVE2 = 128.0, R_WAVE3 = 32.0, R_WAVE4 = 8.0, R_WAVE5 = 2.0,
    R_WT0 = 0.30, R_WT1 = 0.26, R_WT2 = 0.20, R_WT3 = 0.14, R_WT4 = 0.10, R_WT5 = 0.07,
    R_FADE_LO = 1.5, R_FADE_HI = 6.0,
    // Cover classes read from the land colour (sRGB 0..1): water-like, snow, sand, vegetation.
    R_WL_LO = 0.04, R_WL_HI = 0.16,
    R_SNOW_LO = 0.62, R_SNOW_HI = 0.78,
    R_SAND_LO = 0.10, R_SAND_HI = 0.22, R_SAND_G0 = -0.02, R_SAND_G1 = 0.04,
    R_VEG_LO = 0.02, R_VEG_HI = 0.10,
    // Contrast of the detail per class (`1 + k n`, n zero-mean), the floor of the relief scaling
    // and the (small) contrast on water.
    R_K_SNOW = 0.05, R_K_SAND = 0.12, R_K_VEG = 0.20, R_K_ROCK = 0.22,
    R_RELIEF_FLOOR = 0.35, R_WATER_K = 0.03,
    // Zero-mean red against blue shift.
    R_HUE = 0.04,
    // Steep ground (slope = 1 - cos) sheds snow and vegetation toward the rock tone (linear).
    R_SLOPE_LO = 0.02, R_SLOPE_HI = 0.10, R_SHED_GAIN = 1.0,
    R_ROCK_R = 0.20, R_ROCK_G = 0.17, R_ROCK_B = 0.14,
    // Soft knee against clipping of lit snow (linear light).
    R_KNEE = 0.80,
    // Shoreline splat: smoothstep of the field (0.5 at the shore) perturbed by noise.
    R_SHORE_MID = 0.5, R_SHORE_BAND = 0.06, R_SHORE_NOISE = 0.05,
}

/// The rule values as the words the kernel reads.
#[must_use]
pub fn rule_words() -> Vec<f32> {
    RULE_VALUES.to_vec()
}

/// `const R_NAME: u32 = i;` lines generated from the rule table.
#[must_use]
pub fn wgsl_prelude() -> String {
    let mut s = String::new();
    for (i, n) in RULE_NAMES.iter().enumerate() {
        s.push_str(&format!("const {n}: u32 = {i}u;\n"));
    }
    s
}

const KERNEL: &str = include_str!("gpu_colour.wgsl");

const ENTRY_BUF: &str = "
@group(0) @binding(3) var<storage, read_write> out_buf: array<u32>;
@compute @workgroup_size(64)
fn colour_buf(@builtin(global_invocation_id) g: vec3<u32>) {
    let tile = g.y;
    let t_size = descs[tile * DW + 6u];
    if (g.x >= t_size * t_size) { return; }
    let c = synth(tile, g.x % t_size, g.x / t_size);
    out_buf[descs[tile * DW + 5u] + g.x] = pack_rgba8(c);
}
";

const ENTRY_TEX: &str = "
@group(0) @binding(3) var out_tex: texture_storage_2d_array<rgba8unorm, write>;
@compute @workgroup_size(64)
fn colour_tex(@builtin(global_invocation_id) g: vec3<u32>) {
    let tile = g.y;
    let t_size = descs[tile * DW + 6u];
    if (g.x >= t_size * t_size) { return; }
    let x = g.x % t_size;
    let y = g.x / t_size;
    textureStore(out_tex, vec2<i32>(i32(x), i32(y)), i32(descs[tile * DW + 4u]), synth(tile, x, y));
}
";

static BINDINGS_BUF: [ProgramBinding; 4] = [
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadWrite,
];
static BINDINGS_TEX: [ProgramBinding; 3] = [ProgramBinding::ReadOnly; 3];

struct Programs {
    buf: ComputeProgram,
    tex: ComputeProgram,
}

fn programs() -> &'static Programs {
    static P: OnceLock<Programs> = OnceLock::new();
    P.get_or_init(|| {
        let head = wgsl_prelude() + KERNEL;
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        Programs {
            buf: ComputeProgram {
                name: "planet_colour_buf",
                wgsl: leak(head.clone() + ENTRY_BUF),
                entry: "colour_buf",
                bindings: &BINDINGS_BUF,
            },
            tex: ComputeProgram {
                name: "planet_colour_tex",
                wgsl: leak(head + ENTRY_TEX),
                entry: "colour_tex",
                bindings: &BINDINGS_TEX,
            },
        }
    })
}

/// The buffer-output program: inputs `descs`, `rules`, `verts` and the packed RGBA8 output.
#[must_use]
pub fn program_buf() -> &'static ComputeProgram {
    &programs().buf
}

/// The storage-texture-output program: the same three inputs, the tile array at binding 3.
#[must_use]
pub fn program_tex() -> &'static ComputeProgram {
    &programs().tex
}

/// Whether the GPU colour path is on by default. The Phase 31 benchmark verdict decides it
/// (ADR-0046); `ARC_GPU_COLOUR=1` or `0` overrides.
pub const DEFAULT_ON: bool = false;
/// Environment variable that switches the GPU colour path.
pub const ENV_FLAG: &str = "ARC_GPU_COLOUR";

/// Whether the GPU colour path is requested: `ARC_GPU_COLOUR=1` on, `0` off, else [`DEFAULT_ON`].
#[must_use]
pub fn enabled() -> bool {
    match std::env::var(ENV_FLAG).as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => DEFAULT_ON,
    }
}

/// Per-channel tolerance of the kernel against the CPU twin in byte units: the same f32
/// arithmetic on both sides, so only fused multiply-add, the square root and the unorm rounding
/// at a `.5` tie differ. Measured values are in ADR-0046.
pub const GPU_COLOUR_PARITY: [Tolerance; 3] = [
    Tolerance {
        field: "red",
        abs: 2.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "green",
        abs: 2.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
    Tolerance {
        field: "blue",
        abs: 2.0,
        rel: 0.0,
        max_bad_fraction: 0.0,
    },
];

/// The inputs of one colour tile: `(n + 1)^2` grid vertices of three `vec4` each (see the header
/// of `gpu_colour.wgsl`), a noise seed and the texel footprint in metres.
#[derive(Debug, Clone, PartialEq)]
pub struct ColourTile {
    /// The patch.
    pub id: PatchId,
    /// Cells per patch edge.
    pub n: u32,
    /// Noise seed (the world seed folded to 32 bits).
    pub seed: u32,
    /// Ground size of one texel in metres.
    pub texel_m: f32,
    /// `3 * (n + 1)^2` vectors, row-major.
    pub verts: Vec<[f32; 4]>,
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
        lerp(a[3], b[3], t),
    ]
}

fn hash3(ix: u32, iy: u32, iz: u32, s: u32) -> f32 {
    let mut h = (ix.wrapping_mul(0x9E37_79B1) ^ iy.wrapping_mul(0x85EB_CA77))
        ^ (iz.wrapping_mul(0xC2B2_AE3D) ^ s);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Periodic value noise in `[0, 1)`: lattice cells `wave` metres wide, repeating every 2^17 m.
fn vnoise(p: [f32; 3], wave: f32, seed: u32) -> f32 {
    let q = [p[0] / wave, p[1] / wave, p[2] / wave];
    let fl = [q[0].floor(), q[1].floor(), q[2].floor()];
    let u: [f32; 3] = core::array::from_fn(|i| {
        let f = q[i] - fl[i];
        f * f * (3.0 - 2.0 * f)
    });
    let mask = (LATTICE_M as f32 / wave) as u32 - 1;
    let c = |v: f32| (v as i32) as u32 & mask;
    let (x0, y0, z0) = (c(fl[0]), c(fl[1]), c(fl[2]));
    let (x1, y1, z1) = ((x0 + 1) & mask, (y0 + 1) & mask, (z0 + 1) & mask);
    let a = lerp(hash3(x0, y0, z0, seed), hash3(x1, y0, z0, seed), u[0]);
    let b = lerp(hash3(x0, y1, z0, seed), hash3(x1, y1, z0, seed), u[0]);
    let cc = lerp(hash3(x0, y0, z1, seed), hash3(x1, y0, z1, seed), u[0]);
    let d = lerp(hash3(x0, y1, z1, seed), hash3(x1, y1, z1, seed), u[0]);
    lerp(lerp(a, b, u[1]), lerp(cc, d, u[1]), u[2])
}

/// Octave `k`: zero-mean noise and its cross-fade by the texel footprint.
fn octave(r: &[f32], k: usize, p: [f32; 3], seed: u32, texel: f32) -> (f32, f32) {
    let wave = r[R_WAVE0 + k];
    let n =
        2.0 * vnoise(
            p,
            wave,
            seed.wrapping_add((k as u32).wrapping_mul(0x9E37_79B9)),
        ) - 1.0;
    (n, smoothstep(r[R_FADE_LO], r[R_FADE_HI], wave / texel))
}

fn knee(r: &[f32], x: f32) -> f32 {
    let t = r[R_KNEE];
    let e = (x - t).max(0.0);
    x - e + e / (1.0 + e / (1.0 - t))
}

/// The CPU twin: colour of texel `(x, y)` of a `t_size`-texel tile as sRGB `[r, g, b, 1]` in
/// `[0, 1]`, under the rule words `r` (normally [`RULE_VALUES`]). Mirrors `synth` in
/// `gpu_colour.wgsl` operation for operation.
#[must_use]
pub fn synth_texel(r: &[f32], tile: &ColourTile, t_size: u32, x: u32, y: u32) -> [f32; 4] {
    let n = tile.n;
    let fx = x as f32 / (t_size - 1) as f32 * n as f32;
    let fy = y as f32 / (t_size - 1) as f32 * n as f32;
    let gx = (fx.floor() as u32).min(n - 1);
    let gy = (fy.floor() as u32).min(n - 1);
    let (tx, ty) = (fx - gx as f32, fy - gy as f32);
    let stride = n + 1;
    let i00 = (3 * (gy * stride + gx)) as usize;
    let i10 = i00 + 3;
    let i01 = (3 * ((gy + 1) * stride + gx)) as usize;
    let i11 = i01 + 3;
    let v = &tile.verts;
    let at = |o: usize| {
        lerp4(
            lerp4(v[i00 + o], v[i10 + o], tx),
            lerp4(v[i01 + o], v[i11 + o], tx),
            ty,
        )
    };
    let (a, w, p) = (at(0), at(1), at(2));
    let land = [a[0], a[1], a[2]];
    let relief = a[3];
    let water = [w[0], w[1], w[2]];
    let field = w[3];
    let pos = [p[0], p[1], p[2]];
    let slope = p[3];

    let o: [(f32, f32); 6] = core::array::from_fn(|k| octave(r, k, pos, tile.seed, tile.texel_m));
    let wsum = r[R_WT0] + r[R_WT1] + r[R_WT2] + r[R_WT3] + r[R_WT4] + r[R_WT5];
    let nsum = (o[0].0 * o[0].1 * r[R_WT0]
        + o[1].0 * o[1].1 * r[R_WT1]
        + o[2].0 * o[2].1 * r[R_WT2]
        + o[3].0 * o[3].1 * r[R_WT3]
        + o[4].0 * o[4].1 * r[R_WT4]
        + o[5].0 * o[5].1 * r[R_WT5])
        / wsum;
    let hue = o[2].0 * o[2].1;
    let shore_n = o[3].0 * o[3].1;

    let mn = land[0].min(land[1].min(land[2]));
    let wl = smoothstep(r[R_WL_LO], r[R_WL_HI], land[2] - land[0].max(land[1]));
    let snow = smoothstep(r[R_SNOW_LO], r[R_SNOW_HI], mn);
    let sand = smoothstep(r[R_SAND_LO], r[R_SAND_HI], land[0] - land[2])
        * smoothstep(r[R_SAND_G0], r[R_SAND_G1], land[0] - land[1])
        * (1.0 - snow);
    let veg = smoothstep(r[R_VEG_LO], r[R_VEG_HI], land[1] - land[0].max(land[2]))
        * (1.0 - snow)
        * (1.0 - sand);
    let rock = (1.0 - snow - sand - veg).max(0.0);
    let k_land = snow * r[R_K_SNOW] + sand * r[R_K_SAND] + veg * r[R_K_VEG] + rock * r[R_K_ROCK];
    let k = lerp(
        k_land * (r[R_RELIEF_FLOOR] + (1.0 - r[R_RELIEF_FLOOR]) * relief),
        r[R_WATER_K],
        wl,
    );
    let mult = (1.0 + k * nsum).max(0.0);

    let mut ln = [
        land[0] * land[0] * mult,
        land[1] * land[1] * mult,
        land[2] * land[2] * mult,
    ];
    ln[0] *= 1.0 + r[R_HUE] * hue;
    ln[2] *= 1.0 - r[R_HUE] * hue;
    let shed =
        (smoothstep(r[R_SLOPE_LO], r[R_SLOPE_HI], slope) * (snow + veg) * r[R_SHED_GAIN]).min(1.0);
    let rock_lin = [r[R_ROCK_R] * mult, r[R_ROCK_G] * mult, r[R_ROCK_B] * mult];
    for c in 0..3 {
        ln[c] += (rock_lin[c] - ln[c]) * shed;
        ln[c] = knee(r, ln[c]);
    }
    let wmult = (1.0 + r[R_WATER_K] * nsum).max(0.0);
    let s = smoothstep(
        r[R_SHORE_MID] - r[R_SHORE_BAND],
        r[R_SHORE_MID] + r[R_SHORE_BAND],
        field + r[R_SHORE_NOISE] * shore_n,
    );
    let mut out = [0.0f32, 0.0, 0.0, 1.0];
    for c in 0..3 {
        let wn = water[c] * water[c] * wmult;
        out[c] = (ln[c] + (wn - ln[c]) * s).clamp(0.0, 1.0).sqrt();
    }
    out
}

/// Packs one colour like the kernel: `floor(c * 255 + 0.5)` per channel, alpha 255.
#[must_use]
pub fn pack_rgba8(c: [f32; 4]) -> [u8; 4] {
    let q = |v: f32| (v * 255.0 + 0.5).floor() as u8;
    [q(c[0]), q(c[1]), q(c[2]), 255]
}

/// The CPU twin of a whole tile: `t_size * t_size` RGBA8 texels, row-major.
#[must_use]
pub fn synth_tile(r: &[f32], tile: &ColourTile, t_size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((t_size * t_size * 4) as usize);
    for y in 0..t_size {
        for x in 0..t_size {
            out.extend_from_slice(&pack_rgba8(synth_texel(r, tile, t_size, x, y)));
        }
    }
    out
}

fn srgb_unit(c: [u8; 3]) -> [f32; 3] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    ]
}

/// Bilinear palette colour at `uv` (repeat addressing, texel centres at `(i + 0.5) / size`), the
/// lookup the lit shader makes for a procedural vertex, in sRGB `0..1`.
#[must_use]
pub fn palette_colour(palette: &[u8], width: u32, uv: [f32; 2]) -> [f32; 3] {
    let h = palette.len() as u32 / (4 * width);
    let fx = uv[0] * width as f32 - 0.5;
    let fy = uv[1] * h as f32 - 0.5;
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let at = |x: f32, y: f32, c: usize| {
        let xi = (x as i64).rem_euclid(i64::from(width)) as usize;
        let yi = (y as i64).rem_euclid(i64::from(h)) as usize;
        f32::from(palette[(yi * width as usize + xi) * 4 + c]) / 255.0
    };
    let mut out = [0.0; 3];
    for (c, o) in out.iter_mut().enumerate() {
        let top = lerp(at(x0, y0, c), at(x0 + 1.0, y0, c), tx);
        let bot = lerp(at(x0, y0 + 1.0, c), at(x0 + 1.0, y0 + 1.0, c), tx);
        *o = lerp(top, bot, ty);
    }
    out
}

struct Frame {
    positions_noise: Vec<[f32; 3]>,
    slopes: Vec<f32>,
    texel_m: f32,
}

/// Noise position, slope and texel size of a patch mesh: the noise position is the patch origin
/// modulo the lattice plus the origin-relative vertex position (world-fixed, unwrapped), the slope
/// is `1 - cos` of the normal against the local up.
fn frame(mesh: &PatchMesh, n: u32) -> Frame {
    let count = ((n + 1) * (n + 1)) as usize;
    let o = [
        mesh.origin.x.rem_euclid(LATTICE_M) as f32,
        mesh.origin.y.rem_euclid(LATTICE_M) as f32,
        mesh.origin.z.rem_euclid(LATTICE_M) as f32,
    ];
    let mut positions_noise = Vec::with_capacity(count);
    let mut slopes = Vec::with_capacity(count);
    for v in &mesh.vertices[..count] {
        let p = v.position;
        positions_noise.push([o[0] + p[0], o[1] + p[1], o[2] + p[2]]);
        let up = (mesh.origin + DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
            .normalize();
        let nn = v.normal;
        let dot = f64::from(nn[0]) * up.x + f64::from(nn[1]) * up.y + f64::from(nn[2]) * up.z;
        slopes.push((1.0 - dot).clamp(0.0, 1.0) as f32);
    }
    let a = mesh.vertices[0].position;
    let b = mesh.vertices[n as usize].position;
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let d = (dx * dx + dy * dy + dz * dz).sqrt();
    Frame {
        positions_noise,
        slopes,
        texel_m: d / (TILE_SIZE - 1) as f32,
    }
}

fn seed32(terrain: &PlanetTerrain) -> u32 {
    let s = terrain.seeds().detail;
    (s ^ (s >> 32)) as u32
}

impl ColourTile {
    /// A tile of a procedural planet: the land and the water colour are the palette colour of the
    /// vertex uv (the lit shader's lookup), there is no shoreline field, and the relief character
    /// is derived from the slope. `mesh` is `build_patch(terrain, ..)` of `id`.
    #[must_use]
    pub fn procedural(
        terrain: &PlanetTerrain,
        id: PatchId,
        mesh: &PatchMesh,
        palette: &[u8],
        palette_width: u32,
    ) -> Self {
        let n = terrain.cells_per_edge();
        let f = frame(mesh, n);
        let mut verts = Vec::with_capacity(3 * f.slopes.len());
        for (k, v) in mesh.vertices[..f.slopes.len()].iter().enumerate() {
            let c = palette_colour(palette, palette_width, v.uv);
            let relief = (f.slopes[k] / 0.1).sqrt().min(1.0);
            let q = f.positions_noise[k];
            verts.push([c[0], c[1], c[2], relief]);
            verts.push([c[0], c[1], c[2], 0.0]);
            verts.push([q[0], q[1], q[2], f.slopes[k]]);
        }
        Self {
            id,
            n,
            seed: seed32(terrain),
            texel_m: f.texel_m,
            verts,
        }
    }

    /// A tile of a dataset planet with a colour layer: land colour, water colour, shoreline field
    /// and relief character come from the ADR-0021 sidecar (`PlanetTerrain::vertex_colour_lv`,
    /// the call the dataset mesh builder makes). `None` without a colour layer.
    #[must_use]
    pub fn dataset(terrain: &PlanetTerrain, id: PatchId, mesh: &PatchMesh) -> Option<Self> {
        if !terrain.has_colour() {
            return None;
        }
        let n = terrain.cells_per_edge();
        let f = frame(mesh, n);
        let angle0 = core::f64::consts::FRAC_PI_2 / f64::from(n);
        let mut verts = Vec::with_capacity(3 * f.slopes.len());
        for j in 0..=n {
            for i in 0..=n {
                let k = (j * (n + 1) + i) as usize;
                let c = terrain.vertex_colour_lv(vertex_dir(id, n, i, j), id.level(), angle0)?;
                let (l, w) = (srgb_unit(c.land), srgb_unit(c.water));
                let q = f.positions_noise[k];
                verts.push([l[0], l[1], l[2], f32::from(c.rough) / 255.0]);
                verts.push([w[0], w[1], w[2], c.field() as f32 / SHORE_FIELD_MAX as f32]);
                verts.push([q[0], q[1], q[2], f.slopes[k]]);
            }
        }
        Some(Self {
            id,
            n,
            seed: seed32(terrain),
            texel_m: f.texel_m,
            verts,
        })
    }
}

/// Inputs of a batch of tiles in the layout of the kernel.
pub struct ColourBatch {
    descs: Vec<u8>,
    rules: Vec<u8>,
    verts: Vec<u8>,
    tiles: u32,
}

impl ColourBatch {
    /// Packs `tiles` (all with `TILE_SIZE` texels, the same `n`) with the rule table `rules`.
    ///
    /// # Errors
    /// When the batch is empty or the tiles have different shapes.
    pub fn new(tiles: &[ColourTile], rules: &[f32]) -> Result<Self, &'static str> {
        let Some(first) = tiles.first() else {
            return Err("empty colour batch");
        };
        if tiles.iter().any(|t| t.n != first.n) {
            return Err("tiles of one batch must share the cell count");
        }
        let mut descs = Vec::new();
        let mut verts = Vec::new();
        let mut voff = 0u32;
        for (i, t) in tiles.iter().enumerate() {
            for w in [
                t.n,
                voff,
                t.seed,
                t.texel_m.to_bits(),
                i as u32,
                i as u32 * TILE_SIZE * TILE_SIZE,
                TILE_SIZE,
                0,
            ] {
                descs.extend_from_slice(&w.to_le_bytes());
            }
            for v in &t.verts {
                for c in v {
                    verts.extend_from_slice(&c.to_le_bytes());
                }
            }
            voff += t.verts.len() as u32;
        }
        Ok(Self {
            descs,
            rules: rules.iter().flat_map(|f| f.to_le_bytes()).collect(),
            verts,
            tiles: tiles.len() as u32,
        })
    }

    /// Number of tiles.
    #[must_use]
    pub fn tiles(&self) -> u32 {
        self.tiles
    }

    /// Bytes of the packed RGBA8 output (buffer path).
    #[must_use]
    pub fn output_bytes(&self) -> u64 {
        u64::from(self.tiles) * u64::from(TILE_SIZE * TILE_SIZE) * 4
    }

    /// The three read-only inputs (descriptors, rules, vertices).
    #[must_use]
    pub fn inputs(&self) -> [&[u8]; 3] {
        [&self.descs, &self.rules, &self.verts]
    }

    /// Buffers of the buffer program: the three inputs and the zeroed output (index 3).
    #[must_use]
    pub fn buffers(&self) -> [ProgramBuffer<'_>; 4] {
        [
            ProgramBuffer::Input(&self.descs),
            ProgramBuffer::Input(&self.rules),
            ProgramBuffer::Input(&self.verts),
            ProgramBuffer::Output(self.output_bytes()),
        ]
    }

    /// Workgroups: texels along x, tiles along y.
    #[must_use]
    pub fn groups(&self) -> [u32; 3] {
        [(TILE_SIZE * TILE_SIZE).div_ceil(WORKGROUP), self.tiles, 1]
    }

    /// The pass of the buffer program.
    #[must_use]
    pub fn passes(&self) -> Vec<ProgramPass> {
        vec![ProgramPass {
            program: program_buf(),
            buffers: vec![0, 1, 2, 3],
            groups: self.groups(),
        }]
    }

    /// Runs the buffer program with a blocking runner (such as `WgpuBackend::run_program`) and
    /// returns the RGBA8 bytes of each tile.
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
    ) -> Result<(Vec<Vec<u8>>, ProgramRun), RenderError> {
        let r = run(&self.buffers(), &self.passes(), &[3])?;
        let Some(bytes) = r.read.first() else {
            return Err(RenderError::Backend(
                "colour kernel returned no data".into(),
            ));
        };
        let per = (TILE_SIZE * TILE_SIZE * 4) as usize;
        if bytes.len() != per * self.tiles as usize {
            return Err(RenderError::Backend(
                "colour kernel output has the wrong size".into(),
            ));
        }
        Ok((bytes.chunks(per).map(<[u8]>::to_vec).collect(), r))
    }
}

/// The kernel as a [`ComputeWorkload`]: the capability test and the CPU twin.
pub struct ColourWorkload;

impl ComputeWorkload for ColourWorkload {
    type Input = Vec<ColourTile>;
    type Output = Vec<Vec<u8>>;

    fn name(&self) -> &'static str {
        "colour_detail"
    }

    fn supported(&self, caps: &GpuCapabilities) -> bool {
        caps.compute
            && caps.max_storage_buffers_per_stage >= STORAGE_BUFFERS
            && caps.max_invocations_per_workgroup >= WORKGROUP
            && caps.max_workgroup_size_x >= WORKGROUP
    }

    fn cpu(&self, input: &Vec<ColourTile>) -> Vec<Vec<u8>> {
        input
            .iter()
            .map(|t| synth_tile(RULE_VALUES, t, TILE_SIZE))
            .collect()
    }
}

/// What a [`generate_tiles`] call did, for the diagnostics overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuColourReport {
    /// Which implementation produced the tiles.
    pub path: ComputePath,
    /// Output the adapter would use for the tile array (buffer or storage texture).
    pub output: TileOutput,
    /// Why the CPU path ran when the GPU path was not used; `None` when the GPU ran.
    pub notice: Option<String>,
    /// Kernel time (GPU timestamps or CPU timers) of the GPU run.
    pub ms: Option<f64>,
}

/// Synthesises `tiles`: the GPU kernel when the flag is on, the adapter supports it and the run
/// succeeds; otherwise the CPU twin, with a notice that says why.
pub fn generate_tiles(
    caps: &GpuCapabilities,
    tiles: &Vec<ColourTile>,
    run: impl FnOnce(&[ProgramBuffer<'_>], &[ProgramPass], &[usize]) -> Result<ProgramRun, RenderError>,
) -> (Vec<Vec<u8>>, GpuColourReport) {
    if !enabled() {
        return (
            ColourWorkload.cpu(tiles),
            GpuColourReport {
                path: ComputePath::Cpu,
                output: choose_tile_output(caps),
                notice: Some(format!("gpu colour: off ({ENV_FLAG})")),
                ms: None,
            },
        );
    }
    generate_tiles_forced(caps, tiles, run)
}

/// [`generate_tiles`] without the flag check (tests and the benchmark).
pub fn generate_tiles_forced(
    caps: &GpuCapabilities,
    tiles: &Vec<ColourTile>,
    run: impl FnOnce(&[ProgramBuffer<'_>], &[ProgramPass], &[usize]) -> Result<ProgramRun, RenderError>,
) -> (Vec<Vec<u8>>, GpuColourReport) {
    let mut why: Option<String> = None;
    let mut ms = None;
    let (out, path) = run_with_fallback(&ColourWorkload, caps, tiles, |i| {
        let batch = ColourBatch::new(i, RULE_VALUES).map_err(|e| RenderError::Backend(e.into()))?;
        match batch.run_blocking(run) {
            Ok((t, r)) => {
                ms = r.timing.map(|t| t.ms);
                Ok(t)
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
            "gpu colour: CPU fallback ({})",
            why.unwrap_or_else(|| "adapter not supported".into())
        )),
    };
    (
        out,
        GpuColourReport {
            path,
            output: choose_tile_output(caps),
            notice,
            ms,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Face;

    fn flat_tile(land: [f32; 3], water: [f32; 3], field: f32, seed: u32) -> ColourTile {
        let n = 2u32;
        let mut verts = Vec::new();
        for j in 0..=n {
            for i in 0..=n {
                verts.push([land[0], land[1], land[2], 0.5]);
                verts.push([water[0], water[1], water[2], field]);
                verts.push([100.0 + i as f32 * 10.0, 50.0, 20.0 + j as f32 * 10.0, 0.0]);
            }
        }
        ColourTile {
            id: PatchId::new(Face::PosX, 0, 0, 0).expect("id"),
            n,
            seed,
            texel_m: 0.5,
            verts,
        }
    }

    #[test]
    fn the_generated_prelude_covers_every_rule_once_in_table_order() {
        assert_eq!(RULE_NAMES.len(), RULE_VALUES.len());
        assert_eq!(RULE_NAMES[R_WAVE0], "R_WAVE0");
        assert_eq!(RULE_NAMES[R_SHORE_NOISE], "R_SHORE_NOISE");
        let p = wgsl_prelude();
        for (i, n) in RULE_NAMES.iter().enumerate() {
            assert!(p.contains(&format!("const {n}: u32 = {i}u;")));
        }
        // every rule the kernel names exists in the table
        for tok in KERNEL.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if tok.starts_with("R_") && tok.len() > 2 {
                assert!(RULE_NAMES.contains(&tok), "kernel uses unknown rule {tok}");
            }
        }
        // and every table rule is used by the kernel (no dead rule can drift)
        for n in RULE_NAMES {
            let used = KERNEL.contains(n)
                || (n.starts_with("R_WAVE") || n.starts_with("R_WT")) && KERNEL.contains("R_WAVE0");
            assert!(used, "rule {n} unused by the kernel");
        }
        // octave wavelengths are powers of two that divide the lattice
        for k in 0..6 {
            let w = RULE_VALUES[R_WAVE0 + k];
            assert!(
                w >= 1.0 && (LATTICE_M as f32 / w).fract() == 0.0 && (w as u32).is_power_of_two()
            );
        }
    }

    #[test]
    fn noise_is_deterministic_zero_mean_and_periodic() {
        let mut sum = 0.0f64;
        let m = 4000;
        for i in 0..m {
            let p = [i as f32 * 7.31, i as f32 * 3.17 + 5.0, (i * i % 977) as f32];
            let a = vnoise(p, 32.0, 9);
            assert_eq!(a, vnoise(p, 32.0, 9));
            assert!((0.0..1.0).contains(&a));
            sum += f64::from(a);
            let shifted = [p[0] + 131_072.0, p[1], p[2]];
            assert!(
                (a - vnoise(shifted, 32.0, 9)).abs() < 1e-3,
                "lattice period"
            );
        }
        assert!(
            (sum / f64::from(m) - 0.5).abs() < 0.03,
            "mean {}",
            sum / f64::from(m)
        );
    }

    #[test]
    fn coarse_texels_turn_the_detail_off_and_fine_texels_turn_it_on() {
        let mut t = flat_tile([0.2, 0.5, 0.2], [0.1, 0.2, 0.5], 0.0, 1);
        let spread = |t: &ColourTile| {
            let c: Vec<f32> = (0..64)
                .map(|x| synth_texel(RULE_VALUES, t, 64, x, 20)[1])
                .collect();
            c.iter().copied().fold(0.0f32, f32::max) - c.iter().copied().fold(1.0f32, f32::min)
        };
        t.texel_m = 5000.0;
        assert!(
            spread(&t) < 1e-6,
            "all octaves are faded out at 5 km texels"
        );
        t.texel_m = 0.25;
        assert!(spread(&t) > 0.003, "detail visible at sub-metre texels");
    }

    #[test]
    fn mean_colour_stays_near_the_vertex_colour_and_the_shore_splat_follows_the_field() {
        let land = [0.30, 0.45, 0.20];
        let t = flat_tile(land, [0.05, 0.2, 0.5], 0.0, 3);
        let mut mean = [0.0f64; 3];
        for y in 0..64 {
            for x in 0..64 {
                let c = synth_texel(RULE_VALUES, &t, 64, x, y);
                for k in 0..3 {
                    mean[k] += f64::from(c[k]) / 4096.0;
                }
            }
        }
        for k in 0..3 {
            assert!(
                (mean[k] - f64::from(land[k])).abs() < 0.03,
                "{k}: {}",
                mean[k]
            );
        }
        let wet = flat_tile(land, [0.05, 0.2, 0.5], 1.0, 3);
        let c = synth_texel(RULE_VALUES, &wet, 64, 10, 10);
        assert!(
            c[2] > c[1] && c[2] > 0.4,
            "deep water shows the water colour: {c:?}"
        );
        let dry = synth_texel(RULE_VALUES, &t, 64, 10, 10);
        assert!(dry[1] > dry[2], "dry land stays green: {dry:?}");
    }

    #[test]
    fn packing_rounds_to_nearest() {
        assert_eq!(pack_rgba8([0.0, 1.0, 0.5, 1.0]), [0, 255, 128, 255]);
    }

    #[test]
    fn a_batch_packs_descriptors_vertices_and_checks_its_shape() {
        let t = flat_tile([0.3; 3], [0.1; 3], 0.0, 1);
        let b = ColourBatch::new(&[t.clone(), t.clone()], RULE_VALUES).unwrap();
        assert_eq!(b.tiles(), 2);
        assert_eq!(b.inputs()[0].len(), 2 * 8 * 4);
        assert_eq!(b.inputs()[1].len(), RULE_VALUES.len() * 4);
        assert_eq!(b.output_bytes(), 2 * 4096 * 4);
        assert!(ColourBatch::new(&[], RULE_VALUES).is_err());
        let mut u = t.clone();
        u.n = 3;
        assert!(ColourBatch::new(&[t, u], RULE_VALUES).is_err());
    }
}
