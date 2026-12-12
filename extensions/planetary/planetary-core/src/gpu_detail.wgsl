// Planetary terrain detail and normals (Phase 30, ADR-0045). CPU truth: the f64 generator and
// mesh builder in planetary-core (`terrain.rs`, `mesh.rs`, `heights.rs`); this is the f32 twin
// of the layers that are local and expensive.
//
// Heights are carried relative to the tile's reference height `href` (the CPU subtracts it in
// f64), so the differences the normals are made of keep f32 precision down to centimetre grids.
//
//   mode 0 (procedural v3): height = max(c0 + detail * w_d + hills * w_h, sea) + off, with the
//     14-octave `detail` and 4-octave `hills` fBm layers on the engine hash (`fbm_3d`).
//   mode 1 (dataset):      height = c0 + cap * damp * clamp(sum, -1, 1), the invented detail of
//     `DatasetArm::detail_noise` (warped, ridged value noise on the single-round lattice hash).
//
// u64 hashing is emulated on vec2<u32> (x low, y high), so the integer hash, the layer seeds and
// the octave seeds are the CPU's exactly. Only the float tail differs: the top 24 hash bits
// instead of 53, f32 coordinates and fused multiply-add. No f64, no texture, no dynamic vector
// indexing; every loop has a uniform bound (WARP-safe).
//
// Per tile descriptor, 64 u32 words (f32 words are bit patterns):
//   0 mode  1 n  2 node_count  3 node_offset  4 stencil_offset  5 out_offset  6 vertex_count
//   7 href (tile reference height)  8 radius + href  9 sea - href  12 detail_amp  13 hills_amp
//   14 detail_oct  15 hills_oct  16 dataset_oct  18 dataset_cap
//   20.. u64 seeds as (lo, hi) pairs: 0 detail, 1 hills, 2..7 dataset octaves, 8..11 shape.
//
// Noise coordinates arrive as double-single pairs (hi + lo, about 48 bits) that the CPU forms in
// f64 (`d * f`), so the lattice cell and the position inside it keep their precision at the
// finest octave (an f32 direction alone moves the sample by up to 0.4 m on an Earth-sized
// planet). The octave scale is a power of two, exact in f32. (A GPU-side Dekker product was tried
// and dropped: compilers fold the Veltkamp split.)

struct Node {
    dir: vec4<f32>, // xyz unit direction (f32 part), w = c0 - href (height without the GPU layers)
    p: vec4<f32>,   // x w_d (dataset: damp0), y w_h (dataset: ridge), z off
    rel: vec4<f32>, // xyz (R + href) * dir - origin (grid nodes only)
    a_hi: vec4<f32>, // noise coordinate of layer A at octave 0: d * f (f64) split into
    a_lo: vec4<f32>, //   a double-single pair (mode 0: detail; mode 1: dataset octave 0)
    b_hi: vec4<f32>, // layer B (mode 0: hills; mode 1: the district field)
    b_lo: vec4<f32>,
}
struct Sten {
    idx: vec4<u32>, // A+, A-, B+, B- node indices (within the tile)
    da: vec4<f32>,  // xyz dir(A+) - dir(A-) in f64 then rounded, w = 1 for border (orient) stencils
    db: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> descs: array<u32>;
@group(0) @binding(1) var<storage, read> nodes: array<Node>;
@group(0) @binding(2) var<storage, read> stens: array<Sten>;
@group(0) @binding(3) var<storage, read_write> heights: array<f32>;
@group(0) @binding(4) var<storage, read_write> out_pos: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read_write> out_nrm: array<vec4<f32>>;

const DW: u32 = 64u;

fn dwf(b: u32, i: u32) -> f32 {
    return bitcast<f32>(descs[b + i]);
}

fn seed_at(b: u32, k: u32) -> vec2<u32> {
    return vec2<u32>(descs[b + 20u + 2u * k], descs[b + 21u + 2u * k]);
}

// ---- u64 on vec2<u32> -------------------------------------------------------------------

fn mul32(a: u32, b: u32) -> vec2<u32> {
    let a0 = a & 0xffffu;
    let a1 = a >> 16u;
    let b0 = b & 0xffffu;
    let b1 = b >> 16u;
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 16u) + (p01 & 0xffffu) + (p10 & 0xffffu);
    let lo = (p00 & 0xffffu) | (mid << 16u);
    let hi = p11 + (p01 >> 16u) + (p10 >> 16u) + (mid >> 16u);
    return vec2<u32>(lo, hi);
}

