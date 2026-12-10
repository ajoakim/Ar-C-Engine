// GPU-built cell attributes (Phase 34, ADR-0049): the surface attribute (uv) of every grid
// vertex and its geomorph target (position, uv, normal at the parent level). CPU twins: `uv_v2`
// (via `gpu_cell::uv_rule_cpu`) and `gpu_cell::morph_from_lattice`, which equals the CPU
// `cube_morph_targets`. The rule constants `RAMP_DRY_W`, `WATER_X`, ... are generated from the Rust
// consts of `mesh.rs` and prepended, so one table feeds both sides. No f64, no textures, no
// dynamic vector indexing, constant-bound loops only (WARP-safe).
//
// Everything geometric is relative to the cell origin: the target of a vertex lies on the ray
// `own + lambda * dir`, so the planet-scale `t` (about 6e6 m) of the CPU formulation, which loses
// half a metre in f32, never appears.
//
// One invocation per grid vertex (x), one tile per group y.
// Tile descriptor, 16 u32 words:
//   0 n  1 ox  2 oy  3 root (1: identity morph)  4 kind (0 dataset, 1 procedural v3)
//   5 own record base (vertices)  6 lattice base (vertices)  7 output base (vertices)
//   8 span (f32 bits: max relief - sea level)
// Own record, 12 f32: pos xyz, normal xyz, dir xyz, v1 xy, pad.
// Lattice record, 16 f32: pos xyz (cell-origin relative), v1 xy, dir xyz, uv-rule normal xyz,
//   blend normal xyz, pad 2.
// Output record, 12 u32: uv xy (f32), morph pos xyz (f32), morph uv xy (f32), morph normal as two
//   snorm16 words (x | y << 16, z), 3 zero words.

@group(0) @binding(0) var<storage, read> descs: array<u32>;
@group(0) @binding(1) var<storage, read> own: array<f32>;
@group(0) @binding(2) var<storage, read> lat: array<f32>;
@group(0) @binding(3) var<storage, read_write> outw: array<u32>;

const DW: u32 = 16u;
const OW: u32 = 12u;
const LW: u32 = 16u;
const UW: u32 = 12u;
const NEG: f32 = -1.0e30;

fn earth_moisture(d: vec3<f32>) -> f32 {
    let s = abs(d.y);
    let belt = clamp(1.0 - abs(s - EARTH_BELT_C) / EARTH_BELT_W, 0.0, 1.0);
    let wet = clamp(1.0 - s / EARTH_WET_S, 0.0, 1.0);
    return clamp(EARTH_BASE - EARTH_BELT_K * belt + EARTH_WET_K * wet, 0.0, 1.0);
}

fn climate_moisture(mask: f32, d: vec3<f32>) -> f32 {
    let s = abs(d.y);
    let belt = clamp(1.0 - abs(s - CLIM_BELT_C) / CLIM_BELT_W, 0.0, 1.0);
    let wet = clamp(1.0 - s / CLIM_WET_S, 0.0, 1.0);
    return clamp(CLIM_BASE + CLIM_MASK_K * (mask - 0.5) - CLIM_BELT_K * belt + CLIM_WET_K * wet, 0.0, 1.0);
}

fn ramp_v3(mask: f32, n: vec3<f32>, d: vec3<f32>) -> f32 {
    let slope = 1.0 - dot(n, d);
    let t = (slope - ROCK_SLOPE_LO_V3) / (ROCK_SLOPE_HI_V3 - ROCK_SLOPE_LO_V3);
    let rock = clamp(t, 0.0, 1.0);
    let m = clamp(mask, 0.0, 1.0);
    return RAMP_DRY_W * (1.0 - m) + RAMP_ROCK_W * rock;
}

fn ramp_row(q: f32) -> f32 {
    return (0.5 + 7.0 * q) / RAMP_ROWS;
}

fn land_column(h: f32, d: vec3<f32>) -> f32 {
    let s2 = d.y * d.y;
    let s6 = s2 * s2 * s2;
    let e = h + COLD_M * s6;
    return min(LAND_X0 + (1.0 - LAND_X0) * e / CLIMATE_SPAN_M, LAND_X1);
}

