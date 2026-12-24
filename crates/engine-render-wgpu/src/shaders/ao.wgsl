// Ground-truth ambient occlusion (Phase 26, ADR-0038): four fullscreen passes. The arithmetic of
// `fs_ao` and `fs_denoise` is that of `gtao_pixel` and `bilateral_pixel` in engine-render/src/ao.rs
// (the CPU reference). View space: x right, y up, z the distance along the view axis.
struct Ao {
  screen: vec4<f32>,   // width, height, 1 / width, 1 / height
  view: vec4<f32>,     // tan_x, tan_y, near, radius
  params: vec4<f32>,   // intensity, falloff_mul, falloff_add, focal pixels
  denoise: vec4<f32>,  // radius, depth sigma
};
@group(0) @binding(0) var<uniform> ao: Ao;
@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var tex_a: texture_2d<f32>;
@group(0) @binding(3) var tex_b: texture_2d<f32>;

const PI: f32 = 3.14159265358979;
const HALF_PI: f32 = 1.57079632679490;
const SLICES: u32 = 4u;
const STEPS: u32 = 6u;
const MAX_DENOISE: i32 = 3;
const FALLOFF_RANGE: f32 = 0.6;
const PIXEL_TOO_CLOSE: f32 = 1.3;
const MAX_RADIUS_PX: f32 = 160.0;

@vertex fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// Pass `ao-depth`: reverse-Z infinite-far depth to the distance along the view axis (0 = sky).
@fragment fn fs_depth(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let d = textureLoad(depth_tex, vec2<i32>(pos.xy), 0);
  return vec4<f32>(select(0.0, ao.view.z / d, d > 0.0), 0.0, 0.0, 0.0);
}

fn size_i() -> vec2<i32> {
  return vec2<i32>(i32(ao.screen.x), i32(ao.screen.y));
}
fn z_at(p: vec2<i32>) -> f32 {
  return textureLoad(tex_a, clamp(p, vec2<i32>(0), size_i() - vec2<i32>(1)), 0).x;
}
fn pos_at(p: vec2<i32>, z: f32) -> vec3<f32> {
  let nx = (f32(p.x) + 0.5) * ao.screen.z * 2.0 - 1.0;
  let ny = 1.0 - (f32(p.y) + 0.5) * ao.screen.w * 2.0;
  return vec3<f32>(nx * ao.view.x * z, ny * ao.view.y * z, z);
}
// Neighbour distance with sky counted as very far.
fn nz_at(p: vec2<i32>, zc: f32) -> f32 {
  let z = z_at(p);
  return select(z, zc + 1000.0, z <= 0.0);
}
fn normal_at(p: vec2<i32>, zc: f32, pc: vec3<f32>) -> vec3<f32> {
  let zl = nz_at(p + vec2<i32>(-1, 0), zc);
  let zr = nz_at(p + vec2<i32>(1, 0), zc);
  let zu = nz_at(p + vec2<i32>(0, -1), zc);
  let zd = nz_at(p + vec2<i32>(0, 1), zc);
  let right = abs(zr - zc) < abs(zl - zc);
  let down = abs(zd - zc) < abs(zu - zc);
  let zx = select(zl, zr, right);
  let zy = select(zu, zd, down);
  let toward = normalize(-pc);
  if (zx > zc + 500.0 || zy > zc + 500.0) {
    return toward;
  }
  let dx = select(pc - pos_at(p + vec2<i32>(-1, 0), zl), pos_at(p + vec2<i32>(1, 0), zr) - pc, right);
  let dy = select(pc - pos_at(p + vec2<i32>(0, -1), zu), pos_at(p + vec2<i32>(0, 1), zd) - pc, down);
  let c = cross(dx, dy);
  if (dot(c, c) < 1.0e-20) {
    return toward;
  }
  let n = normalize(c);
  return select(n, -n, dot(n, -pc) < 0.0);
}

// The 4x4 Bayer matrix by bit arithmetic (no array, no dynamic indexing).
fn bayer(x: u32, y: u32) -> f32 {
  let xm = x & 3u;
  let ym = y & 3u;
  let v = ((xm ^ ym) & 1u) * 8u + (ym & 1u) * 4u + (((xm ^ ym) >> 1u) & 1u) * 2u + ((ym >> 1u) & 1u);
  return f32(v) / 16.0;
}

// One side of a slice: the new horizon cosine after the sample at pixel `px + side * off`.
fn side_update(px: vec2<i32>, off: vec2<f32>, side: f32, pc: vec3<f32>, view: vec3<f32>, hc: f32, low: f32) -> f32 {
  let sp = vec2<i32>(floor(vec2<f32>(px) + side * off + vec2<f32>(0.5)));
  let sz_ok = sp.x >= 0 && sp.y >= 0 && sp.x < i32(ao.screen.x) && sp.y < i32(ao.screen.y);
  let sz = z_at(sp);
  let delta = pos_at(sp, sz) - pc;
  let len = max(length(delta), 1.0e-6);
  let shc = dot(delta, view) / len;
  let w = clamp(len * ao.params.y + ao.params.z, 0.0, 1.0);
  let cand = max(hc, low + (shc - low) * w);
  return select(hc, cand, sz_ok && sz > 0.0);
}