fn mul64(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let p = mul32(a.x, b.x);
    return vec2<u32>(p.x, p.y + a.x * b.y + a.y * b.x);
}

fn add64(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let lo = a.x + b.x;
    // Carry as `a.x > ~b.x`, not `lo < a.x`: FXC (the compiler of the hosted Windows runners and the
    // software-adapter default) folds `(x + 1 + K) < (x + 1)` to false, assuming the unsigned add never wraps.
    let carry = select(0u, 1u, a.x > ~b.x);
    return vec2<u32>(lo, a.y + b.y + carry);
}

fn shr64(a: vec2<u32>, n: u32) -> vec2<u32> {
    return vec2<u32>((a.x >> n) | (a.y << (32u - n)), a.y >> n);
}

fn splitmix(z: vec2<u32>) -> vec2<u32> {
    var x = add64(z, vec2<u32>(0x7F4A7C15u, 0x9E3779B9u));
    x = mul64(x ^ shr64(x, 30u), vec2<u32>(0x1CE4E5B9u, 0xBF58476Du));
    x = mul64(x ^ shr64(x, 27u), vec2<u32>(0x133111EBu, 0x94D049BBu));
    return x ^ shr64(x, 31u);
}

// i32 lattice coordinate as the sign-extended u64 of `ix as u64`.
fn ext(i: i32) -> vec2<u32> {
    return vec2<u32>(bitcast<u32>(i), select(0u, 0xffffffffu, i < 0));
}

// Top 24 bits of the hash scaled into [0, 1) (the CPU takes the top 53).
fn unit24(h: vec2<u32>) -> f32 {
    return f32(h.y >> 8u) * (1.0 / 16777216.0);
}

fn fade(t: f32) -> f32 {
    return t * t * (3.0 - 2.0 * t);
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    return a + (b - a) * t;
}

// ---- engine value noise (`value_noise_3d`: hash3 = four nested splitmix rounds) ---------

fn corner_x(seed: vec2<u32>, ex: vec2<u32>, ey_z: vec2<u32>) -> f32 {
    return unit24(splitmix(seed ^ splitmix(ex ^ ey_z)));
}

struct DS {
    hi: vec3<f32>,
    lo: vec3<f32>,
}

fn ds_times(c: DS, k: f32) -> DS {
    return DS(c.hi * k, c.lo * k);
}

// Lattice cell and position inside it of a double-single coordinate, per component.
struct Cell {
    i: vec3<i32>,
    t: vec3<f32>,
}

fn cell_of(c: DS) -> Cell {
    var f = floor(c.hi);
    var fr = (c.hi - f) + c.lo;
    let up = fr >= vec3<f32>(1.0);
    let dn = fr < vec3<f32>(0.0);
    f = f + select(vec3<f32>(0.0), vec3<f32>(1.0), up) - select(vec3<f32>(0.0), vec3<f32>(1.0), dn);
    fr = fr - select(vec3<f32>(0.0), vec3<f32>(1.0), up) + select(vec3<f32>(0.0), vec3<f32>(1.0), dn);
    return Cell(vec3<i32>(f), vec3<f32>(fade(fr.x), fade(fr.y), fade(fr.z)));
}

