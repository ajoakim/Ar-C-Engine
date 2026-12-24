// Water plane (Phase 87, ADR-0103): the CPU twin is engine_render::water_shade. A fullscreen pass
// over a copy of the composited scene colour and the scene depth. Where the view ray meets the
// horizontal plane before the scene it writes the shaded water, elsewhere it discards (the colour
// target keeps the scene). Integer texel reads only, so the taps equal the CPU ones.
struct WaterU {
  inv_vp: mat4x4<f32>,
  cam: vec4<f32>,       // camera above the plane, camera x, camera z, time
  body: vec4<f32>,      // rgb deep colour, w wave amplitude
  absorb: vec4<f32>,    // rgb per metre, w wavelength
  foam: vec4<f32>,      // foam width, foam strength, refract px, sun sharpness
  horizon: vec4<f32>,
  zenith: vec4<f32>,
  sun_dir: vec4<f32>,
  sun_col: vec4<f32>,
  screen: vec4<f32>,    // width, height, band limit (0 = off)
};
@group(0) @binding(0) var<uniform> u: WaterU;
@group(0) @binding(1) var scene_tex: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

const GRAVITY: f32 = 9.81;
const F0: f32 = 0.02;
const TAU: f32 = 6.28318530718;

// Direction angle, relative wavelength, relative amplitude (twin: WAVES).
fn wave(i: i32) -> vec3<f32> {
  if (i == 0) { return vec3<f32>(0.0, 1.0, 1.0); }
  if (i == 1) { return vec3<f32>(0.9, 0.55, 0.4); }
  if (i == 2) { return vec3<f32>(-1.7, 0.31, 0.2); }
  if (i == 3) { return vec3<f32>(2.4, 0.8, 0.5); }
  return vec3<f32>(-0.75, 0.43, 0.22);
}

// Weight of a wave of wavelength `wave_m` for a pixel that covers `fp` metres of the plane: 0 below
// two footprints, 1 above eight (twin: band_weight). 1 when the band limit is off.
fn band_weight(wave_m: f32, fp: f32) -> f32 {
  if (u.screen.z <= 0.0) { return 1.0; }
  let x = clamp((wave_m - 2.0 * fp) / max(6.0 * fp, 1.0e-6), 0.0, 1.0);
  return x * x * (3.0 - 2.0 * x);
}

fn water_normal(p: vec2<f32>, fp: f32) -> vec3<f32> {
  var d = vec2<f32>(0.0);
  for (var i = 0; i < 5; i = i + 1) {
    let w = wave(i);
    let k = TAU / (u.absorb.w * w.y);
    let band = band_weight(u.absorb.w * w.y, fp);
    let c = vec2<f32>(cos(w.x), sin(w.x));
    let phase = k * dot(c, p) - sqrt(GRAVITY * k) * u.cam.w;
    d = d + c * (u.body.w * w.z * band * k * cos(phase));
  }
  return normalize(vec3<f32>(-d.x, 1.0, -d.y));
}

fn view_ray(ip: vec2<i32>) -> vec3<f32> {
  let uv = (vec2<f32>(ip) + vec2<f32>(0.5)) / u.screen.xy;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let p = u.inv_vp * vec4<f32>(ndc, 1.0, 1.0);
  return normalize(p.xyz / p.w);
}

// Distance along the view ray to the scene at texel `ip` (infinity for the sky).
fn scene_dist(ip: vec2<i32>, dir: vec3<f32>) -> f32 {
  let depth = textureLoad(depth_tex, ip, 0);
  if (depth <= 0.0) { return 1.0e30; }
  let uv = (vec2<f32>(ip) + vec2<f32>(0.5)) / u.screen.xy;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let p = u.inv_vp * vec4<f32>(ndc, depth, 1.0);
  return length(p.xyz / p.w);
}

fn reflection(r: vec3<f32>) -> vec3<f32> {
  let sky = mix(u.horizon.xyz, u.zenith.xyz, sqrt(clamp(r.y, 0.0, 1.0)));
  let glint = pow(max(dot(r, normalize(u.sun_dir.xyz)), 0.0), u.foam.w);
  return sky + u.sun_col.xyz * glint;
}

// Size of a pixel on the plane in metres (twin: water_footprint); 0 when the band limit is off.
fn footprint(ip: vec2<i32>, dir: vec3<f32>) -> f32 {
  if (u.screen.z <= 0.0) { return 0.0; }
  let dx = view_ray(ip + vec2<i32>(1, 0));
  let dy = view_ray(ip + vec2<i32>(0, 1));
  let a = dir.xz * (u.cam.x / max(-dir.y, 1.0e-4));
  let b = dx.xz * (u.cam.x / max(-dx.y, 1.0e-4));
  let c = dy.xz * (u.cam.x / max(-dy.y, 1.0e-4));
  return max(length(b - a), length(c - a));
}

@fragment fn fs_water(i: VsOut) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let dir = view_ray(ip);
  let sd = scene_dist(ip, dir);
  if (u.cam.x <= 0.0 || dir.y >= 0.0) { discard; }
  let t = u.cam.x / -dir.y;
  if (t >= sd) { discard; }
  let p = vec2<f32>(u.cam.y + dir.x * t, u.cam.z + dir.z * t);
  let n = water_normal(p, footprint(ip, dir));
  let cos_i = clamp(-dot(dir, n), 0.0, 1.0);
  let fresnel = F0 + (1.0 - F0) * pow(1.0 - cos_i, 5.0);
  var r = dir - 2.0 * dot(dir, n) * n;
  r.y = max(abs(r.y), 0.01);
  let refl = reflection(normalize(r));
  // Refracted tap, kept inside the target; one in front of the plane is replaced by the centre.
  let off = vec2<i32>(round(vec2<f32>(n.x, n.z) * u.foam.z * 2.0));
  let size = vec2<i32>(u.screen.xy);
  let op = clamp(ip + off, vec2<i32>(0), size - vec2<i32>(1));
  let od = scene_dist(op, view_ray(op));
  var tap_p = ip;
  var tap_d = sd;
  if (od > t) { tap_p = op; tap_d = od; }
  let depth = max((tap_d - t) * -dir.y, 0.0);
  let trans = exp(-u.absorb.xyz * depth);
  let refr = textureLoad(scene_tex, tap_p, 0).xyz * trans + u.body.xyz * (vec3<f32>(1.0) - trans);
  var foam = 0.0;
  if (u.foam.x > 0.0) {
    let shore = max((sd - t) * -dir.y, 0.0);
    let edge = clamp(1.0 - shore / u.foam.x, 0.0, 1.0);
    foam = u.foam.y * edge * edge * (3.0 - 2.0 * edge);
  }
  return vec4<f32>(refr * (1.0 - fresnel) + refl * fresnel + vec3<f32>(foam), 1.0);
}
