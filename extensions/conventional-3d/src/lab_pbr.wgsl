// Material lab PBR pass (Phase 47, ADR-0062). The CPU truth is `lab::render_sheet`; this is the
// same function in WGSL: one thread per output pixel, analytic ray-sphere per grid cell, polynomial
// atan2, manually filtered wrapped bilinear fetches from storage buffers (no textures, samplers or
// texture compares), GGX with Schlick-Smith and Schlick Fresnel, a two-colour sky ambient,
// normal-map / bump / flat relief, optional 16-step parallax, ACES (Narkowicz) and the sRGB table
// search of the CPU. No dynamic vector indexing, no `break`/`continue`, every loop has a bound
// that is uniform across the dispatch, and no unsigned wrap tests (FXC folds them, see GPB-05).
//
// Bindings: 0 params (u32 words, f32 as bit patterns), 1 materials (32 words each), 2 texels
// (RGBA8 packed, r in the low byte), 3 sRGB table (256 f32), 4 output (r | g << 8 | b << 16),
// 5 meshes (Phase 48, ADR-0063: triangles of 3 vertices x 12 words = position, normal, uv, tangent).
//
// params: 0 w  1 h  2 cols  3 rows  4 supersample  5 tiling  6 lights  7 materials
//         8 exposure  9 half  10 camera distance  11 ambient
//         12..14 sky top  15..17 sky bottom  18 + 8 k: light k direction (to light), +4 radiance
//         50 filter (1 = trilinear)  51 first word of the environment block (0 = none)
//         52 sphere projection (1 = sinusoidal)
//         56 + 3 cell: integer coverage limit of the cell (lab.rs CellCover), fraction, 1 / T
//         environment block (lab_env.rs): +0 ground  +3 horizon  +6 ceiling  +9 + 8 k lobe k (axis,
//         inner, outer, radiance)  +41 SH L00 L1-1 L10 L11 L2-2 L2-1 L20 L21 L22  +68 prefiltered
//         cubes (levels of 32, 16, 16, 16 texels per face edge, 6 faces, RGB f32)
// material: 0..2 base colour  3 roughness  4 metallic  5..7 emissive  8 height_scale
//           9 normal_strength  10 parallax_scale  11 relief source (0 flat, 1 map, 2 bump)
//           12 + 4 m: offset, width, height, mip levels below the base of map m (albedo, normal,
//           roughness, metallic, ao, height); width 0 means the map is absent. The levels follow
//           the base in the texel buffer.
//           36 use the ao map  37 depth mode (0 standard, 1 deep, 2 displace) | self-shadow << 8
//           38 triangle count (0 = analytic sphere)  39 first mesh word

@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var<storage, read> mats: array<u32>;
@group(0) @binding(2) var<storage, read> texels: array<u32>;
@group(0) @binding(3) var<storage, read> srgb: array<f32>;
@group(0) @binding(4) var<storage, read_write> out_px: array<u32>;
@group(0) @binding(5) var<storage, read> meshes: array<u32>;

const PI: f32 = 3.14159274;
const PARALLAX_STEPS: u32 = 16u;
const PARALLAX_MIN_VZ: f32 = 0.25;
const BUMP_REF_WIDTH: f32 = 128.0;
const DEEP_STEPS: u32 = 32u;
const DEEP_REFINE: u32 = 6u;
const DEEP_MIN_VZ: f32 = 0.1;
const DISPLACE_STEPS: u32 = 48u;
const DISPLACE_REFINE: u32 = 8u;
const SHADOW_STEPS: u32 = 16u;
const SHADOW_GAIN: f32 = 6.0;
const SHADOW_MIN_LZ: f32 = 0.1;

fn pf(i: u32) -> f32 {
    return bitcast<f32>(params[i]);
}

fn pv3(i: u32) -> vec3<f32> {
    return vec3<f32>(pf(i), pf(i + 1u), pf(i + 2u));
}

fn mf(mb: u32, i: u32) -> f32 {
    return bitcast<f32>(mats[mb + i]);
}

fn mv3(mb: u32, i: u32) -> vec3<f32> {
    return vec3<f32>(mf(mb, i), mf(mb, i + 1u), mf(mb, i + 2u));
}

