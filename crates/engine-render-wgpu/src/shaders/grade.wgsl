// Finishing grade (Phase 27, GRADE-01): a 3D colour LUT on the display-encoded colour and a
// vignette in linear light. CPU reference: `engine_render::GradeSettings::apply`. The LUT is
// always sampled (a 1x1x1 dummy when none is set) and selected by a uniform flag, so there is no
// conditional texture tap.

struct GradeU {
  p: vec4<f32>,   // x lut strength, y vignette strength, z vignette radius, w lut on (0/1)
  q: vec4<f32>,   // x lut size, y grain amplitude, z chromatic aberration, w grain seed
};
@group(0) @binding(0) var<uniform> u: GradeU;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var lut: texture_3d<f32>;
@group(0) @binding(3) var smp: sampler;

struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
  return o;
}

fn to_srgb(v: vec3<f32>) -> vec3<f32> {
  let c = clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));
  let lo = c * 12.92;
  let hi = 1.055 * pow(max(c, vec3<f32>(0.0031308)), vec3<f32>(1.0 / 2.4)) - 0.055;
  return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn from_srgb(v: vec3<f32>) -> vec3<f32> {
  let lo = v / 12.92;
  let hi = pow((max(v, vec3<f32>(0.04045)) + 0.055) / 1.055, vec3<f32>(2.4));
  return select(hi, lo, v <= vec3<f32>(0.04045));
}

// Grain noise: CPU reference `engine_render::grain_noise` (wrapping u32 integer arithmetic).
fn grain_hash(v0: u32) -> u32 {
  var v = v0;
  v = v ^ (v >> 16u);
  v = v * 0x7feb352du;
  v = v ^ (v >> 15u);
  v = v * 0x846ca68bu;
  return v ^ (v >> 16u);
}

fn grain_noise(x: u32, y: u32, seed: u32) -> f32 {
  let h1 = grain_hash(x + y * 0x9e3779b1u + seed * 0x85ebca6bu);
  let h2 = grain_hash(h1 ^ 0x68e31da4u);
  return f32(h1 >> 8u) / 16777216.0 + f32(h2 >> 8u) / 16777216.0 - 1.0;
}

fn tap(p: vec2<i32>) -> vec3<f32> {
  let d = vec2<i32>(textureDimensions(src));
  return textureLoad(src, clamp(p, vec2<i32>(0), d - vec2<i32>(1)), 0).rgb;
}

fn bilinear(p: vec2<f32>) -> vec3<f32> {
  let f = p - vec2<f32>(0.5);
  let f0 = floor(f);
  let t = f - f0;
  let i0 = vec2<i32>(f0);
  let top = tap(i0) + (tap(i0 + vec2<i32>(1, 0)) - tap(i0)) * t.x;
  let bottom = tap(i0 + vec2<i32>(0, 1)) + (tap(i0 + vec2<i32>(1, 1)) - tap(i0 + vec2<i32>(0, 1))) * t.x;
  return top + (bottom - top) * t.y;
}

@fragment fn fs_grade(i: VsOut) -> @location(0) vec4<f32> {
  var lin = textureLoad(src, vec2<i32>(i.pos.xy), 0).rgb;
  if (u.q.z > 0.0) {
    let o = (i.pos.xy - vec2<f32>(vec2<i32>(textureDimensions(src))) * 0.5) * u.q.z;
    lin = vec3<f32>(bilinear(i.pos.xy + o).r, lin.g, bilinear(i.pos.xy - o).b);
  }
  let enc = to_srgb(lin);
  let n = u.q.x;
  let uvw = enc * ((n - 1.0) / n) + vec3<f32>(0.5 / n);
  let g = textureSampleLevel(lut, smp, uvw, 0.0).rgb;
  let graded = from_srgb(enc + (g - enc) * u.p.x);
  var c = select(lin, graded, u.p.w > 0.5);
  let d = (i.uv - vec2<f32>(0.5)) * 2.0;
  let dist = length(d) / 1.41421356;
  let t = clamp((dist - u.p.z) / max(1.0 - u.p.z, 1.0e-4), 0.0, 1.0);
  let m = 1.0 - u.p.y * t * t * (3.0 - 2.0 * t);
  var fin = c * m;
  if (u.q.y > 0.0) {
    let p = vec2<u32>(i.pos.xy);
    fin = fin * max(1.0 + u.q.y * grain_noise(p.x, p.y, u32(u.q.w)), 0.0);
  }
  return vec4<f32>(fin, 1.0);
}
