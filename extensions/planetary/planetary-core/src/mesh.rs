//! Patch mesh builder: per-patch f64 origin, f32 offsets, shared grid + skirt topology.
//!
//! Every vertex position is the single planet-space function `surface_point(vertex_dir(..))`, so
//! shared borders agree bit-for-bit in f64. Border normals use a stencil that depends only on the
//! unit direction and the level, so they agree across cube faces as well. Skirts hang below the
//! border by `SKIRT_MARGIN * eps(L - 1)` (valid because of the 2:1 balance).

use core::f64::consts::FRAC_PI_2;

use engine_sdk::{DVec3, VertexPosNormalUv};

use crate::face::Edge;
use crate::lod::LodModel;
use crate::mapping::{patch_center_dir, vertex_dir};
use crate::patch_id::PatchId;
use crate::terrain::{PlanetTerrain, TerrainSample, mask_at};

/// Skirt depth as a multiple of the coarser neighbor's geometric error.
pub const SKIRT_MARGIN: f64 = 1.5;

/// A built patch: f64 origin plus f32 offsets relative to it.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchMesh {
    pub id: PatchId,
    pub origin: DVec3,
    pub vertices: Vec<VertexPosNormalUv>,
    pub indices: Vec<u32>,
    pub bound_radius: f32,
    pub skirt_depth: f64,
    /// Min/max of the grid sample heights (skirts excluded). For a dataset terrain this is the
    /// widened bound of the patch and all its descendants (`DatasetArm::cell_range`), not a
    /// measurement.
    pub height_min: f64,
    pub height_max: f64,
}

/// `(n + 1)^2` grid vertices plus `4 * (n + 1)` skirt vertices.
#[must_use]
pub fn vertex_count(n: u32) -> usize {
    let w = (n as usize) + 1;
    w * w + 4 * w
}

/// `6 * n * n` grid indices plus `4 * 6 * n` skirt indices.
#[must_use]
pub fn index_count(n: u32) -> usize {
    let n = n as usize;
    6 * n * n + 4 * 6 * n
}

/// Index topology shared by every patch: grid triangles first, then skirts in `Edge::ALL` order.
#[must_use]
pub fn grid_indices(n: u32) -> Vec<u32> {
    let w = n + 1;
    let grid = |i: u32, j: u32| j * w + i;
    let skirt = |e: Edge, t: u32| w * w + (e as u32) * w + t;
    let mut out = Vec::with_capacity(index_count(n));
    for j in 0..n {
        for i in 0..n {
            let (v00, v10, v11, v01) = (
                grid(i, j),
                grid(i + 1, j),
                grid(i + 1, j + 1),
                grid(i, j + 1),
            );
            out.extend_from_slice(&[v00, v10, v11, v00, v11, v01]);
        }
    }
    for e in Edge::ALL {
        // `t` increasing runs counter-clockwise (seen from outside) on NegV and PosU.
        let ccw = matches!(e, Edge::NegV | Edge::PosU);
        for t in 0..n {
            let (i0, j0) = e.vertex(n, t);
            let (i1, j1) = e.vertex(n, t + 1);
            let (b0, b1) = (grid(i0, j0), grid(i1, j1));
            let (s0, s1) = (skirt(e, t), skirt(e, t + 1));
            if ccw {
                out.extend_from_slice(&[b0, s0, s1, b0, s1, b1]);
            } else {
                out.extend_from_slice(&[b0, s1, s0, b0, b1, s1]);
            }
        }
    }
    out
}

// BORDER-CRITICAL BEGIN
/// Skirt depth of a level-`level` patch: `SKIRT_MARGIN * eps(level - 1)`.
#[must_use]
pub fn skirt_depth(model: &LodModel, level: u8) -> f64 {
    SKIRT_MARGIN * model.geometric_error(level.saturating_sub(1))
}

/// Planet-space position of grid vertex `(i, j)` of patch `id`.
#[must_use]
pub fn vertex_position_f64(terrain: &PlanetTerrain, id: PatchId, i: u32, j: u32) -> DVec3 {
    let n = terrain.cells_per_edge();
    let d = vertex_dir(id, n, i, j);
    terrain.surface_point_lv(d, id.level(), FRAC_PI_2 / f64::from(n))
}

/// The `n + 1` border positions of `edge` in `Edge::vertex` order.
#[must_use]
pub fn border_positions_f64(terrain: &PlanetTerrain, id: PatchId, edge: Edge) -> Vec<DVec3> {
    let n = terrain.cells_per_edge();
    (0..=n)
        .map(|t| {
            let (i, j) = edge.vertex(n, t);
            vertex_position_f64(terrain, id, i, j)
        })
        .collect()
}

pub(crate) fn vnormalize(x: f64, y: f64, z: f64) -> DVec3 {
    let len = (x * x + y * y + z * z).sqrt();
    if len > 0.0 {
        DVec3::new(x / len, y / len, z / len)
    } else {
        DVec3::new(0.0, 0.0, 1.0)
    }
}

