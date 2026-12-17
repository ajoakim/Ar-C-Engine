// Screen-space reflections (v1.22): a depth ray march of the lit HDR image. CPU reference:
// `engine_render::ScreenSpaceReflections::apply_image` (same step layout, Bayer offset, bisection
// and fades). The fourth G-buffer channel carries `pack_surface(roughness, weight)` (negative, so
// the sky composite ignores it); the sky probe's term that the lit pass already added is replaced
// where a ray hits, never added to. The depth is the reversed-Z infinite-far buffer: z = z_near / d.

struct SsrU {
  view_proj: mat4x4<f32>,
  inv_view_proj: mat4x4<f32>,
  screen: vec4<f32>, // width, height, z_near, ibl intensity
  p: vec4<f32>,      // intensity, max distance (m), thickness (m), max roughness
};
@group(0) @binding(0) var<uniform> u: SsrU;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var gbuf: texture_2d<f32>;
@group(0) @binding(4) var<storage, read> ibl: array<vec4<f32>>;

const MAX_STEPS: f32 = 48.0;
const STRIDE_PX: f32 = 4.0;
const REFINE: i32 = 5;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

// ---- the sky probe (the lit shader's `ibl_specular`) ----------------------------------------
fn ibl_level_res(l: u32) -> i32 {
  if (l < 2u) { return 32; }
  if (l == 2u) { return 16; }
  if (l == 3u) { return 8; }
  return 4;
}
fn ibl_level_offset(l: u32) -> u32 {
  if (l == 0u) { return 0u; }
  if (l == 1u) { return 1024u; }
  if (l == 2u) { return 2048u; }
  if (l == 3u) { return 2304u; }
  return 2368u;
}
fn ibl_texel(l: u32, i0: i32, j0: i32) -> vec3<f32> {
  let n = ibl_level_res(l);
  var i = i0;
  var j = j0;
  if (i < 0) {
    i = -1 - i;
    j = n - 1 - j;
  } else if (i >= n) {
    i = 2 * n - 1 - i;
    j = n - 1 - j;
  }
  if (j < 0) {
    j = -1 - j;
    i = n - 1 - i;
  } else if (j >= n) {
    j = 2 * n - 1 - j;
    i = n - 1 - i;
  }
  i = clamp(i, 0, n - 1);
  j = clamp(j, 0, n - 1);
  return ibl[9u + ibl_level_offset(l) + u32(j * n + i)].xyz;
}
fn ibl_sample(l: u32, d: vec3<f32>) -> vec3<f32> {
  let s = abs(d.x) + abs(d.y) + abs(d.z);
  let x = d.x / s;
  let z = d.z / s;
  var a = x;
  var b = z;
  if (d.y < 0.0) {
    a = (1.0 - abs(z)) * select(-1.0, 1.0, x >= 0.0);
    b = (1.0 - abs(x)) * select(-1.0, 1.0, z >= 0.0);
  }
  let nf = f32(ibl_level_res(l));
  let fx = (a * 0.5 + 0.5) * nf - 0.5;
  let fy = (b * 0.5 + 0.5) * nf - 0.5;
  let x0 = floor(fx);
  let y0 = floor(fy);
  let tx = fx - x0;
  let ty = fy - y0;
  let i = i32(x0);
  let j = i32(y0);
  let top = mix(ibl_texel(l, i, j), ibl_texel(l, i + 1, j), tx);
  let bottom = mix(ibl_texel(l, i, j + 1), ibl_texel(l, i + 1, j + 1), tx);
  return mix(top, bottom, ty);
}
fn ibl_specular(d: vec3<f32>, roughness: f32) -> vec3<f32> {
  let lf = clamp(roughness, 0.0, 1.0) * 4.0;
  let l0 = min(u32(floor(lf)), 3u);
  let t = lf - f32(l0);
  return mix(ibl_sample(l0, d), ibl_sample(l0 + 1u, d), t) * u.screen.w;
}

fn bayer(x: u32, y: u32) -> f32 {
  let xm = x & 3u;
  let ym = y & 3u;
  let v = ((xm ^ ym) & 1u) * 8u + (ym & 1u) * 4u + (((xm ^ ym) >> 1u) & 1u) * 2u + ((ym >> 1u) & 1u);
  return f32(v) / 16.0;
}