fn value_noise(seed: vec2<u32>, c: DS) -> f32 {
    let cl = cell_of(c);
    let ix = cl.i.x;
    let iy = cl.i.y;
    let iz = cl.i.z;
    let t = cl.t;
    let ex0 = ext(ix);
    let ex1 = ext(ix + 1);
    let ey0 = ext(iy);
    let ey1 = ext(iy + 1);
    let sz0 = splitmix(ext(iz));
    let sz1 = splitmix(ext(iz + 1));
    let s00 = splitmix(ey0 ^ sz0);
    let s10 = splitmix(ey1 ^ sz0);
    let s01 = splitmix(ey0 ^ sz1);
    let s11 = splitmix(ey1 ^ sz1);
    let c000 = corner_x(seed, ex0, s00);
    let c100 = corner_x(seed, ex1, s00);
    let c010 = corner_x(seed, ex0, s10);
    let c110 = corner_x(seed, ex1, s10);
    let c001 = corner_x(seed, ex0, s01);
    let c101 = corner_x(seed, ex1, s01);
    let c011 = corner_x(seed, ex0, s11);
    let c111 = corner_x(seed, ex1, s11);
    let x00 = lerp(c000, c100, t.x);
    let x10 = lerp(c010, c110, t.x);
    let x01 = lerp(c001, c101, t.x);
    let x11 = lerp(c011, c111, t.x);
    return lerp(lerp(x00, x10, t.y), lerp(x01, x11, t.y), t.z);
}

// `fbm_3d`: octave o uses seed splitmix(seed ^ o), frequency 2^o, amplitude 2^-o, normalised.
fn fbm(seed: vec2<u32>, c: DS, octaves: u32) -> f32 {
    var sum = 0.0;
    var norm = 0.0;
    var freq = 1.0;
    var amp = 1.0;
    for (var o = 0u; o < octaves; o = o + 1u) {
        sum = sum + amp * value_noise(splitmix(seed ^ vec2<u32>(o, 0u)), ds_times(c, freq));
        norm = norm + amp;
        freq = freq * 2.0;
        amp = amp * 0.5;
    }
    return sum / max(norm, 1.0e-6);
}

// ---- single-round lattice hash noise (`fast_noise_3d`, dataset detail) ------------------

fn lattice(sd: vec2<u32>, ix: vec2<u32>, iy: vec2<u32>, iz: vec2<u32>) -> f32 {
    let h = splitmix(
        sd ^ mul64(ix, vec2<u32>(0x7F4A7C15u, 0x9E3779B9u))
            ^ mul64(iy, vec2<u32>(0x27D4EB4Fu, 0xC2B2AE3Du))
            ^ mul64(iz, vec2<u32>(0x9E3779F9u, 0x165667B1u)),
    );
    return unit24(h);
}

fn fast_noise(sd: vec2<u32>, c: DS) -> f32 {
    let cl = cell_of(c);
    let ix = cl.i.x;
    let iy = cl.i.y;
    let iz = cl.i.z;
    let t = cl.t;
    let ex0 = ext(ix);
    let ex1 = ext(ix + 1);
    let ey0 = ext(iy);
    let ey1 = ext(iy + 1);
    let ez0 = ext(iz);
    let ez1 = ext(iz + 1);
    let c000 = lattice(sd, ex0, ey0, ez0);
    let c100 = lattice(sd, ex1, ey0, ez0);
    let c010 = lattice(sd, ex0, ey1, ez0);
    let c110 = lattice(sd, ex1, ey1, ez0);
    let c001 = lattice(sd, ex0, ey0, ez1);
    let c101 = lattice(sd, ex1, ey0, ez1);
    let c011 = lattice(sd, ex0, ey1, ez1);
    let c111 = lattice(sd, ex1, ey1, ez1);
    let x00 = lerp(c000, c100, t.x);
    let x10 = lerp(c010, c110, t.x);
    let x01 = lerp(c001, c101, t.x);
    let x11 = lerp(c011, c111, t.x);
    return lerp(lerp(x00, x10, t.y), lerp(x01, x11, t.y), t.z);
}