fn column_shore(h: f32, d: vec3<f32>) -> f32 {
    if (h <= -SHORE_RAMP_M) {
        return WATER_X;
    }
    if (h < SHORE_RAMP_M) {
        let t = (h + SHORE_RAMP_M) / (2.0 * SHORE_RAMP_M);
        return WATER_X + (land_column(SHORE_RAMP_M, d) - WATER_X) * t;
    }
    return land_column(h, d);
}

// The surface rule of `uv_v2` for generator v3 earth-like terrain (kind 1) and dataset planets
// (kind 0): the palette column from the height and the climate, the ramp row from the slope.
fn surface_uv(kind: u32, v1: vec2<f32>, n: vec3<f32>, d: vec3<f32>, span: f32) -> vec2<f32> {
    let h = v1.x * span;
    if (kind == 0u && h <= 0.5) {
        return vec2<f32>(WATER_X, ramp_row(clamp(v1.y, 0.0, 1.0)));
    }
    let k = clamp(h / COAST_ROCK_FADE_M, 0.0, 1.0);
    let nn = d * (1.0 - k) + n * k;
    if (kind == 0u) {
        return vec2<f32>(land_column(h, d), ramp_row(ramp_v3(earth_moisture(d), nn, d)));
    }
    return vec2<f32>(column_shore(h, d), ramp_row(ramp_v3(climate_moisture(v1.y, d), nn, d)));
}

fn own3(b: u32) -> vec3<f32> {
    return vec3<f32>(own[b], own[b + 1u], own[b + 2u]);
}

fn lat3(b: u32) -> vec3<f32> {
    return vec3<f32>(lat[b], lat[b + 1u], lat[b + 2u]);
}

struct Lv {
    pos: vec3<f32>,
    uv: vec2<f32>,
    nrm: vec3<f32>,
}

fn lattice_vertex(base: u32, qi: u32, qj: u32, m: u32, kind: u32, span: f32) -> Lv {
    let b = (base + qj * m + qi) * LW;
    let v1 = vec2<f32>(lat[b + 3u], lat[b + 4u]);
    let uv = surface_uv(kind, v1, lat3(b + 8u), lat3(b + 5u), span);
    return Lv(lat3(b), uv, lat3(b + 11u));
}

struct Hit {
    ok: bool,
    p: vec3<f32>,
    w: vec3<f32>,
    score: f32,
}

// Intersection of the ray `s + lambda d` with the plane of triangle (a, b, c), the weights and the
// smallest signed edge distance (metres, positive inside).
fn tri_hit(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, s: vec3<f32>, d: vec3<f32>) -> Hit {
    let u = b - a;
    let v = c - a;
    let nv = cross(u, v);
    let nlen = length(nv);
    if (!(nlen > 0.0)) {
        return Hit(false, s, vec3<f32>(0.0), NEG);
    }
    let nh = nv / nlen;
    let dn = dot(d, nh);
    if (abs(dn) <= 1.0e-9) {
        return Hit(false, s, vec3<f32>(0.0), NEG);
    }
    let lambda = dot(a - s, nh) / dn;
    let p = s + d * lambda;
    let r = p - a;
    let alpha = dot(cross(r, v), nh) / nlen;
    let beta = dot(cross(u, r), nh) / nlen;
    let w = vec3<f32>(1.0 - alpha - beta, alpha, beta);
    let e0 = length(c - b);
    let e1 = length(c - a);
    let e2 = length(u);
    let d0 = select(0.0, w.x * nlen / e0, e0 > 0.0);
    let d1 = select(0.0, w.y * nlen / e1, e1 > 0.0);
    let d2 = select(0.0, w.z * nlen / e2, e2 > 0.0);
    return Hit(true, p, w, min(d0, min(d1, d2)));
}

fn unit_or(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let l = length(v);
    if (l > 0.0 && l < 1.0e30) {
        return v / l;
    }
    return fallback;
}

fn q16(x: f32) -> i32 {
    return i32(round(clamp(x, -1.0, 1.0) * 32767.0));
}

