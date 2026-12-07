// Colour-detail synthesis (Phase 31, ADR-0046). CPU twin: `gpu_colour.rs` (`synth_texel`), which
// is the truth; both evaluate the SAME rule table, the f32 array `rules`. The index constants
// `R_<NAME>` are generated from the Rust table and prepended to this source, so a rule cannot
// exist on one side only. No f64, no u64, no texture reads, no dynamic vector indexing, every
// loop has a constant bound (WARP-safe). The hash is integer (u32), so lattice values are
// bit-identical on both sides; only the float tail may differ (fused multiply-add, sqrt).
//
// One thread per texel of a T x T tile (tile = group y, texel = global x). Colour is sRGB-encoded
// in [0, 1] at the interfaces and mixed in gamma-2 light (c * c, sqrt), as ADR-0021 does.
//
// Tile descriptor, 8 u32 words:
//   0 n (cells per edge)  1 vertex offset in vec4 (3 per vertex)  2 seed  3 texel size (f32 bits)
//   4 layer  5 output offset in texels  6 T  7 unused
// Vertex, 3 x vec4<f32>:
//   0 land.rgb (sRGB 0..1), relief 0..1   1 water.rgb, shoreline field 0..1 (1 = water)
//   2 noise position xyz (m, world-fixed, unwrapped), slope 0..1

@group(0) @binding(0) var<storage, read> descs: array<u32>;
@group(0) @binding(1) var<storage, read> rules: array<f32>;
@group(0) @binding(2) var<storage, read> verts: array<vec4<f32>>;

const DW: u32 = 8u;
const LATTICE_M: f32 = 131072.0;

fn rule(i: u32) -> f32 {
    return rules[i];
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    return a + (b - a) * t;
}

fn lerp4(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    return a + (b - a) * t;
}