fn saturate1(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn pow5(x: f32) -> f32 {
    let x2 = x * x;
    return x2 * x2 * x;
}

fn atan2p(y: f32, x: f32) -> f32 {
    let ax = abs(x);
    let ay = abs(y);
    let mn = min(ax, ay);
    let mx = max(ax, ay);
    if mx == 0.0 {
        return 0.0;
    }
    let a = mn / mx;
    let s = a * a;
    var r = a * (0.999866 + s * (-0.3302995 + s * (0.180141 + s * (-0.085133 + s * 0.0208351))));
    if ay > ax {
        r = 0.5 * PI - r;
    }
    if x < 0.0 {
        r = PI - r;
    }
    if y < 0.0 {
        return -r;
    }
    return r;
}

fn aces(x: f32) -> f32 {
    return saturate1((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14));
}

fn texel(off: u32, w: i32, h: i32, i: i32, j: i32) -> vec3<f32> {
    let ii = ((i % w) + w) % w;
    let jj = ((j % h) + h) % h;
    let p = texels[off + u32(jj * w + ii)];
    return vec3<f32>(f32(p & 255u), f32((p >> 8u) & 255u), f32((p >> 16u) & 255u));
}

// Wrapped bilinear fetch of one level, channels in 0..1 (the CPU `bilerp`).
fn bil(off: u32, w: i32, h: i32, u: f32, v: f32) -> vec3<f32> {
    let x = u * f32(w) - 0.5;
    let y = v * f32(h) - 0.5;
    let xf = floor(x);
    let yf = floor(y);
    let fx = x - xf;
    let fy = y - yf;
    let x0 = i32(xf);
    let y0 = i32(yf);
    let a = texel(off, w, h, x0, y0);
    let bb = texel(off, w, h, x0 + 1, y0);
    let c = texel(off, w, h, x0, y0 + 1);
    let d = texel(off, w, h, x0 + 1, y0 + 1);
    let top = a + (bb - a) * fx;
    let bot = c + (d - c) * fx;
    return (top + (bot - top) * fy) / 255.0;
}

// log2 from the bits and the same minimax polynomial as the CPU `log2_approx`.
fn log2p(x: f32) -> f32 {
    let bits = bitcast<u32>(max(x, 1.0e-30));
    let e = f32(i32(bits >> 23u) - 127);
    let t = bitcast<f32>((bits & 0x007fffffu) | 0x3f800000u) - 1.0;
    return e + t * (1.4387257 + t * (-0.6777838 + t * (0.3211887 + t * -0.08213059)));
}

// Fetch of map m: the base level, or trilinear between the levels around the footprint `fp`
// (du/dx, dv/dx, du/dy, dv/dy) when the map has levels (the CPU `Map::fetch`).
// ---- hex tiling (verbatim from crates/engine-render-wgpu/src/shaders/anti_tile.wgsl) ----
struct HexTile { o0: vec2<f32>, o1: vec2<f32>, o2: vec2<f32>, w: vec3<f32> };
fn at_pcg(v: u32) -> u32 {
  let s = v * 747796405u + 2891336453u;
  let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
  return (w >> 22u) ^ w;
}
// A random offset in [0, 1) squared for a corner of the hex grid.
fn hex_offset(v: vec2<i32>) -> vec2<f32> {
  let h = at_pcg((bitcast<u32>(v.x) * 0x9E3779B1u) ^ at_pcg(bitcast<u32>(v.y) + 0x85EBCA6Bu));
  let g = at_pcg(h + 0x68E31DA4u);
  return vec2<f32>(f32(h >> 8u), f32(g >> 8u)) * (1.0 / 16777216.0);
}
fn hex_tile(uv: vec2<f32>) -> HexTile {
  let st = uv * 3.4641016;
  let sk = vec2<f32>(st.x, 1.15470054 * st.y - 0.57735027 * st.x);
  let base = floor(sk);
  let fr = sk - base;
  let z = 1.0 - fr.x - fr.y;
  let s = select(0.0, 1.0, z <= 0.0);
  let s2 = 2.0 * s - 1.0;
  let w1 = -z * s2;
  let w2 = s - fr.y * s2;
  let w3 = s - fr.x * s2;
  let b = vec2<i32>(base);
  let si = i32(s);
  var t: HexTile;
  t.o0 = hex_offset(b + vec2<i32>(si, si));
  t.o1 = hex_offset(b + vec2<i32>(si, 1 - si));
  t.o2 = hex_offset(b + vec2<i32>(1 - si, si));
  let a1 = w1 * w1;
  let a2 = w2 * w2;
  let a3 = w3 * w3;
  let p1 = a1 * a1 * a1 * w1;
  let p2 = a2 * a2 * a2 * w2;
  let p3 = a3 * a3 * a3 * w3;
  t.w = vec3<f32>(p1, p2, p3) / (p1 + p2 + p3);
  return t;
}

fn smp0(mb: u32, m: u32, u: f32, v: f32, fp: vec4<f32>) -> vec3<f32> {
    let b = mb + 12u + 4u * m;
    let off = mats[b];
    let w = i32(mats[b + 1u]);
    let h = i32(mats[b + 2u]);
    let lv = mats[b + 3u];
    if lv == 0u {
        return bil(off, w, h, u, v);
    }
    let fw = f32(w);
    let fh = f32(h);
    let rx = (fp.x * fw) * (fp.x * fw) + (fp.y * fh) * (fp.y * fh);
    let ry = (fp.z * fw) * (fp.z * fw) + (fp.w * fh) * (fp.w * fh);
    let lod = clamp(0.5 * log2p(max(rx, ry)), 0.0, f32(lv));
    let l0f = floor(lod);
    let fr = lod - l0f;
    let l0 = u32(l0f);
    var o0 = off;
    var lw = w;
    var lh = h;
    // A run-time bound, not `i < 16u` with an `if i < l0` inside: WARP mis-executes the constant-bound
    // form once it is inlined at several call sites (ADR-0155).
    for (var i = 0u; i < l0; i = i + 1u) {
        o0 = o0 + u32(lw * lh);
        lw = max(lw / 2, 1);
        lh = max(lh / 2, 1);
    }
    let a = bil(o0, lw, lh, u, v);
    if fr == 0.0 || l0 >= lv {
        return a;
    }
    let o1 = o0 + u32(lw * lh);
    let c = bil(o1, max(lw / 2, 1), max(lh / 2, 1), u, v);
    return a + (c - a) * fr;
}

// Anti-tiling (ADR-0150, ADR-0155): the hex tiling of `anti_tile.wgsl` above, verbatim; the CPU twin
// is `engine_sdk::hex_tile` and `Map::fetch`. Bit 16 of word 37 of a material turns it on.
fn smp(mb: u32, m: u32, u: f32, v: f32, fp: vec4<f32>) -> vec3<f32> {
    let anti = (mats[mb + 37u] >> 16u) != 0u;
    let t = hex_tile(vec2<f32>(u, v));
    var acc = vec3<f32>(0.0);
    // One read site in a loop of up to three reads: the same sum, in the same order, as `Map::fetch`.
    for (var k = 0u; k < 3u; k = k + 1u) {
        if anti || k == 0u {
            var o = vec2<f32>(0.0);
            var w = 1.0;
            if anti {
                o = t.o0;
                w = t.w.x;
                if k == 1u {
                    o = t.o1;
                    w = t.w.y;
                }
                if k == 2u {
                    o = t.o2;
                    w = t.w.z;
                }
            }
            acc = acc + smp0(mb, m, u + o.x, v + o.y, fp) * w;
        }
    }
    return acc;
}

fn has_map(mb: u32, m: u32) -> bool {
    return mats[mb + 12u + 4u * m + 1u] > 0u;
}

fn lerp3(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    return a + (b - a) * t;
}

fn env_at(dir: vec3<f32>, rough: f32) -> vec3<f32> {
    let top = pv3(12u);
    let bottom = pv3(15u);
    let sharp = lerp3(bottom, top, 0.5 + 0.5 * dir.y);
    let blur = rough * rough;
    return lerp3(sharp, (top + bottom) * 0.5, blur);
}

fn srgb_linear(c: f32) -> f32 {
    return srgb[u32(c * 255.0 + 0.5)];
}

fn encode_srgb(x_in: f32) -> u32 {
    let x = clamp(x_in, 0.0, 1.0);
    var lo = 0u;
    var hi = 255u;
    for (var i = 0u; i < 9u; i = i + 1u) {
        if lo < hi {
            let mid = (lo + hi) / 2u;
            if x > 0.5 * (srgb[mid] + srgb[mid + 1u]) {
                lo = mid + 1u;
            } else {
                hi = mid;
            }
        }
    }
    return lo;
}

// What a ray hit (the CPU `Geo`): shading frame, texture coordinate and parallax scale.
struct Geo {
    n: vec3<f32>,
    t: vec3<f32>,
    b: vec3<f32>,
    u: f32,
    v: f32,
    pnum: f32,
    pden: f32,
    fp: vec4<f32>,
    hit: bool,
    chord: f32,
    depth: f32,
}

const FOOT_HUGE: f32 = 1.0;

fn sphere_uv(p: vec3<f32>, tiling: f32) -> vec2<f32> {
    let ring = sqrt(max(1.0 - p.y * p.y, 0.0));
    var lon = atan2p(p.x, p.z) / (2.0 * PI);
    if params[52u] != 0u {
        lon = lon * ring;
    }
    let u = (0.5 + lon) * (2.0 * tiling);
    let v = (0.5 - atan2p(p.y, ring) / PI) * tiling;
    return vec2<f32>(u, v);
}

// Change of (u, v) where the neighbouring ray `d` meets the tangent plane at p (CPU `sphere_geo`).
fn sphere_step(p: vec3<f32>, o: vec3<f32>, d: vec3<f32>, tiling: f32, uv: vec2<f32>) -> vec2<f32> {
    let nd = dot(p, d);
    if nd > -1.0e-3 {
        return vec2<f32>(FOOT_HUGE, FOOT_HUGE);
    }
    let x = o + d * (dot(p, p - o) / nd);
    let uv2 = sphere_uv(normalize(x), tiling);
    let period = 2.0 * tiling;
    let du = uv2.x - uv.x;
    return vec2<f32>(du - period * floor(du / period + 0.5), uv2.y - uv.y);
}

fn sphere_geo(p: vec3<f32>, tiling: f32, o: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, tri: bool, chord: f32) -> Geo {
    var g: Geo;
    g.chord = chord;
    g.depth = 0.0;
    let uv = sphere_uv(p, tiling);
    g.u = uv.x;
    g.v = uv.y;
    g.fp = vec4<f32>(0.0);
    if tri {
        let a = sphere_step(p, o, dx, tiling, uv);
        let c = sphere_step(p, o, dy, tiling, uv);
        g.fp = vec4<f32>(a.x, a.y, c.x, c.y);
    }
    let t_raw = vec3<f32>(p.z, 0.0, -p.x);
    g.t = vec3<f32>(1.0, 0.0, 0.0);
    if length(t_raw) >= 1.0e-4 {
        g.t = normalize(t_raw);
    }
    g.n = p;
    g.b = cross(p, g.t);
    g.pnum = tiling;
    g.pden = PI;
    g.hit = true;
    return g;
}

fn mw(i: u32) -> f32 {
    return bitcast<f32>(meshes[i]);
}

fn mw3(i: u32) -> vec3<f32> {
    return vec3<f32>(mw(i), mw(i + 1u), mw(i + 2u));
}

// Texture coordinate where the ray meets the plane of the triangle at word t0 (CPU `tri_plane_uv`),
// (u, v, 1), or (0, 0, 0) for a ray parallel to it.
fn tri_plane_uv(t0: u32, o: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let a = mw3(t0);
    let e1 = mw3(t0 + 12u) - a;
    let e2 = mw3(t0 + 24u) - a;
    let pv = cross(dir, e2);
    let det = dot(e1, pv);
    var r = vec3<f32>(0.0);
    if abs(det) >= 1.0e-12 {
        let inv = 1.0 / det;
        let tv = o - a;
        let bu = dot(tv, pv) * inv;
        let bv = dot(dir, cross(tv, e1)) * inv;
        let w0 = 1.0 - bu - bv;
        r = vec3<f32>(
            mw(t0 + 6u) * w0 + mw(t0 + 18u) * bu + mw(t0 + 30u) * bv,
            mw(t0 + 7u) * w0 + mw(t0 + 19u) * bu + mw(t0 + 31u) * bv,
            1.0,
        );
    }
    return r;
}

// Edge function of two sheared points in a canonical order (CPU `lab_bvh::edge`).
fn tri_edge(p: vec2<f32>, q: vec2<f32>) -> f32 {
    if p.x < q.x || (p.x == q.x && p.y < q.y) {
        return p.x * q.y - p.y * q.x;
    }
    return -(q.x * p.y - q.y * p.x);
}

// Watertight ray/triangle test (CPU `lab_bvh::tri_hit`, ADR-0164). `k` holds the permutation and
// `sh` the shear of the ray. Returns (s, bu, bv, hit).
fn tri_hit(t0: u32, o: vec3<f32>, k: vec3<u32>, sh: vec3<f32>) -> vec4<f32> {
    let pa = mw3(t0) - o;
    let pb = mw3(t0 + 12u) - o;
    let pc = mw3(t0 + 24u) - o;
    let a = vec2<f32>(pa[k.x] - sh.x * pa[k.z], pa[k.y] - sh.y * pa[k.z]);
    let b = vec2<f32>(pb[k.x] - sh.x * pb[k.z], pb[k.y] - sh.y * pb[k.z]);
    let c = vec2<f32>(pc[k.x] - sh.x * pc[k.z], pc[k.y] - sh.y * pc[k.z]);
    let u = tri_edge(b, c);
    let v = tri_edge(c, a);
    let w = tri_edge(a, b);
    let pos = u >= 0.0 && v >= 0.0 && w >= 0.0;
    let neg = u <= 0.0 && v <= 0.0 && w <= 0.0;
    let det = u + v + w;
    if !(pos || neg) || abs(det) < 1.0e-30 {
        return vec4<f32>(0.0);
    }
    let inv = 1.0 / det;
    let s = (u * (sh.z * pa[k.z]) + v * (sh.z * pb[k.z]) + w * (sh.z * pc[k.z])) * inv;
    return vec4<f32>(s, v * inv, w * inv, 1.0);
}

// Closest triangle, the CPU `mesh_geo`, interpolated at the hit.
fn mesh_geo(mb: u32, o: vec3<f32>, dir: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, tri: bool) -> Geo {
    let count = mats[mb + 38u];
    let off = mats[mb + 39u];
    var best = 3.4028235e38;
    var found = false;
    var hit_i = 0u;
    var hit_u = 0.0;
    var hit_v = 0.0;
    let ad = abs(dir);
    var kz = 2u;
    if ad.x >= ad.y && ad.x >= ad.z {
        kz = 0u;
    } else if ad.y >= ad.z {
        kz = 1u;
    }
    let k = vec3<u32>((kz + 1u) % 3u, (kz + 2u) % 3u, kz);
    let sh = vec3<f32>(dir[k.x] / dir[kz], dir[k.y] / dir[kz], 1.0 / dir[kz]);
    for (var i = 0u; i < count; i = i + 1u) {
        let h = tri_hit(off + 36u * i, o, k, sh);
        if h.w > 0.5 && h.x > 1.0e-4 && h.x < best {
            best = h.x;
            found = true;
            hit_i = i;
            hit_u = h.y;
            hit_v = h.z;
        }
    }
    var g: Geo;
    g.hit = found;
    g.chord = 0.0;
    g.depth = 0.0;
    if found {
        let t0 = off + 36u * hit_i;
        let w0 = 1.0 - hit_u - hit_v;
        let n = normalize(mw3(t0 + 3u) * w0 + mw3(t0 + 15u) * hit_u + mw3(t0 + 27u) * hit_v);
        let t_raw = mw3(t0 + 8u) * w0 + mw3(t0 + 20u) * hit_u + mw3(t0 + 32u) * hit_v;
        let t_ortho = t_raw - n * dot(n, t_raw);
        g.t = vec3<f32>(1.0, 0.0, 0.0);
        if length(t_ortho) >= 1.0e-4 {
            g.t = normalize(t_ortho);
        }
        g.n = n;
        g.b = cross(n, g.t) * mw(t0 + 11u);
        g.u = mw(t0 + 6u) * w0 + mw(t0 + 18u) * hit_u + mw(t0 + 30u) * hit_v;
        g.v = mw(t0 + 7u) * w0 + mw(t0 + 19u) * hit_u + mw(t0 + 31u) * hit_v;
        g.fp = vec4<f32>(0.0);
        if tri {
            let a = tri_plane_uv(t0, o, dx);
            let c = tri_plane_uv(t0, o, dy);
            var d1 = vec2<f32>(FOOT_HUGE, FOOT_HUGE);
            if a.z > 0.5 {
                d1 = vec2<f32>(a.x - g.u, a.y - g.v);
            }
            var d2 = vec2<f32>(FOOT_HUGE, FOOT_HUGE);
            if c.z > 0.5 {
                d2 = vec2<f32>(c.x - g.u, c.y - g.v);
            }
            g.fp = vec4<f32>(d1.x, d1.y, d2.x, d2.y);
        }
        g.pnum = 1.0;
        g.pden = 1.0;
    }
    return g;
}

// ---- image-based lighting (CPU lab_env.rs) ---------------------------------------------------

fn smoothstep3(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn ep3(i: u32) -> vec3<f32> {
    return vec3<f32>(pf(i), pf(i + 1u), pf(i + 2u));
}

fn env_radiance(e: u32, d: vec3<f32>) -> vec3<f32> {
    let low = lerp3(ep3(e), ep3(e + 3u), smoothstep3(-0.35, 0.0, d.y));
    var c = lerp3(low, ep3(e + 6u), smoothstep3(0.0, 0.9, d.y));
    for (var k = 0u; k < 4u; k = k + 1u) {
        let l = e + 9u + 8u * k;
        c = c + ep3(l + 5u) * smoothstep3(pf(l + 4u), pf(l + 3u), dot(d, ep3(l)));
    }
    return c;
}

fn irradiance(e: u32, n: vec3<f32>) -> vec3<f32> {
    let s = e + 41u;
    let c1 = 0.429043;
    let c2 = 0.511664;
    let c3 = 0.743125;
    let c4 = 0.886227;
    let c5 = 0.247708;
    let x = n.x;
    let y = n.y;
    let z = n.z;
    return ep3(s + 24u) * (c1 * (x * x - y * y))
        + ep3(s + 18u) * (c3 * z * z)
        + ep3(s) * c4
        - ep3(s + 18u) * c5
        + (ep3(s + 12u) * (x * y) + ep3(s + 21u) * (x * z) + ep3(s + 15u) * (y * z)) * (2.0 * c1)
        + (ep3(s + 9u) * x + ep3(s + 3u) * y + ep3(s + 6u) * z) * (2.0 * c2);
}

// Bilinear fetch of prefiltered level k (0..3) along d.
fn cube_fetch(e: u32, k: u32, d: vec3<f32>) -> vec3<f32> {
    var n = 16i;
    var lvl_off = 18432u;
    if k == 0u {
        n = 32i;
        lvl_off = 0u;
    } else {
        lvl_off = 18432u + (k - 1u) * 4608u;
    }
    let ax = abs(d.x);
    let ay = abs(d.y);
    let az = abs(d.z);
    var face = 0i;
    var sc = 0.0;
    var tc = 0.0;
    var ma = 1.0;
    if ax >= ay && ax >= az {
        ma = ax;
        tc = -d.y;
        if d.x >= 0.0 {
            face = 0;
            sc = -d.z;
        } else {
            face = 1;
            sc = d.z;
        }
    } else if ay >= az {
        ma = ay;
        sc = d.x;
        if d.y >= 0.0 {
            face = 2;
            tc = d.z;
        } else {
            face = 3;
            tc = -d.z;
        }
    } else {
        ma = az;
        tc = -d.y;
        if d.z >= 0.0 {
            face = 4;
            sc = d.x;
        } else {
            face = 5;
            sc = -d.x;
        }
    }
    let nf = f32(n);
    let fx = (sc / ma + 1.0) * 0.5 * nf - 0.5;
    let fy = (tc / ma + 1.0) * 0.5 * nf - 0.5;
    let xf = floor(fx);
    let yf = floor(fy);
    let tx = fx - xf;
    let ty = fy - yf;
    let x0 = i32(xf);
    let y0 = i32(yf);
    let base = e + 68u + lvl_off;
    let i0 = u32(clamp(x0, 0, n - 1));
    let i1 = u32(clamp(x0 + 1, 0, n - 1));
    let j0 = u32(clamp(y0, 0, n - 1));
    let j1 = u32(clamp(y0 + 1, 0, n - 1));
    let nu = u32(n);
    let f = u32(face);
    let o00 = base + ((f * nu + j0) * nu + i0) * 3u;
    let o10 = base + ((f * nu + j0) * nu + i1) * 3u;
    let o01 = base + ((f * nu + j1) * nu + i0) * 3u;
    let o11 = base + ((f * nu + j1) * nu + i1) * 3u;
    let top = lerp3(ep3(o00), ep3(o10), tx);
    let bot = lerp3(ep3(o01), ep3(o11), tx);
    return lerp3(top, bot, ty);
}

// Specular environment radiance along d: the function at roughness 0, four prefiltered cubes above.
fn env_specular(e: u32, d: vec3<f32>, rough: f32) -> vec3<f32> {
    let rf = clamp(rough, 0.0, 1.0) * 4.0;
    let l = min(u32(floor(rf)), 3u);
    let t = rf - f32(l);
    var a: vec3<f32>;
    if l == 0u {
        a = env_radiance(e, d);
    } else {
        a = cube_fetch(e, l - 1u, d);
    }
    let b = cube_fetch(e, l, d);
    return lerp3(a, b, t);
}

fn poly_a(x: f32, y: f32) -> f32 {
    let p0 = (((((0.11165209) * y + (-0.00101844)) * y + (-0.20001242)) * y + (-0.08528244)) * y + (0.00636094)) * y + (0.75801593);
    let p1 = (((((-0.01814501) * y + (-0.50447130)) * y + (0.46708769)) * y + (0.50049162)) * y + (-0.97424513)) * y + (0.13536073);
    let p2 = (((((-1.63364840) * y + (1.31790459)) * y + (1.85525668)) * y + (-1.68460393)) * y + (-0.03087825)) * y + (0.24563244);
    let p3 = (((((1.30670798) * y + (0.36063334)) * y + (-2.32978606)) * y + (-0.14977640)) * y + (1.13180101)) * y + (-0.21815225);
    let p4 = (((((1.91155875) * y + (-1.77841377)) * y + (-1.76715267)) * y + (1.85708177)) * y + (-0.06295714)) * y + (-0.18371326);
    let p5 = (((((-1.66156805) * y + (0.80099130)) * y + (1.97853839)) * y + (-0.88476676)) * y + (-0.44315028)) * y + (0.17754681);
    return (((((p5) * x + p4) * x + p3) * x + p2) * x + p1) * x + p0;
}

fn poly_b(x: f32, y: f32) -> f32 {
    let p0 = (((((0.05096435) * y + (-0.13586925)) * y + (0.03755658)) * y + (0.16028963)) * y + (-0.18551183)) * y + (0.08216460);
    let p1 = (((((-0.50992000) * y + (0.49575156)) * y + (0.44571954)) * y + (-0.70466447)) * y + (0.39367729)) * y + (-0.15846355);
    let p2 = (((((0.74913186) * y + (-0.02938212)) * y + (-1.28890121)) * y + (0.48453370)) * y + (0.15524940)) * y + (-0.01011257);
    let p3 = (((((0.57710081) * y + (-1.00029922)) * y + (-0.00532527)) * y + (0.80473393)) * y + (-0.48586565)) * y + (0.10514484);
    let p4 = (((((-1.56158292) * y + (0.50630820)) * y + (2.03436542)) * y + (-0.83407652)) * y + (-0.28011811)) * y + (0.05748445);
    let p5 = (((((0.68926466) * y + (0.17664160)) * y + (-1.22584522)) * y + (0.07886302)) * y + (0.40783432)) * y + (-0.07649176);
    return (((((p5) * x + p4) * x + p3) * x + p2) * x + p1) * x + p0;
}

fn spec_occlusion(ao: f32, nv: f32, rough: f32) -> f32 {
    let smooth_so = saturate1(sqrt(nv + ao) - 1.0 + ao);
    return smooth_so + (ao - smooth_so) * saturate1(rough * 4.0);
}

// Height-field shadow of one light (CPU `self_shadow`): visibility 0..1.
fn self_shadow(mb: u32, fp: vec4<f32>, u: f32, v: f32, depth0: f32, l: vec3<f32>, t: vec3<f32>, b: vec3<f32>, n: vec3<f32>, k: f32) -> f32 {
    if depth0 < 1.0e-3 {
        return 1.0;
    }
    let lz = max(dot(l, n), SHADOW_MIN_LZ);
    let su = dot(l, t) / lz * k;
    let sv = -dot(l, b) / lz * k;
    var worst = 0.0;
    for (var i = 1u; i <= SHADOW_STEPS; i = i + 1u) {
        let rise = depth0 * (f32(i) / f32(SHADOW_STEPS));
        let surf = 1.0 - smp(mb, 5u, u + su * rise, v + sv * rise, fp).x;
        worst = max(worst, (depth0 - rise - surf) / rise);
    }
    return 1.0 - saturate1(worst * SHADOW_GAIN);
}

// Height of the displaced surface above the ray point at distance s (CPU `displace`).
fn disp_height(mb: u32, fp: vec4<f32>, o: vec3<f32>, dir: vec3<f32>, s: f32, shell: f32, tiling: f32) -> f32 {
    let q = o + dir * s;
    let len = length(q);
    let uv = sphere_uv(q / len, tiling);
    return len - (1.0 - shell * (1.0 - smp(mb, 5u, uv.x, uv.y, fp).x));
}

// True displacement of a sphere (CPU `displace`); `g.hit` is false when the ray misses the surface.
fn displace(mb: u32, shell: f32, geo: Geo, dir: vec3<f32>) -> Geo {
    let tiling = pf(5u);
    let o = vec3<f32>(0.0, 0.0, pf(10u));
    let bq = dot(o, dir);
    let s_in = -bq - geo.chord;
    let ri = 1.0 - shell;
    let disc = bq * bq - (dot(o, o) - ri * ri);
    var s_end = -bq + geo.chord;
    if disc > 0.0 {
        s_end = -bq - sqrt(disc);
    }
    var lo = s_in;
    var hi = s_in;
    var found = false;
    for (var i = 1u; i <= DISPLACE_STEPS; i = i + 1u) {
        if !found {
            let s = s_in + (s_end - s_in) * (f32(i) / f32(DISPLACE_STEPS));
            if disp_height(mb, geo.fp, o, dir, s, shell, tiling) <= 0.0 {
                hi = s;
                found = true;
            } else {
                lo = s;
            }
        }
    }
    var g = geo;
    g.hit = found;
    if found {
        for (var i = 0u; i < DISPLACE_REFINE; i = i + 1u) {
            let mid = (lo + hi) * 0.5;
            if disp_height(mb, geo.fp, o, dir, mid, shell, tiling) <= 0.0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let q = o + dir * hi;
        let len = length(q);
        let gs = sphere_geo(q / len, tiling, o, dir, dir, false, geo.chord);
        g.n = gs.n;
        g.t = gs.t;
        g.b = gs.b;
        g.u = gs.u;
        g.v = gs.v;
        g.depth = saturate1((1.0 - len) / shell);
    }
    return g;
}

// Colour of the sample, w = 0 when a displaced surface is missed.
fn shade(mb: u32, geo_in: Geo, view: vec3<f32>) -> vec4<f32> {
    var geo = geo_in;
    let fp = geo.fp;
    let psc = mf(mb, 10u);
    let deep = psc > 0.0 && has_map(mb, 5u);
    var mode = mats[mb + 37u] & 255u;
    let shadow = ((mats[mb + 37u] >> 8u) & 255u) != 0u;
    if mats[mb + 38u] > 0u && mode == 2u {
        mode = 1u;
    }
    if deep && mode == 2u {
        geo = displace(mb, psc, geo_in, -view);
        if !geo.hit {
            return vec4<f32>(0.0);
        }
    }
    let n_geo = geo.n;
    let t = geo.t;
    let b = geo.b;
    var u = geo.u;
    var v = geo.v;
    var depth0 = geo.depth;

    if deep && mode == 1u {
        let vz = max(dot(view, n_geo), DEEP_MIN_VZ);
        let k = psc * geo.pnum / geo.pden;
        let du = -dot(view, t) / vz * k;
        let dv = dot(view, b) / vz * k;
        var lo = 0.0;
        var hi = 1.0;
        var found = false;
        let u0 = u;
        let v0 = v;
        for (var i = 1u; i <= DEEP_STEPS; i = i + 1u) {
            if !found {
                let d = f32(i) / f32(DEEP_STEPS);
                if d >= 1.0 - smp(mb, 5u, u0 + du * d, v0 + dv * d, fp).x {
                    hi = d;
                    found = true;
                } else {
                    lo = d;
                }
            }
        }
        for (var i = 0u; i < DEEP_REFINE; i = i + 1u) {
            let mid = (lo + hi) * 0.5;
            if mid >= 1.0 - smp(mb, 5u, u0 + du * mid, v0 + dv * mid, fp).x {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        u = u0 + du * hi;
        v = v0 + dv * hi;
        depth0 = hi;
    } else if deep && mode == 0u {
        let vz = max(dot(view, n_geo), PARALLAX_MIN_VZ);
        let k = psc * geo.pnum / geo.pden;
        let du = -dot(view, t) / vz * k;
        let dv = dot(view, b) / vz * k;
        let layer = 1.0 / f32(PARALLAX_STEPS);
        var cu = u;
        var cv = v;
        var depth = 0.0;
        var surf = 1.0 - smp(mb, 5u, cu, cv, fp).x;
        var pu = cu;
        var pv = cv;
        var pdepth = depth;
        var psurf = surf;
        for (var i = 0u; i < PARALLAX_STEPS; i = i + 1u) {
            if depth < surf {
                pu = cu;
                pv = cv;
                pdepth = depth;
                psurf = surf;
                cu = cu + du * layer;
                cv = cv + dv * layer;
                depth = depth + layer;
                surf = 1.0 - smp(mb, 5u, cu, cv, fp).x;
            }
        }
        let after = surf - depth;
        let before = psurf - pdepth;
        let den = after - before;
        var w = 0.0;
        if abs(den) > 1.0e-6 {
            w = saturate1(after / den);
        }
        u = pu * w + cu * (1.0 - w);
        v = pv * w + cv * (1.0 - w);
        depth0 = pdepth * w + depth * (1.0 - w);
    }

    var albedo = mv3(mb, 0u);
    if has_map(mb, 0u) {
        let c = smp(mb, 0u, u, v, fp);
        albedo = albedo * vec3<f32>(srgb_linear(c.x), srgb_linear(c.y), srgb_linear(c.z));
    }
    var rough_f = mf(mb, 3u);
    if has_map(mb, 2u) {
        rough_f = rough_f * smp(mb, 2u, u, v, fp).x;
    }
    let rough = clamp(rough_f, 0.045, 1.0);
    var metal_f = mf(mb, 4u);
    if has_map(mb, 3u) {
        metal_f = metal_f * smp(mb, 3u, u, v, fp).x;
    }
    let metallic = clamp(metal_f, 0.0, 1.0);
    var ao = 1.0;
    if has_map(mb, 4u) && mats[mb + 36u] != 0u {
        ao = smp(mb, 4u, u, v, fp).x;
    }

    var n_ts = vec3<f32>(0.0, 0.0, 1.0);
    let src = mats[mb + 11u];
    if src == 1u {
        let c = smp(mb, 1u, u, v, fp);
        let ns = mf(mb, 9u);
        let x = (c.x * 2.0 - 1.0) * ns;
        let y = (c.y * 2.0 - 1.0) * ns;
        let z = max(c.z * 2.0 - 1.0, 0.05);
        n_ts = normalize(vec3<f32>(x, y, z));
    } else if src == 2u {
        let wd = mats[mb + 12u + 20u + 1u];
        let ht = mats[mb + 12u + 20u + 2u];
        let du = 1.0 / f32(wd);
        let dv = 1.0 / f32(ht);
        let k = mf(mb, 8u) * 8.0 * f32(wd) / BUMP_REF_WIDTH;
        let dx = smp(mb, 5u, u + du, v, fp).x - smp(mb, 5u, u - du, v, fp).x;
        let dy_up = smp(mb, 5u, u, v - dv, fp).x - smp(mb, 5u, u, v + dv, fp).x;
        n_ts = normalize(vec3<f32>(-dx * k, -dy_up * k, 1.0));
    }
    let n = normalize(t * n_ts.x + b * n_ts.y + n_geo * n_ts.z);

    let nv = max(dot(n, view), 1.0e-3);
    let f0_d = vec3<f32>(0.04);
    let f0_m = albedo;
    let diffuse_color = albedo * (1.0 - metallic);
    let a = rough * rough;
    let a2 = a * a;
    // Directional albedo of the specular lobe and the multiple-scattering compensation (CPU
    // `engine_sdk::dfg` and `shade`, ADR-0155).
    let dfg_x = 2.0 * sqrt(clamp(nv, 0.02, 1.0)) - 1.0;
    let dfg_y = 2.0 * clamp(rough, 0.045, 1.0) - 1.0;
    let ab_x = clamp(poly_a(dfg_x, dfg_y), 0.0, 1.0);
    let ab_y = clamp(poly_b(dfg_x, dfg_y), 0.0, 1.0);
    let ms_k = 1.0 / max(ab_x + ab_y, 0.05) - 1.0;
    let ms_d = vec3<f32>(1.0) + f0_d * ms_k;
    let ms_m = vec3<f32>(1.0) + f0_m * ms_k;

    let shadow_k = psc * geo.pnum / geo.pden;
    var lo = vec3<f32>(0.0);
    let nl_count = params[6u];
    for (var i = 0u; i < 4u; i = i + 1u) {
        if i < nl_count {
            let l = pv3(18u + 8u * i);
            let radiance = pv3(22u + 8u * i);
            let nl = dot(n, l);
            if nl > 0.0 && dot(n_geo, l) >= -0.1 {
                let h = normalize(l + view);
                let nh = max(dot(n, h), 0.0);
                let vh = max(dot(view, h), 0.0);
                let d = nh * nh * (a2 - 1.0) + 1.0;
                let dist = a2 / (PI * d * d);
                let p5 = pow5(1.0 - vh);
                let fres_d = f0_d + (vec3<f32>(1.0) - f0_d) * p5;
                let fres_m = f0_m + (vec3<f32>(1.0) - f0_m) * p5;
                let vis_g = 0.5 / (nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2));
                let spec = (fres_d * ms_d * (1.0 - metallic) + fres_m * ms_m * metallic) * (dist * vis_g);
                let diff = (vec3<f32>(1.0) - fres_d) * diffuse_color / PI;
                var vis = 1.0;
                if shadow && deep {
                    vis = self_shadow(mb, fp, u, v, depth0, l, t, b, n_geo, shadow_k);
                }
                lo = lo + (diff + spec) * radiance * (nl * vis);
            }
        }
    }

    // Ambient: diffuse from the blurred sky, specular from the sky along the reflection
    // (`dfg`, ADR-0155).
    let refl = n * (2.0 * dot(n, view)) - view;
    let spec_d = (f0_d * ab_x + vec3<f32>(ab_y)) * ms_d;
    let spec_m = (f0_m * ab_x + vec3<f32>(ab_y)) * ms_m;
    let spec_amb = spec_d * (1.0 - metallic) + spec_m * metallic;
    let diffuse_amb = diffuse_color * max(vec3<f32>(1.0) - spec_d, vec3<f32>(0.0));
    var amb: vec3<f32>;
    let ebase = params[51u];
    if ebase != 0u {
        // Image-based: SH irradiance for the diffuse part, the prefiltered environment for the
        // specular part, each with its own occlusion (CPU `shade`).
        let diff = irradiance(ebase, n) * diffuse_amb * (1.0 / PI);
        let spec = env_specular(ebase, refl, rough) * spec_amb;
        amb = (diff * ao + spec * spec_occlusion(ao, nv, rough)) * pf(11u);
    } else {
        amb = (env_at(n, 1.0) * diffuse_amb + env_at(refl, rough) * spec_amb) * (ao * pf(11u));
    }
    return vec4<f32>(lo + amb + mv3(mb, 5u), 1.0);
}

@compute @workgroup_size(8, 8)
fn lab_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = params[0];
    let h = params[1];
    if gid.x >= w || gid.y >= h {
        return;
    }
    let cols = params[2];
    let rows = params[3];
    var col = 0u;
    for (var c = 0u; c < cols; c = c + 1u) {
        if gid.x >= c * w / cols {
            col = c;
        }
    }
    var row = 0u;
    for (var r = 0u; r < rows; r = r + 1u) {
        if gid.y >= r * h / rows {
            row = r;
        }
    }
    let cell = row * cols + col;
    var color = vec3<f32>(0.0);
    if cell < params[7u] {
        let x0 = col * w / cols;
        let x1 = (col + 1u) * w / cols;
        let y0 = row * h / rows;
        let y1 = (row + 1u) * h / rows;
        let cwi = x1 - x0;
        let chi = y1 - y0;
        let cw = f32(cwi);
        let ch = f32(chi);
        let cx = cw * 0.5;
        let cy = ch * 0.5;
        let scale = min(cw, ch) * 0.5;
        let d = pf(10u);
        let half_ext = pf(9u);
        let origin = vec3<f32>(0.0, 0.0, d);
        let ss = params[4u];
        let mb = cell * 40u;
        // Integer silhouette test and cancellation-free discriminant (CellCover in lab.rs).
        let cov = 56u + 3u * cell;
        let t_int = bitcast<i32>(params[cov]);
        let t_frac = pf(cov + 1u);
        let inv_t = pf(cov + 2u);
        let iss = i32(ss);
        var acc = vec3<f32>(0.0);
        for (var sy = 0u; sy < ss; sy = sy + 1u) {
            for (var sx = 0u; sx < ss; sx = sx + 1u) {
                let ix = 2 * iss * i32(gid.x - x0) + 2 * i32(sx) + 1 - iss * i32(cwi);
                let iy = 2 * iss * i32(gid.y - y0) + 2 * i32(sy) + 1 - iss * i32(chi);
                let dn = t_int - (ix * ix + iy * iy);
                if dn >= 0 {
                    let fx = f32(gid.x - x0) + (f32(sx) + 0.5) / f32(ss);
                    let fy = f32(gid.y - y0) + (f32(sy) + 0.5) / f32(ss);
                    let v = vec3<f32>((fx - cx) / scale * half_ext, (cy - fy) / scale * half_ext, -1.0);
                    let dir = normalize(v);
                    let bq = dot(origin, dir);
                    // Neighbouring rays one sample to the right and down, for the mip footprint.
                    let step = 1.0 / f32(ss);
                    let dxr = normalize(vec3<f32>((fx + step - cx) / scale * half_ext, (cy - fy) / scale * half_ext, -1.0));
                    let dyr = normalize(vec3<f32>((fx - cx) / scale * half_ext, (cy - (fy + step)) / scale * half_ext, -1.0));
                    let tri = params[50u] != 0u;
                    var geo: Geo;
                    if mats[mb + 38u] > 0u {
                        geo = mesh_geo(mb, origin, dir, dxr, dyr, tri);
                    } else {
                        let disc = (f32(dn) + t_frac) * inv_t / dot(v, v);
                        let chord = sqrt(disc);
                        geo = sphere_geo(origin + dir * (-bq - chord), pf(5u), origin, dxr, dyr, tri, chord);
                    }
                    if geo.hit {
                        let c = shade(mb, geo, -dir);
                        acc = acc + c.xyz * pf(8u);
                    }
                }
            }
        }
        color = acc / f32(ss * ss);
    }
    let r = encode_srgb(aces(color.x));
    let g = encode_srgb(aces(color.y));
    let b = encode_srgb(aces(color.z));
    out_px[gid.y * w + gid.x] = r | (g << 8u) | (b << 16u);
}
