// Shared by the compute atmosphere kernels (ADR-0042). CPU twin: engine_render::atmosphere_ref
// (the same quadrature). Kilometres and per-kilometre coefficients; table texel (x, y) of a
// w x h table is element y * w + x.

struct Params {
  radii: vec4<f32>,   // bot, top, sun angular radius, sun irradiance
  ray: vec4<f32>,     // rgb Rayleigh per km, scale height km
  mie: vec4<f32>,     // scattering, absorption per km, scale height km, g
  oz: vec4<f32>,      // rgb ozone absorption per km, peak height km
  oz2: vec4<f32>,     // x half width km
  sun: vec4<f32>,
  ground: vec4<f32>,  // rgb ground albedo
  view: vec4<f32>,    // sky-view: camera radius km, sun zenith cosine
};
@group(0) @binding(0) var<uniform> P: Params;

const PI: f32 = 3.14159265358979;
const TRANS_W: u32 = 256u;
const TRANS_H: u32 = 64u;
const MS_N: u32 = 32u;

struct Medium { sr: vec3<f32>, sm: f32, ext: vec3<f32> };

fn medium_at(h_km: f32) -> Medium {
  let h = max(h_km, 0.0);
  let dr = exp(-h / P.ray.w);
  let dm = exp(-h / P.mie.z);
  let doz = max(0.0, 1.0 - abs(h - P.oz.w) / P.oz2.x);
  var s: Medium;
  s.sr = P.ray.xyz * dr;
  s.sm = P.mie.x * dm;
  s.ext = s.sr + vec3<f32>((P.mie.x + P.mie.y) * dm) + P.oz.xyz * doz;
  return s;
}

fn dist_top(r: f32, mu: f32) -> f32 {
  let top = P.radii.y;
  let disc = r * r * (mu * mu - 1.0) + top * top;
  return max(-r * mu + sqrt(max(disc, 0.0)), 0.0);
}

fn dist_ground(r: f32, mu: f32) -> f32 {
  let bot = P.radii.x;
  let disc = r * r * (mu * mu - 1.0) + bot * bot;
  if (mu < 0.0 && disc >= 0.0) {
    return -r * mu - sqrt(disc);
  }
  return -1.0;
}

fn sun_vis(r: f32, mu_s: f32) -> f32 {
  let bot = P.radii.x;
  let sh = bot / max(r, bot);
  let cos_h = -sqrt(max(1.0 - sh * sh, 0.0));
  let delta = max(P.radii.z * sh, 1.0e-4);
  return smoothstep(cos_h - delta, cos_h + delta, mu_s);
}

fn pack_texel(c: vec3<f32>) -> vec2<u32> {
  return vec2<u32>(pack2x16float(vec2<f32>(c.x, c.y)), pack2x16float(vec2<f32>(c.z, 1.0)));
}