fn dataset_detail(b: u32, nd: Node) -> f32 {
    let damp0 = nd.p.x;
    let ridge = nd.p.y;
    if damp0 <= 0.0 {
        return 0.0;
    }
    let district = 0.45 + 0.55 * fast_noise(seed_at(b, 8u), DS(nd.b_hi.xyz, nd.b_lo.xyz));
    let damp = damp0 * district;
    if damp <= 0.0 {
        return 0.0;
    }
    let base = DS(nd.a_hi.xyz, nd.a_lo.xyz);
    let cw = ds_times(base, 0.25);
    let warp = vec3<f32>(
        fast_noise(seed_at(b, 9u), cw) - 0.5,
        fast_noise(seed_at(b, 10u), cw) - 0.5,
        fast_noise(seed_at(b, 11u), cw) - 0.5,
    );
    let oct_on = descs[b + 16u];
    var sum = 0.0;
    var amp = 0.5;
    var freq = 1.0;
    for (var o = 0u; o < 6u; o = o + 1u) {
        if o < oct_on {
            let co = ds_times(base, freq);
            let n = fast_noise(seed_at(b, 2u + o), DS(co.hi, co.lo + 1.6 * warp));
            let a = 2.0 * n - 1.0;
            let r = (0.303 - abs(a)) * 1.43;
            sum = sum + amp * (a * (1.0 - ridge) + r * ridge);
        }
        amp = amp * 0.5;
        freq = freq * 2.0;
    }
    return dwf(b, 18u) * damp * clamp(sum, -1.0, 1.0);
}

// Pass 1: height of every node of the tile (grid nodes, then the border stencil taps).
@compute @workgroup_size(64)
fn heights_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let b = gid.y * DW;
    let i = gid.x;
    if i >= descs[b + 2u] {
        return;
    }
    let at = descs[b + 3u] + i;
    let nd = nodes[at];
    let d = nd.dir.xyz;
    var h = 0.0;
    if descs[b] == 0u {
        let cd = DS(nd.a_hi.xyz, nd.a_lo.xyz);
        let ch = DS(nd.b_hi.xyz, nd.b_lo.xyz);
        let dn = dwf(b, 12u) * (2.0 * fbm(seed_at(b, 0u), cd, descs[b + 14u]) - 1.0);
        let hl = dwf(b, 13u) * (2.0 * fbm(seed_at(b, 1u), ch, descs[b + 15u]) - 1.0);
        h = max(nd.dir.w + dn * nd.p.x + hl * nd.p.y, dwf(b, 9u)) + nd.p.z;
    } else {
        h = nd.dir.w + dataset_detail(b, nd);
    }
    heights[at] = h;
}

fn vnormalize(v: vec3<f32>) -> vec3<f32> {
    let len = length(v);
    if len > 0.0 {
        return v / len;
    }
    return vec3<f32>(0.0, 0.0, 1.0);
}

// Pass 2: normal and origin-relative position of every grid vertex. The stencil difference of
// two surface points (R + h) d is formed as (R + h_m) (d_p - d_m) + (h_p - h_m) d_p, where
// d_p - d_m was subtracted in f64 on the CPU, so no two planet-sized numbers are subtracted.
@compute @workgroup_size(64)
fn normals_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let b = gid.y * DW;
    let v = gid.x;
    if v >= descs[b + 6u] {
        return;
    }
    let noff = descs[b + 3u];
    let ooff = descs[b + 5u];
    let s = stens[descs[b + 4u] + v];
    let radius = dwf(b, 8u); // R + href
    let ap = noff + s.idx.x;
    let am = noff + s.idx.y;
    let bp = noff + s.idx.z;
    let bm = noff + s.idx.w;
    let a = (radius + heights[am]) * s.da.xyz + (heights[ap] - heights[am]) * nodes[ap].dir.xyz;
    let c = (radius + heights[bm]) * s.db.xyz + (heights[bp] - heights[bm]) * nodes[bp].dir.xyz;
    var n = vnormalize(cross(a, c));
    let g = nodes[noff + v];
    if s.da.w > 0.5 && dot(n, g.dir.xyz) < 0.0 {
        n = -n;
    }
    let h = heights[noff + v];
    out_nrm[ooff + v] = vec4<f32>(n, 0.0);
    out_pos[ooff + v] = vec4<f32>(g.rel.xyz + h * g.dir.xyz, h + dwf(b, 7u));
}