fn hash3(ix: u32, iy: u32, iz: u32, s: u32) -> f32 {
    var h = ((ix * 0x9E3779B1u) ^ (iy * 0x85EBCA77u)) ^ ((iz * 0xC2B2AE3Du) ^ s);
    h = h ^ (h >> 15u);
    h = h * 0x2C1B3C6Du;
    h = h ^ (h >> 12u);
    h = h * 0x297A2D39u;
    h = h ^ (h >> 15u);
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

// Periodic value noise in [0, 1): lattice cell `wave` metres wide, repeating every 2^17 m.
fn vnoise(p: vec3<f32>, wave: f32, seed: u32) -> f32 {
    let q = p / wave;
    let fl = floor(q);
    let f = q - fl;
    let u = f * f * (vec3<f32>(3.0) - 2.0 * f);
    let mask = u32(LATTICE_M / wave) - 1u;
    let x0 = bitcast<u32>(i32(fl.x)) & mask;
    let y0 = bitcast<u32>(i32(fl.y)) & mask;
    let z0 = bitcast<u32>(i32(fl.z)) & mask;
    let x1 = (x0 + 1u) & mask;
    let y1 = (y0 + 1u) & mask;
    let z1 = (z0 + 1u) & mask;
    let a = lerp(hash3(x0, y0, z0, seed), hash3(x1, y0, z0, seed), u.x);
    let b = lerp(hash3(x0, y1, z0, seed), hash3(x1, y1, z0, seed), u.x);
    let c = lerp(hash3(x0, y0, z1, seed), hash3(x1, y0, z1, seed), u.x);
    let d = lerp(hash3(x0, y1, z1, seed), hash3(x1, y1, z1, seed), u.x);
    return lerp(lerp(a, b, u.y), lerp(c, d, u.y), u.z);
}

// Octave k: x = zero-mean noise, y = its cross-fade by the texel footprint.
fn octave(k: u32, p: vec3<f32>, seed: u32, texel: f32) -> vec2<f32> {
    let wave = rule(R_WAVE0 + k);
    let n = 2.0 * vnoise(p, wave, seed + k * 0x9E3779B9u) - 1.0;
    let fade = sstep(rule(R_FADE_LO), rule(R_FADE_HI), wave / texel);
    return vec2<f32>(n, fade);
}

fn knee(x: f32) -> f32 {
    let t = rule(R_KNEE);
    let e = max(x - t, 0.0);
    return x - e + e / (1.0 + e / (1.0 - t));
}

fn synth(tile: u32, x: u32, y: u32) -> vec4<f32> {
    let b = tile * DW;
    let n = descs[b];
    let vo = descs[b + 1u];
    let seed = descs[b + 2u];
    let texel = bitcast<f32>(descs[b + 3u]);
    let t_size = descs[b + 6u];
    let fx = f32(x) / f32(t_size - 1u) * f32(n);
    let fy = f32(y) / f32(t_size - 1u) * f32(n);
    let gx = min(u32(floor(fx)), n - 1u);
    let gy = min(u32(floor(fy)), n - 1u);
    let tx = fx - f32(gx);
    let ty = fy - f32(gy);
    let stride = n + 1u;
    let i00 = vo + 3u * (gy * stride + gx);
    let i10 = i00 + 3u;
    let i01 = vo + 3u * ((gy + 1u) * stride + gx);
    let i11 = i01 + 3u;
    let a = lerp4(lerp4(verts[i00], verts[i10], tx), lerp4(verts[i01], verts[i11], tx), ty);
    let w = lerp4(lerp4(verts[i00 + 1u], verts[i10 + 1u], tx), lerp4(verts[i01 + 1u], verts[i11 + 1u], tx), ty);
    let p = lerp4(lerp4(verts[i00 + 2u], verts[i10 + 2u], tx), lerp4(verts[i01 + 2u], verts[i11 + 2u], tx), ty);
    let land = a.xyz;
    let relief = a.w;
    let water = w.xyz;
    let field = w.w;
    let pos = p.xyz;
    let slope = p.w;

    let o0 = octave(0u, pos, seed, texel);
    let o1 = octave(1u, pos, seed, texel);
    let o2 = octave(2u, pos, seed, texel);
    let o3 = octave(3u, pos, seed, texel);
    let o4 = octave(4u, pos, seed, texel);
    let o5 = octave(5u, pos, seed, texel);
    let wsum = rule(R_WT0) + rule(R_WT1) + rule(R_WT2) + rule(R_WT3) + rule(R_WT4) + rule(R_WT5);
    let nsum = (o0.x * o0.y * rule(R_WT0) + o1.x * o1.y * rule(R_WT1) + o2.x * o2.y * rule(R_WT2)
        + o3.x * o3.y * rule(R_WT3) + o4.x * o4.y * rule(R_WT4) + o5.x * o5.y * rule(R_WT5)) / wsum;
    let hue = o2.x * o2.y;
    let shore_n = o3.x * o3.y;

    // cover classes from the colour itself
    let mn = min(land.x, min(land.y, land.z));
    let wl = sstep(rule(R_WL_LO), rule(R_WL_HI), land.z - max(land.x, land.y));
    let snow = sstep(rule(R_SNOW_LO), rule(R_SNOW_HI), mn);
    let sand = sstep(rule(R_SAND_LO), rule(R_SAND_HI), land.x - land.z)
        * sstep(rule(R_SAND_G0), rule(R_SAND_G1), land.x - land.y) * (1.0 - snow);
    let veg = sstep(rule(R_VEG_LO), rule(R_VEG_HI), land.y - max(land.x, land.z)) * (1.0 - snow) * (1.0 - sand);
    let rock = max(0.0, 1.0 - snow - sand - veg);
    let k_land = snow * rule(R_K_SNOW) + sand * rule(R_K_SAND) + veg * rule(R_K_VEG) + rock * rule(R_K_ROCK);
    let k = lerp(k_land * (rule(R_RELIEF_FLOOR) + (1.0 - rule(R_RELIEF_FLOOR)) * relief), rule(R_WATER_K), wl);
    let mult = max(0.0, 1.0 + k * nsum);

    var ln = land * land * mult;
    ln.x = ln.x * (1.0 + rule(R_HUE) * hue);
    ln.z = ln.z * (1.0 - rule(R_HUE) * hue);
    // steep ground sheds snow and vegetation toward bare rock
    let shed = min(1.0, sstep(rule(R_SLOPE_LO), rule(R_SLOPE_HI), slope) * (snow + veg) * rule(R_SHED_GAIN));
    let rock_lin = vec3<f32>(rule(R_ROCK_R), rule(R_ROCK_G), rule(R_ROCK_B)) * mult;
    ln = ln + (rock_lin - ln) * shed;
    ln = vec3<f32>(knee(ln.x), knee(ln.y), knee(ln.z));
    // shoreline splat between the land and the water colour
    let wn = water * water * max(0.0, 1.0 + rule(R_WATER_K) * nsum);
    let s = sstep(rule(R_SHORE_MID) - rule(R_SHORE_BAND), rule(R_SHORE_MID) + rule(R_SHORE_BAND), field + rule(R_SHORE_NOISE) * shore_n);
    let out_lin = clamp(ln + (wn - ln) * s, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(sqrt(out_lin), 1.0);
}

fn pack_rgba8(c: vec4<f32>) -> u32 {
    let r = u32(floor(c.x * 255.0 + 0.5));
    let g = u32(floor(c.y * 255.0 + 0.5));
    let bl = u32(floor(c.z * 255.0 + 0.5));
    return r | (g << 8u) | (bl << 16u) | (255u << 24u);
}