// One sample of the march: x = how far behind the depth the ray is (negative in front, and in
// front for ever over the sky), y = the thickness allowed there, z = 1 when on screen.
fn march_sample(t: f32, a: vec2<f32>, b: vec2<f32>, k0: f32, k1: f32, wh: vec2<f32>) -> vec3<f32> {
  let s = a + t * (b - a);
  if (s.x < 0.0 || s.y < 0.0 || s.x >= wh.x || s.y >= wh.y) {
    return vec3<f32>(0.0);
  }
  let sd = textureLoad(depth_tex, vec2<i32>(floor(s)), 0);
  if (sd <= 0.0) {
    return vec3<f32>(-1.0, 1.0, 1.0);
  }
  let scene_z = u.screen.z / sd;
  let diff = 1.0 / (k0 + t * (k1 - k0)) - scene_z;
  return vec3<f32>(diff, u.p.z + 0.02 * scene_z, 1.0);
}

@fragment fn fs_ssr(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(pos.xy);
  let c = textureLoad(src, ip, 0);
  let d = textureLoad(depth_tex, ip, 0);
  let g = textureLoad(gbuf, ip, 0);
  if (g.w > -0.999 || d <= 0.0) {
    return c;
  }
  let code = round((-g.w - 1.0) * 1024.0);
  let rough = floor(code / 32.0) / 31.0;
  let sq = code - 32.0 * floor(code / 32.0);
  let weight = (sq / 31.0) * (sq / 31.0);
  let max_r = u.p.w;
  let fade_r = 1.0 - smoothstep(0.6 * max_r, max_r, rough);
  if (fade_r <= 0.0) {
    return c;
  }
  let wh = u.screen.xy;
  let ndc = vec2<f32>((pos.x) / wh.x * 2.0 - 1.0, 1.0 - (pos.y) / wh.y * 2.0);
  let wp = u.inv_view_proj * vec4<f32>(ndc, d, 1.0);
  let p = wp.xyz / wp.w;
  let n = normalize(g.xyz);
  let v = normalize(p);
  let r = v - n * (2.0 * dot(v, n));
  if (dot(r, n) <= 0.01) {
    return c;
  }
  let p0 = p + n * (0.01 + 0.002 * length(p));
  let clip0 = u.view_proj * vec4<f32>(p0, 1.0);
  var clip1 = u.view_proj * vec4<f32>(p0 + r * u.p.y, 1.0);
  if (clip0.w <= u.screen.z) {
    return c;
  }
  if (clip1.w < u.screen.z) {
    let tt = (clip0.w - u.screen.z) / (clip0.w - clip1.w);
    clip1 = clip0 + (clip1 - clip0) * tt;
  }
  let k0 = 1.0 / clip0.w;
  let k1 = 1.0 / clip1.w;
  let a = vec2<f32>((clip0.x / clip0.w * 0.5 + 0.5) * wh.x, (0.5 - clip0.y / clip0.w * 0.5) * wh.y);
  let b = vec2<f32>((clip1.x / clip1.w * 0.5 + 0.5) * wh.x, (0.5 - clip1.y / clip1.w * 0.5) * wh.y);
  let len_px = length(b - a);
  if (len_px < 1.0) {
    return c;
  }
  let stride = max(STRIDE_PX, (len_px - 1.5) / MAX_STEPS);
  let steps = min(ceil(max((len_px - 1.5) / stride, 0.0)), MAX_STEPS);
  let jitter = bayer(u32(ip.x), u32(ip.y));
  var prev = 0.0;
  var prev_front = true;
  for (var s = 1.0; s <= steps; s = s + 1.0) {
    let t = (1.5 + stride * ((s - 1.0) + jitter)) / len_px;
    if (t >= 1.0) {
      break;
    }
    let m = march_sample(t, a, b, k0, k1, wh);
    if (m.z < 0.5) {
      break;
    }
    if (m.x <= 0.0) {
      prev = t;
      prev_front = true;
      continue;
    }
    if (!prev_front) {
      continue;
    }
    prev_front = false;
    var lo = prev;
    var hi = t;
    for (var q = 0; q < REFINE; q = q + 1) {
      let mid = 0.5 * (lo + hi);
      let mm = march_sample(mid, a, b, k0, k1, wh);
      if (mm.z > 0.5 && mm.x > 0.0) {
        hi = mid;
      } else {
        lo = mid;
      }
    }
    let fin = march_sample(hi, a, b, k0, k1, wh);
    if (fin.z < 0.5 || fin.x >= fin.y) {
      continue;
    }
    let sp = a + hi * (b - a);
    let edge = max(abs(sp.x / wh.x * 2.0 - 1.0), abs(sp.y / wh.y * 2.0 - 1.0));
    let conf = (1.0 - smoothstep(0.85, 1.0, edge)) * (1.0 - smoothstep(0.6, 1.0, hi));
    let hit_col = textureLoad(src, vec2<i32>(floor(sp)), 0).rgb;
    let probe = ibl_specular(r, rough);
    let k = u.p.x * fade_r * weight * conf;
    return vec4<f32>(max(c.rgb + k * (hit_col - probe), vec3<f32>(0.0)), c.a);
  }
  return c;
}