// Pass `ao`: the horizon integral, visibility in [0, 1] (1 = unoccluded, sky included).
@fragment fn fs_ao(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let px = vec2<i32>(pos.xy);
  let zc = z_at(px);
  if (zc <= 0.0) {
    return vec4<f32>(1.0, 0.0, 0.0, 0.0);
  }
  let pc = pos_at(px, zc);
  let n = normal_at(px, zc, pc);
  let view = normalize(-pc);
  let radius = ao.view.w;
  let radius_px = min(radius * ao.params.w / zc, MAX_RADIUS_PX);
  if (radius_px < 1.5) {
    return vec4<f32>(1.0, 0.0, 0.0, 0.0);
  }
  let ux = u32(px.x);
  let uy = u32(px.y);
  let noise_slice = bayer(ux, uy);
  let noise_sample = bayer(ux + 1u, uy + 2u);
  let min_s = PIXEL_TOO_CLOSE / radius_px;
  var visibility = 0.0;
  for (var slice = 0u; slice < SLICES; slice = slice + 1u) {
    let phi = (f32(slice) + noise_slice) * PI / f32(SLICES);
    let sin_p = sin(phi);
    let cos_p = cos(phi);
    let omega = vec2<f32>(cos_p, -sin_p);
    let dir_v = vec3<f32>(cos_p, sin_p, 0.0);
    let ortho = dir_v - view * dot(dir_v, view);
    let axis = normalize(cross(ortho, view));
    let proj_n = n - axis * dot(n, axis);
    let proj_len = length(proj_n);
    let sign_n = select(1.0, -1.0, dot(ortho, proj_n) < 0.0);
    let cos_n = clamp(dot(proj_n, view) / max(proj_len, 1.0e-6), 0.0, 1.0);
    let n_angle = sign_n * acos(cos_n);
    let low0 = cos(n_angle + HALF_PI);
    let low1 = cos(n_angle - HALF_PI);
    var hc0 = low0;
    var hc1 = low1;
    for (var step = 0u; step < STEPS; step = step + 1u) {
      let t = (f32(step) + noise_sample) / f32(STEPS);
      let s = t * t + min_s;
      let off = omega * (s * radius_px);
      hc0 = side_update(px, off, 1.0, pc, view, hc0, low0);
      hc1 = side_update(px, off, -1.0, pc, view, hc1, low1);
    }
    let h0a = -acos(clamp(hc1, -1.0, 1.0));
    let h1a = acos(clamp(hc0, -1.0, 1.0));
    let h0 = n_angle + clamp(h0a - n_angle, -HALF_PI, HALF_PI);
    let h1 = n_angle + clamp(h1a - n_angle, -HALF_PI, HALF_PI);
    let arc0 = (cos_n + 2.0 * h0 * sin(n_angle) - cos(2.0 * h0 - n_angle)) * 0.25;
    let arc1 = (cos_n + 2.0 * h1 * sin(n_angle) - cos(2.0 * h1 - n_angle)) * 0.25;
    visibility = visibility + proj_len * (arc0 + arc1);
  }
  return vec4<f32>(clamp(visibility / f32(SLICES), 0.0, 1.0), 0.0, 0.0, 0.0);
}

// One denoise tap: (visibility * weight, weight) of the pixel at offset `d`.
fn tap(px: vec2<i32>, d: vec2<i32>, zc: f32, r: i32) -> vec2<f32> {
  // A tap outside the radius has weight 0: skip its two loads (r is uniform, so the branch is
  // too). The sums are the same numbers, the 49 unrolled taps cost only the radius in use.
  if (abs(d.x) > r || abs(d.y) > r) {
    return vec2<f32>(0.0);
  }
  let q = clamp(px + d, vec2<i32>(0), size_i() - vec2<i32>(1));
  let v = textureLoad(tex_a, q, 0).x;
  let z = textureLoad(tex_b, q, 0).x;
  let w0 = select(0.0, max(1.0 - abs(z - zc) / (ao.denoise.y * zc), 0.0), z > 0.0);
  return vec2<f32>(v * w0, w0);
}

// Pass `ao-denoise`: tex_a = raw visibility, tex_b = distance image. Depth-aware box filter.
@fragment fn fs_denoise(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let px = vec2<i32>(pos.xy);
  let centre = textureLoad(tex_a, px, 0).x;
  let zc = textureLoad(tex_b, px, 0).x;
  if (zc <= 0.0) {
    return vec4<f32>(centre, 0.0, 0.0, 0.0);
  }
  let r = i32(ao.denoise.x);
  var acc = vec2<f32>(0.0);
  // TAPS (unrolled by the host: WARP's compiler rejects the nested loop around the loads)
  let sum = acc.x;
  let wsum = acc.y;
  return vec4<f32>(select(centre, sum / max(wsum, 1.0e-20), wsum > 0.0), 0.0, 0.0, 0.0);
}

// Pass `ao-apply`: multiply the lit colour by visibility^intensity (multiply blend target).
@fragment fn fs_apply(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let a = textureLoad(tex_a, vec2<i32>(pos.xy), 0).x;
  let f = pow(max(a, 1.0e-3), ao.params.x);
  return vec4<f32>(f, f, f, 1.0);
}