@compute @workgroup_size(64)
fn cell_main(@builtin(global_invocation_id) g: vec3<u32>) {
    let tile = g.y;
    let db = tile * DW;
    let n = descs[db];
    let w = n + 1u;
    if (g.x >= w * w) {
        return;
    }
    let ox = descs[db + 1u];
    let oy = descs[db + 2u];
    let root = descs[db + 3u];
    let kind = descs[db + 4u];
    let span = bitcast<f32>(descs[db + 8u]);
    let ob = (descs[db + 5u] + g.x) * OW;
    let s = own3(ob);
    let own_n = own3(ob + 3u);
    let d = own3(ob + 6u);
    let v1 = vec2<f32>(own[ob + 9u], own[ob + 10u]);
    let own_uv = surface_uv(kind, v1, own_n, d, span);

    var tp = s;
    var tuv = own_uv;
    var tn = own_n;
    if (root == 0u) {
        let i = g.x % w;
        let j = g.x / w;
        let ni = ox * n + i;
        let nj = oy * n + j;
        let half = n / 2u;
        let m = half + 1u;
        let qi = ni / 2u - ox * half;
        let qj = nj / 2u - oy * half;
        let lb = descs[db + 6u];
        let pi = ni & 1u;
        let pj = nj & 1u;
        if (pi == 0u && pj == 0u) {
            let a = lattice_vertex(lb, qi, qj, m, kind, span);
            tp = a.pos;
            tuv = a.uv;
            tn = unit_or(a.nrm, own_n);
        } else if (pi == 1u && pj == 1u) {
            let v00 = lattice_vertex(lb, qi, qj, m, kind, span);
            let v10 = lattice_vertex(lb, qi + 1u, qj, m, kind, span);
            let v11 = lattice_vertex(lb, qi + 1u, qj + 1u, m, kind, span);
            let v01 = lattice_vertex(lb, qi, qj + 1u, m, kind, span);
            let h1 = tri_hit(v00.pos, v10.pos, v11.pos, s, d);
            let h2 = tri_hit(v00.pos, v11.pos, v01.pos, s, d);
            if (h1.ok || h2.ok) {
                let first = h1.score >= h2.score;
                var h = h2;
                var tb = v11;
                var tc = v01;
                if (first) {
                    h = h1;
                    tb = v10;
                    tc = v11;
                }
                tp = h.p;
                tuv = v00.uv * h.w.x + tb.uv * h.w.y + tc.uv * h.w.z;
                tn = unit_or(v00.nrm * h.w.x + tb.nrm * h.w.y + tc.nrm * h.w.z, own_n);
            }
        } else {
            // On a parent lattice line: the chord between its two end vertices.
            let a = lattice_vertex(lb, qi, qj, m, kind, span);
            let bi = select(qi, qi + 1u, pi == 1u);
            let bj = select(qj + 1u, qj, pi == 1u);
            let b = lattice_vertex(lb, bi, bj, m, kind, span);
            let u = b.pos - a.pos;
            let ud = cross(u, d);
            let den = dot(ud, ud);
            if (den > 0.0) {
                let alpha = dot(cross(s - a.pos, d), ud) / den;
                tp = a.pos + u * alpha;
                tuv = a.uv + (b.uv - a.uv) * alpha;
                tn = unit_or(a.nrm + (b.nrm - a.nrm) * alpha, own_n);
            }
        }
    }
    let o = (descs[db + 7u] + g.x) * UW;
    outw[o] = bitcast<u32>(own_uv.x);
    outw[o + 1u] = bitcast<u32>(own_uv.y);
    outw[o + 2u] = bitcast<u32>(tp.x);
    outw[o + 3u] = bitcast<u32>(tp.y);
    outw[o + 4u] = bitcast<u32>(tp.z);
    outw[o + 5u] = bitcast<u32>(tuv.x);
    outw[o + 6u] = bitcast<u32>(tuv.y);
    outw[o + 7u] = (bitcast<u32>(q16(tn.x)) & 0xffffu) | (bitcast<u32>(q16(tn.y)) << 16u);
    outw[o + 8u] = bitcast<u32>(q16(tn.z)) & 0xffffu;
    outw[o + 9u] = 0u;
    outw[o + 10u] = 0u;
    outw[o + 11u] = 0u;
}