pub(crate) fn vcross(a: DVec3, b: DVec3) -> DVec3 {
    DVec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

pub(crate) fn vsub(a: DVec3, b: DVec3) -> DVec3 {
    DVec3::new(a.x - b.x, a.y - b.y, a.z - b.z)
}

fn tap(terrain: &PlanetTerrain, d: DVec3, t: DVec3, s: f64, lv: (u8, f64)) -> DVec3 {
    let q = vnormalize(d.x + s * t.x, d.y + s * t.y, d.z + s * t.z);
    terrain.surface_point_lv(q, lv.0, lv.1)
}

/// Face-independent unit normal at direction `d` for a patch of level `level`: a central
/// difference stencil whose tangent basis and step depend only on `d` and `level`.
#[must_use]
pub fn border_normal_f64(terrain: &PlanetTerrain, level: u8, d: DVec3) -> DVec3 {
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
    let delta = FRAC_PI_2 / (f64::from(terrain.cells_per_edge()) * f64::from(1u32 << level));
    let lv = (level, FRAC_PI_2 / f64::from(terrain.cells_per_edge()));
    let a = vsub(
        tap(terrain, d, t1, delta, lv),
        tap(terrain, d, t1, -delta, lv),
    );
    let b = vsub(
        tap(terrain, d, t2, delta, lv),
        tap(terrain, d, t2, -delta, lv),
    );
    let c = vcross(a, b);
    let nrm = vnormalize(c.x, c.y, c.z);
    if nrm.x * d.x + nrm.y * d.y + nrm.z * d.z < 0.0 {
        DVec3::new(-nrm.x, -nrm.y, -nrm.z)
    } else {
        nrm
    }
}

/// Border normal with the stencil step supplied (generator v3): identical stencil to
/// [`border_normal_f64`] but `delta` is the true grid angle of the topology at this level.
#[must_use]
pub fn border_normal_step_f64(terrain: &PlanetTerrain, d: DVec3, delta: f64) -> DVec3 {
    // A dataset terrain reads its finest level here; the meshes use `border_normal_step_lv`.
    border_normal_step_lv(terrain, d, delta, (u8::MAX, 1.0))
}

/// [`border_normal_step_f64`] whose taps read the pyramid level of mesh level `lv.0` on a
/// topology with level-0 sample spacing `lv.1` (ignored by a procedural terrain).
#[must_use]
pub fn border_normal_step_lv(
    terrain: &PlanetTerrain,
    d: DVec3,
    delta: f64,
    lv: (u8, f64),
) -> DVec3 {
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
    let a = vsub(
        tap(terrain, d, t1, delta, lv),
        tap(terrain, d, t1, -delta, lv),
    );
    let b = vsub(
        tap(terrain, d, t2, delta, lv),
        tap(terrain, d, t2, -delta, lv),
    );
    let c = vcross(a, b);
    let nrm = vnormalize(c.x, c.y, c.z);
    if nrm.x * d.x + nrm.y * d.y + nrm.z * d.z < 0.0 {
        DVec3::new(-nrm.x, -nrm.y, -nrm.z)
    } else {
        nrm
    }
}

/// Version-gated border normal: [`border_normal_f64`] below generator v3, else the stencil with
/// step `sample_angle0 / 2^level` (`sample_angle0` of the topology, `Topology::sample_angle0`).
#[must_use]
pub fn border_normal_at(terrain: &PlanetTerrain, level: u8, d: DVec3, sample_angle0: f64) -> DVec3 {
    if terrain.params().generator_version < 3 {
        border_normal_f64(terrain, level, d)
    } else {
        border_normal_step_lv(
            terrain,
            d,
            sample_angle0 / f64::from(1u32 << level),
            (level, sample_angle0),
        )
    }
}
// BORDER-CRITICAL END

/// Per-vertex colours of a dataset mesh with a colour layer: one per direction in `dirs` (the grid
/// vertices), then one per entry of `skirt_of`, an index into `dirs` (skirt vertices share the
/// colour of the grid vertex they hang from). Empty when the terrain has no colour.
pub(crate) fn mesh_colours(
    terrain: &PlanetTerrain,
    level: u8,
    sample_angle0: f64,
    dirs: &[DVec3],
    skirt_of: &[usize],
) -> Vec<crate::heights::VertexColour> {
    if !terrain.has_colour() {
        return Vec::new();
    }
    let mut out: Vec<crate::heights::VertexColour> = dirs
        .iter()
        .filter_map(|d| terrain.vertex_colour_lv(*d, level, sample_angle0))
        .collect();
    if out.len() != dirs.len() {
        return Vec::new();
    }
    for &g in skirt_of {
        out.push(out[g]);
    }
    out
}

pub(crate) fn uv_of(terrain: &PlanetTerrain, s: TerrainSample) -> [f32; 2] {
    let p = terrain.params();
    let span = p.max_relief() - p.sea_level;
    // Generator v3 keeps the height below sea level (down to the shore ramp) so the colour column
    // crosses the water/land step where the true height crosses sea level.
    let (height, lo) = if p.generator_version >= 3 && !terrain.is_dataset() {
        (s.raw, -SHORE_RAMP_M / span.max(1.0))
    } else {
        (s.height, 0.0)
    };
    let h = if span > 0.0 {
        ((height - p.sea_level) / span).clamp(lo, 1.0)
    } else {
        0.0
    };
    [h as f32, s.mask.clamp(0.0, 1.0) as f32]
}

/// Slope below which a vertex is not rock (`slope = 1 - n . d`, quadratic in the inclination
/// angle). Calibrated on the measured v2 land slopes (p50 about 1.2e-5, p90 about 5e-5, p99 about
/// 1.1e-4 for levels 8..20, see ADR-0015); the plan's 0.05 (about 18 degrees) never occurs on this
/// terrain, so the ramp would have been inert.
pub const ROCK_SLOPE_LO: f64 = 1.0e-5;
/// Slope at and above which a vertex is fully rock.
pub const ROCK_SLOPE_HI: f64 = 1.0e-4;
/// Rows of the v2 palette (the ramp texel rows).
pub const RAMP_ROWS: f64 = 8.0;
/// Weights of the dry (`1 - mask`) and rock terms of the ramp value `q`.
pub const RAMP_DRY_W: f64 = 0.4;
/// See [`RAMP_DRY_W`].
pub const RAMP_ROCK_W: f64 = 0.6;

/// Surface attribute v2 ramp value `q = 0.4 * (1 - mask) + 0.6 * rock_t` in `[0, 1]`.
///
/// `normal` and `dir` are unit vectors; `slope = 1 - normal . dir` and
/// `rock_t = clamp((slope - ROCK_SLOPE_LO) / (ROCK_SLOPE_HI - ROCK_SLOPE_LO), 0, 1)`.
/// Only `+ - * /` (ADR-0008 exact-op).
#[must_use]
pub fn ramp_value(mask: f64, normal: DVec3, dir: DVec3) -> f64 {
    let slope = 1.0 - (normal.x * dir.x + normal.y * dir.y + normal.z * dir.z);
    let t = (slope - ROCK_SLOPE_LO) / (ROCK_SLOPE_HI - ROCK_SLOPE_LO);
    let rock_t = t.clamp(0.0, 1.0);
    let m = mask.clamp(0.0, 1.0);
    RAMP_DRY_W * (1.0 - m) + RAMP_ROCK_W * rock_t
}

/// Airless palette column of normalised height 0 and its span (`uv_v2` and its inverse in `v1_uv`).
const AIRLESS_COL0: f64 = 0.04;
const AIRLESS_COL_SPAN: f64 = 0.92;
/// Albedo variation: the seeded mask shifts the column by up to half of this (maria versus highlands).
const AIRLESS_MARIA: f64 = 0.5;

/// Desert palette column: the plains (height 0) sit mid-column, the column rises or falls by one
/// unit per `DESERT_H_SPAN_M` of height (scaled with the planet radius, so a basin floor reads as
/// dark basalt and a rim or mountain as bright tan), shifted by the seeded mask. The normalised
/// height range is tens of kilometres wide (it covers the crater depth bound), so the airless
/// column over normalised height would leave basins at the plains' colour.
///
/// The gain is gentle on purpose: a colour that follows height steeply aliases on coarse cells
/// (hexagon tone patches). Basins darken through their own smooth field (`DESERT_BASIN_K`), which
/// every level resolves.
const DESERT_H_SPAN_M: f64 = 22_000.0;
const DESERT_MASK: f64 = 0.3;
const DESERT_BASIN_K: f64 = 0.35;
/// Largest column shift a crater rim or floor causes through height (rims were saturated bright
/// tan before), and the shift of the per-crater tint at +-1.
const DESERT_H_SAT: f64 = 0.07;
const DESERT_TONE_K: f64 = 0.05;

/// Desert column parameter `t` of a height in metres and a mask value, and its inverse.
fn desert_basin(terrain: &PlanetTerrain, dir: DVec3) -> f64 {
    let p = terrain.params();
    // The per-crater tint (dust mantle) rides on the same smooth, resolution-independent term.
    DESERT_BASIN_K * crate::basins::basin_height(terrain.seeds().basins, p.radius, dir)
        / crate::basins::basin_depth_max_m(p.radius)
        + DESERT_TONE_K * terrain.desert_craters(dir).1
}

/// Height term of the desert column: linear for small heights, saturating at `+-DESERT_H_SAT`, so a
/// crater rim or floor tints only mildly and the relief shading carries the shape.
fn desert_h_term(h_m: f64, radius: f64) -> f64 {
    let s = h_m / (DESERT_H_SPAN_M * radius / 6_371_000.0);
    DESERT_H_SAT * s / (DESERT_H_SAT + s.abs())
}

fn desert_t(h_m: f64, mask: f64, basin: f64, radius: f64) -> f64 {
    (0.5 + desert_h_term(h_m, radius) + DESERT_MASK * (mask.clamp(0.0, 1.0) - 0.5) + basin)
        .clamp(0.0, 1.0)
}

fn desert_height_norm(col: f64, mask: f64, basin: f64, p: &crate::terrain::TerrainParams) -> f64 {
    let t = (col - AIRLESS_COL0) / AIRLESS_COL_SPAN;
    let g = (t - 0.5 - DESERT_MASK * (mask - 0.5) - basin)
        .clamp(-0.99 * DESERT_H_SAT, 0.99 * DESERT_H_SAT);
    let h_m =
        g * DESERT_H_SAT / (DESERT_H_SAT - g.abs()) * (DESERT_H_SPAN_M * p.radius / 6_371_000.0);
    ((h_m - p.sea_level) / (p.max_relief() - p.sea_level)).clamp(0.0, 1.0)
}

/// Ice palette column: a base near the white-blue end of the ramp, a smooth brown-red stain along
/// the ridge lines (`lineae_stain`, resolved by every level), seeded mask mottling and a very
/// gentle height term. Like the desert column it never follows height steeply.
const ICE_BASE: f64 = 0.18;
const ICE_STAIN_K: f64 = 0.62;
/// Per-crater albedo shift (fresh pits brighter or older ones greyer) in palette columns.
const ICE_TONE_K: f64 = 0.14;
const ICE_MASK: f64 = 0.16;
const ICE_H_SPAN_M: f64 = 40_000.0;

fn ice_stain(terrain: &PlanetTerrain, dir: DVec3) -> f64 {
    ICE_STAIN_K * crate::lineae::lineae_stain(terrain.seeds().lineae, dir)
        + ICE_TONE_K * terrain.ice_craters(dir).1
}

fn ice_t(h_m: f64, mask: f64, stain: f64, radius: f64) -> f64 {
    let span = ICE_H_SPAN_M * radius / 6_371_000.0;
    (ICE_BASE + h_m / span + ICE_MASK * (mask.clamp(0.0, 1.0) - 0.5) + stain).clamp(0.0, 1.0)
}

fn ice_height_norm(col: f64, mask: f64, stain: f64, p: &crate::terrain::TerrainParams) -> f64 {
    let span = ICE_H_SPAN_M * p.radius / 6_371_000.0;
    let t = (col - AIRLESS_COL0) / AIRLESS_COL_SPAN;
    let h_m = (t - ICE_BASE - ICE_MASK * (mask - 0.5) - stain) * span;
    ((h_m - p.sea_level) / (p.max_relief() - p.sea_level)).clamp(0.0, 1.0)
}

/// Slope below which a generator-v3 vertex is not rock. Calibrated on the plan 11-03 land slopes
/// (cube L8 p50 2.06 deg: `1 - cos` = 6.5e-4; p90 14 deg: 0.030; p99 27 deg: 0.11): LO sits
/// below the hills/plains boundary, HI near the mountain slope.
pub const ROCK_SLOPE_LO_V3: f64 = 0.01;
/// Slope at and above which a generator-v3 vertex is fully rock.
pub const ROCK_SLOPE_HI_V3: f64 = 0.10;

/// Generator v3 counterpart of [`ramp_value`] with [`ROCK_SLOPE_LO_V3`] / [`ROCK_SLOPE_HI_V3`].
/// Only `+ - * /` (ADR-0008 exact-op).
#[must_use]
pub fn ramp_value_v3(mask: f64, normal: DVec3, dir: DVec3) -> f64 {
    let slope = 1.0 - (normal.x * dir.x + normal.y * dir.y + normal.z * dir.z);
    let t = (slope - ROCK_SLOPE_LO_V3) / (ROCK_SLOPE_HI_V3 - ROCK_SLOPE_LO_V3);
    let rock_t = t.clamp(0.0, 1.0);
    let m = mask.clamp(0.0, 1.0);
    RAMP_DRY_W * (1.0 - m) + RAMP_ROCK_W * rock_t
}

/// Texel-centre row coordinate of ramp value `q`: `(0.5 + 7 q) / 8`.
#[must_use]
pub fn ramp_row(q: f64) -> f64 {
    (0.5 + 7.0 * q) / RAMP_ROWS
}

/// Surface attribute v2: keeps `uv.x` (normalised height) and replaces `uv.y` (the mask in v1)
/// by the dry-to-rock ramp row. `uv` is the v1 attribute of the vertex.
#[must_use]
pub(crate) fn uv_v2(uv: [f32; 2], normal: DVec3, dir: DVec3, terrain: &PlanetTerrain) -> [f32; 2] {
    let p = terrain.params();
    if terrain.is_dataset() {
        return uv_dataset(uv, normal, dir, p);
    }
    let mask = f64::from(uv[1]);
    if p.surface == crate::terrain::Surface::Desert {
        let h_m = f64::from(uv[0]) * (p.max_relief() - p.sea_level) + p.sea_level;
        let col = AIRLESS_COL0
            + AIRLESS_COL_SPAN * desert_t(h_m, mask, desert_basin(terrain, dir), p.radius);
        return [col as f32, ramp_row(0.5) as f32];
    }
    if p.surface == crate::terrain::Surface::Ice {
        let h_m = f64::from(uv[0]) * (p.max_relief() - p.sea_level) + p.sea_level;
        let col =
            AIRLESS_COL0 + AIRLESS_COL_SPAN * ice_t(h_m, mask, ice_stain(terrain, dir), p.radius);
        return [col as f32, ramp_row(0.5) as f32];
    }
    if p.surface == crate::terrain::Surface::Airless {
        // Rocky airless: palette column is the normalised height (low ground dark, rims and
        // highlands bright) shifted by the seeded mask (maria versus highland albedo); every
        // quantity is continuous, so no terraces at palette row boundaries.
        let maria = AIRLESS_MARIA * terrain.airless_maria_k();
        let t = (f64::from(uv[0]) + maria * (mask.clamp(0.0, 1.0) - 0.5)).clamp(0.0, 1.0);
        let col = AIRLESS_COL0 + AIRLESS_COL_SPAN * t;
        return [col as f32, ramp_row(0.5) as f32];
    }
    if p.generator_version >= 3 {
        // Coasts: the height clamp at sea level makes the first land vertices look steep; rock
        // fades in with altitude (slope scaled by `min(1, h / COAST_ROCK_FADE_M)`, exact for the
        // `slope = 1 - n . d` of `ramp_value_v3` since `n' = (1 - k) d + k n`).
        let h = f64::from(uv[0]) * (p.max_relief() - p.sea_level);
        let k = (h / COAST_ROCK_FADE_M).clamp(0.0, 1.0);
        let n = DVec3::new(
            dir.x * (1.0 - k) + normal.x * k,
            dir.y * (1.0 - k) + normal.y * k,
            dir.z * (1.0 - k) + normal.z * k,
        );
        let q = ramp_value_v3(climate_moisture(mask, dir), n, dir);
        return [
            climate_column_shore(f64::from(uv[0]), p, dir) as f32,
            ramp_row(q) as f32,
        ];
    }
    let q = ramp_value(mask, normal, dir);
    [uv[0], ramp_row(q) as f32]
}

/// Surface attribute of a dataset planet. `uv` is the v1 attribute: `uv.x` the normalised height,
/// `uv.y` the water depth tint (0 on land). Water takes the first palette column and the ramp row
/// carries the depth tint (the earth palette maps the rows to a shallow-to-deep ocean ramp); land
/// uses the v3 climate column and slope ramp with a latitude-only moisture (no land-cover data
/// yet, so the moisture is that of a mid-valued mask).
fn uv_dataset(
    uv: [f32; 2],
    normal: DVec3,
    dir: DVec3,
    p: &crate::terrain::TerrainParams,
) -> [f32; 2] {
    let h = f64::from(uv[0]) * (p.max_relief() - p.sea_level);
    if h <= 0.5 {
        let q = f64::from(uv[1]).clamp(0.0, 1.0);
        return [WATER_X as f32, ramp_row(q) as f32];
    }
    let k = (h / COAST_ROCK_FADE_M).clamp(0.0, 1.0);
    let n = DVec3::new(
        dir.x * (1.0 - k) + normal.x * k,
        dir.y * (1.0 - k) + normal.y * k,
        dir.z * (1.0 - k) + normal.z * k,
    );
    let q = ramp_value_v3(earth_moisture(dir), n, dir);
    [
        climate_column(f64::from(uv[0]), p, dir) as f32,
        ramp_row(q) as f32,
    ]
}

/// Moisture proxy of a dataset planet in `[0, 1]` from latitude alone (no land-cover data in the
/// first slice): wet at the equator, dry in the subtropical belt (about 13 to 38 degrees, centred
/// on 25), moderately green elsewhere. `+ - *` only.
#[must_use]
pub fn earth_moisture(dir: DVec3) -> f64 {
    let s = polar_sin(dir).abs();
    let belt = (1.0 - (s - EARTH_BELT_C).abs() / EARTH_BELT_W).clamp(0.0, 1.0);
    let wet = (1.0 - s / EARTH_WET_S).clamp(0.0, 1.0);
    (EARTH_BASE - EARTH_BELT_K * belt + EARTH_WET_K * wet).clamp(0.0, 1.0)
}

/// Constants of [`earth_moisture`] (shared with the GPU surface kernel through
/// `gpu_cell::wgsl_prelude`): belt centre and half width in `sin(lat)`, the equatorial wet
/// band, the base moisture and the belt and wet weights.
pub const EARTH_BELT_C: f64 = 0.42;
/// See [`EARTH_BELT_C`].
pub const EARTH_BELT_W: f64 = 0.20;
/// See [`EARTH_BELT_C`].
pub const EARTH_WET_S: f64 = 0.17;
/// See [`EARTH_BELT_C`].
pub const EARTH_BASE: f64 = 0.62;
/// See [`EARTH_BELT_C`].
pub const EARTH_BELT_K: f64 = 0.62;
/// See [`EARTH_BELT_C`].
pub const EARTH_WET_K: f64 = 0.30;

/// Height (m) above sea level over which the slope-driven rock fades in at the coast.
pub const COAST_ROCK_FADE_M: f64 = 80.0;

/// Polar axis of the climate model (the engine's Y axis).
fn polar_sin(dir: DVec3) -> f64 {
    dir.y
}

/// Moisture proxy of generator v3 in `[0, 1]`: the mask (the continental dryness field) lowered in
/// the subtropical belts (about 15 to 40 degrees) and raised slightly at the equator, so deserts
/// sit where they do on Earth. `+ - *` only.
#[must_use]
pub fn climate_moisture(mask: f64, dir: DVec3) -> f64 {
    let s = polar_sin(dir).abs();
    // Subtropical dry belt centred at sin(lat) = 0.47 (28 degrees), half-width 0.25.
    let belt = (1.0 - (s - CLIM_BELT_C).abs() / CLIM_BELT_W).clamp(0.0, 1.0);
    // Equatorial wet bonus within sin(lat) < 0.2.
    let wet = (1.0 - s / CLIM_WET_S).clamp(0.0, 1.0);
    (CLIM_BASE + CLIM_MASK_K * (mask - 0.5) - CLIM_BELT_K * belt + CLIM_WET_K * wet).clamp(0.0, 1.0)
}

/// Constants of [`climate_moisture`] (shared with the GPU surface kernel).
pub const CLIM_BELT_C: f64 = 0.47;
/// See [`CLIM_BELT_C`].
pub const CLIM_BELT_W: f64 = 0.25;
/// See [`CLIM_BELT_C`].
pub const CLIM_WET_S: f64 = 0.2;
/// See [`CLIM_BELT_C`].
pub const CLIM_BASE: f64 = 0.58;
/// See [`CLIM_BELT_C`].
pub const CLIM_MASK_K: f64 = 2.2;
/// See [`CLIM_BELT_C`].
pub const CLIM_BELT_K: f64 = 0.3;
/// See [`CLIM_BELT_C`].
pub const CLIM_WET_K: f64 = 0.12;

/// Metres added to the altitude per unit of `sin(lat)^6`: effective altitude
/// `h + COLD_M sin^6(lat)`, so the snow line falls from about 5 km at the equator to sea level
/// near the poles (tundra at about 66 degrees, ice above 75).
pub const COLD_M: f64 = 6000.0;
/// Effective altitude spanned by the palette columns (m).
pub const CLIMATE_SPAN_M: f64 = 8000.0;
/// First land column position: water is column 0, land starts at `LAND_X0` so the shoreline blends
/// over a short distance.
pub const LAND_X0: f64 = 0.03;
/// Texel centres of the first and last palette columns. The palette sampler repeats, so a
/// coordinate on the texture edge would blend column 0 with column 63 (water with snow, the
/// near-white flats of 11-06F); water and the highest land are kept half a texel inside.
pub const WATER_X: f64 = 0.5 / 64.0;
pub const LAND_X1: f64 = 63.5 / 64.0;

/// Half width (m) of the height band over which the procedural v3 colour column ramps from water to
/// land, centred on sea level.
pub const SHORE_RAMP_M: f64 = 0.2;

fn land_column(h: f64, dir: DVec3) -> f64 {
    let s2 = polar_sin(dir) * polar_sin(dir);
    let s6 = s2 * s2 * s2;
    let e = h + COLD_M * s6;
    (LAND_X0 + (1.0 - LAND_X0) * e / CLIMATE_SPAN_M).min(LAND_X1)
}

/// [`climate_column`] for the procedural v3 surface: `uv_x` may be negative (the unclamped height
/// near the shore) and the column ramps linearly in height from `WATER_X` at `-SHORE_RAMP_M` to
/// the land column at `+SHORE_RAMP_M`, so the interpolated shoreline follows the true contour.
#[must_use]
pub fn climate_column_shore(uv_x: f64, p: &crate::terrain::TerrainParams, dir: DVec3) -> f64 {
    let h = uv_x * (p.max_relief() - p.sea_level);
    if h <= -SHORE_RAMP_M {
        return WATER_X;
    }
    if h < SHORE_RAMP_M {
        let t = (h + SHORE_RAMP_M) / (2.0 * SHORE_RAMP_M);
        return WATER_X + (land_column(SHORE_RAMP_M, dir) - WATER_X) * t;
    }
    land_column(h, dir)
}

/// Inverse of [`climate_column_shore`] (normalised height `uv.x`, negative inside the ramp).
fn climate_height_norm_shore(x: f64, p: &crate::terrain::TerrainParams, dir: DVec3) -> f64 {
    let span = p.max_relief() - p.sea_level;
    let end = land_column(SHORE_RAMP_M, dir);
    if x <= WATER_X + 1e-9 {
        return -SHORE_RAMP_M / span;
    }
    if x < end {
        let t = (x - WATER_X) / (end - WATER_X);
        return (-SHORE_RAMP_M + 2.0 * SHORE_RAMP_M * t) / span;
    }
    let s2 = polar_sin(dir) * polar_sin(dir);
    let s6 = s2 * s2 * s2;
    let e = (x - LAND_X0) / (1.0 - LAND_X0) * CLIMATE_SPAN_M;
    ((e - COLD_M * s6).max(SHORE_RAMP_M) / span).clamp(0.0, 1.0)
}

/// Palette column coordinate of generator v3: `WATER_X` for water (height at or below sea level), else
/// `LAND_X0 + (1 - LAND_X0) (h + COLD_M sin^6 lat) / CLIMATE_SPAN_M` clamped to 1. `uv_x` is the
/// normalised height `(h - sea) / (max_relief - sea)` of the v1 attribute.
#[must_use]
pub fn climate_column(uv_x: f64, p: &crate::terrain::TerrainParams, dir: DVec3) -> f64 {
    let h = uv_x * (p.max_relief() - p.sea_level);
    if h <= 0.5 {
        return WATER_X;
    }
    let s2 = polar_sin(dir) * polar_sin(dir);
    let s6 = s2 * s2 * s2;
    let e = h + COLD_M * s6;
    (LAND_X0 + (1.0 - LAND_X0) * e / CLIMATE_SPAN_M).min(LAND_X1)
}

/// Interior grid normal at row-major index `k` of a `(n + 1)^2` grid with row length `w`, from the
/// positions `step` cells away (`step = 1` is the builder's own stencil).
pub(crate) fn stencil_normal(pos: &[DVec3], w: usize, k: usize, step: usize) -> DVec3 {
    let a = vsub(pos[k + step], pos[k - step]);
    let b = vsub(pos[k + step * w], pos[k - step * w]);
    let c = vcross(a, b);
    vnormalize(c.x, c.y, c.z)
}

/// Applies [`uv_v2`] to every vertex of a builder when the generator is v2 or newer.
pub(crate) fn apply_surface_v2(
    terrain: &PlanetTerrain,
    uvs: &mut [[f32; 2]],
    normals: &[DVec3],
    dirs: &[DVec3],
) {
    if terrain.params().generator_version < 2 {
        return;
    }
    for ((uv, n), d) in uvs.iter_mut().zip(normals).zip(dirs) {
        *uv = uv_v2(*uv, *n, *d, terrain);
    }
}

/// Attribute of a vertex that exists in no built mesh (morph parent samples): v1 attribute, or for
/// generator v2 the ramp from the face-independent stencil normal of a level-`level` patch.
pub(crate) fn uv_sampled(
    terrain: &PlanetTerrain,
    s: TerrainSample,
    level: u8,
    dir: DVec3,
    angle0: f64,
) -> [f32; 2] {
    uv_at_level_from(terrain, uv_of(terrain, s), false, level, dir, angle0)
}

/// Inverse of [`climate_column`]: the normalised height `uv.x` of generator v1 that a built
/// generator-v3 attribute `x` came from (0 for water; heights above the palette span, where the
/// column saturates, map to a lower height with the same column).
fn climate_height_norm(x: f64, p: &crate::terrain::TerrainParams, dir: DVec3) -> f64 {
    if x <= WATER_X + 1e-9 {
        return 0.0;
    }
    let s2 = polar_sin(dir) * polar_sin(dir);
    let s6 = s2 * s2 * s2;
    let e = (x - LAND_X0) / (1.0 - LAND_X0) * CLIMATE_SPAN_M;
    ((e - COLD_M * s6).max(0.5 + 1e-6) / (p.max_relief() - p.sea_level)).clamp(0.0, 1.0)
}

/// The v1 attribute (`uv.y` = mask, `uv.x` the normalised height) of the vertex at `dir`, given
/// `uv` whose `uv.x` is the normalised height (`built` false) or, for generator v3, the built
/// climate column of [`climate_column`] (`built` true). Needs only the 3-octave mask, not a full
/// terrain sample.
pub(crate) fn v1_uv(terrain: &PlanetTerrain, uv: [f32; 2], built: bool, dir: DVec3) -> [f32; 2] {
    let p = terrain.params();
    if terrain.is_dataset() {
        if !built {
            return uv;
        }
        let x = climate_height_norm(f64::from(uv[0]), p, dir);
        // Built water carries the depth tint in its ramp row `(0.5 + 7 q) / 8`.
        let y = if x <= 0.0 {
            ((f64::from(uv[1]) * RAMP_ROWS - 0.5) / 7.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        return [x as f32, y as f32];
    }
    let m = mask_at(terrain.seeds().mask, p, dir);
    let x = if built && p.surface == crate::terrain::Surface::Desert {
        desert_height_norm(f64::from(uv[0]), m, desert_basin(terrain, dir), p) as f32
    } else if built && p.surface == crate::terrain::Surface::Ice {
        ice_height_norm(f64::from(uv[0]), m, ice_stain(terrain, dir), p) as f32
    } else if built && p.surface == crate::terrain::Surface::Airless {
        // Inverse of the airless column in `uv_v2` (height plus the seeded albedo shift).
        ((f64::from(uv[0]) - AIRLESS_COL0) / AIRLESS_COL_SPAN - AIRLESS_MARIA * (m - 0.5))
            .clamp(0.0, 1.0) as f32
    } else if built && p.generator_version >= 3 {
        climate_height_norm_shore(f64::from(uv[0]), p, dir) as f32
    } else {
        uv[0]
    };
    [x, m.clamp(0.0, 1.0) as f32]
}

/// Re-expresses the built attribute `uv` of the vertex at `dir` at the slope of a level-`level`
/// patch (identity for generator v1). The v2 ramp depends on the mesh normal and therefore on the
/// level, so a morph target must carry the parent level's ramp, not the child's.
pub(crate) fn uv_at_level(
    terrain: &PlanetTerrain,
    uv: [f32; 2],
    level: u8,
    dir: DVec3,
    angle0: f64,
) -> [f32; 2] {
    uv_at_level_from(terrain, uv, true, level, dir, angle0)
}

fn uv_at_level_from(
    terrain: &PlanetTerrain,
    uv: [f32; 2],
    built: bool,
    level: u8,
    dir: DVec3,
    angle0: f64,
) -> [f32; 2] {
    if terrain.params().generator_version < 2 {
        return uv;
    }
    uv_v2(
        v1_uv(terrain, uv, built, dir),
        border_normal_at(terrain, level, dir, angle0),
        dir,
        terrain,
    )
}

/// Like [`uv_at_level`] with a given unit `normal` of the parent level.
pub(crate) fn uv_with_normal(
    terrain: &PlanetTerrain,
    uv: [f32; 2],
    normal: DVec3,
    dir: DVec3,
) -> [f32; 2] {
    uv_v2(v1_uv(terrain, uv, true, dir), normal, dir, terrain)
}

/// Builds the mesh of `id`; identical to `build_patch_cancellable` that is never cancelled.
#[must_use]
pub fn build_patch(terrain: &PlanetTerrain, model: &LodModel, id: PatchId) -> PatchMesh {
    build_patch_cancellable(terrain, model, id, &|| false).unwrap_or_else(|| PatchMesh {
        id,
        origin: DVec3::new(0.0, 0.0, 0.0),
        vertices: Vec::new(),
        indices: Vec::new(),
        bound_radius: 0.0,
        skirt_depth: 0.0,
        height_min: 0.0,
        height_max: 0.0,
    })
}

/// Like [`build_patch`], checking `cancelled` before each grid row and before normals/skirts.
pub fn build_patch_cancellable(
    terrain: &PlanetTerrain,
    model: &LodModel,
    id: PatchId,
    cancelled: &dyn Fn() -> bool,
) -> Option<PatchMesh> {
    build_patch_data(terrain, model, id, cancelled).map(|d| d.mesh)
}

/// A built patch plus the f64 grid data the morph targets are derived from (row-major
/// `(n + 1)^2`, same order as the first grid vertices of `mesh.vertices`).
pub(crate) struct PatchData {
    pub mesh: PatchMesh,
    pub dirs: Vec<DVec3>,
    pub pos: Vec<DVec3>,
    pub uvs: Vec<[f32; 2]>,
    /// The v1 attribute of every grid vertex before the v2 ramp was applied (`uvs` is the built
    /// attribute): the input of the surface rule, also run by the GPU cell kernel.
    pub v1: Vec<[f32; 2]>,
}

pub(crate) fn build_patch_data(
    terrain: &PlanetTerrain,
    model: &LodModel,
    id: PatchId,
    cancelled: &dyn Fn() -> bool,
) -> Option<PatchData> {
    let n = terrain.cells_per_edge();
    let w = n + 1;
    let wu = w as usize;
    let depth = skirt_depth(model, id.level());
    let angle0 = FRAC_PI_2 / f64::from(n);
    let origin = terrain.surface_point_lv(patch_center_dir(id), id.level(), angle0);

    let mut samples = terrain.patch_samples(id);
    let fill = samples.len() != wu * wu;

    let mut dirs: Vec<DVec3> = Vec::with_capacity(wu * wu);
    let mut pos: Vec<DVec3> = Vec::with_capacity(wu * wu);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(wu * wu);
    let mut height_min = f64::INFINITY;
    let mut height_max = f64::NEG_INFINITY;
    for j in 0..w {
        if cancelled() {
            return None;
        }
        for i in 0..w {
            let d = vertex_dir(id, n, i, j);
            let s = if fill {
                terrain.sample_lv(d, id.level(), angle0)
            } else {
                samples[(j * w + i) as usize]
            };
            if s.height < height_min {
                height_min = s.height;
            }
            if s.height > height_max {
                height_max = s.height;
            }
            let r = terrain.params().radius + s.height;
            dirs.push(d);
            pos.push(DVec3::new(d.x * r, d.y * r, d.z * r));
            uvs.push(uv_of(terrain, s));
        }
    }
    samples.clear();
    if cancelled() {
        return None;
    }
    if let Some(arm) = terrain.dataset_arm() {
        // Dataset planet: the range carried with the mesh bounds the cell and all its descendants
        // (the selection has no global residual to add, see `LodModel::for_topology`).
        let mut inner: Vec<DVec3> = Vec::new();
        let mut border: Vec<DVec3> = Vec::new();
        for j in 0..w {
            for i in 0..w {
                let d = dirs[(j * w + i) as usize];
                if i == 0 || j == 0 || i == n || j == n {
                    border.push(d);
                } else if i % 2 == 0 && j % 2 == 0 {
                    inner.push(d);
                }
            }
        }
        (height_min, height_max) = arm.cell_range(
            &inner,
            &border,
            id.level(),
            angle0,
            (height_min, height_max),
        );
    }

    let at = |i: u32, j: u32| (j * w + i) as usize;
    let mut normals: Vec<DVec3> = Vec::with_capacity(wu * wu);
    for j in 0..w {
        for i in 0..w {
            let nrm = if i == 0 || j == 0 || i == n || j == n {
                border_normal_at(
                    terrain,
                    id.level(),
                    dirs[at(i, j)],
                    FRAC_PI_2 / f64::from(n),
                )
            } else {
                let a = vsub(pos[at(i + 1, j)], pos[at(i - 1, j)]);
                let b = vsub(pos[at(i, j + 1)], pos[at(i, j - 1)]);
                let c = vcross(a, b);
                vnormalize(c.x, c.y, c.z)
            };
            normals.push(nrm);
        }
        if cancelled() {
            return None;
        }
    }
    let v1 = uvs.clone();
    apply_surface_v2(terrain, &mut uvs, &normals, &dirs);

    let mut vertices = Vec::with_capacity(vertex_count(n));
    let mut max_len2 = 0.0f64;
    let mut push = |p: DVec3, nrm: DVec3, uv: [f32; 2]| {
        let o = vsub(p, origin);
        max_len2 = max_len2.max(o.x * o.x + o.y * o.y + o.z * o.z);
        vertices.push(VertexPosNormalUv {
            position: [o.x as f32, o.y as f32, o.z as f32],
            normal: [nrm.x as f32, nrm.y as f32, nrm.z as f32],
            uv,
        });
    };
    for k in 0..wu * wu {
        push(pos[k], normals[k], uvs[k]);
    }
    for e in Edge::ALL {
        for t in 0..w {
            let (i, j) = e.vertex(n, t);
            let k = at(i, j);
            let d = dirs[k];
            let p = DVec3::new(
                pos[k].x - d.x * depth,
                pos[k].y - d.y * depth,
                pos[k].z - d.z * depth,
            );
            push(p, normals[k], uvs[k]);
        }
    }
    let bound_radius = (max_len2.sqrt() * 1.0001) as f32;
    Some(PatchData {
        mesh: PatchMesh {
            id,
            origin,
            vertices,
            indices: grid_indices(n),
            bound_radius,
            skirt_depth: depth,
            height_min,
            height_max,
        },
        dirs,
        pos,
        uvs,
        v1,
    })
}
