// Atmosphere model shared by the table passes and the sky composite (plan 15-02).
//
// Single scattering with the multiple-scattering approximation, after Bruneton and Neyret,
// "Precomputed Atmospheric Scattering" (2008), with the table parameterisation and the
// multiple-scattering table of Hillaire, "A Scalable and Production Ready Sky and Atmosphere
// Rendering Technique" (2020). The code is an independent derivation from those papers.
//
// Units: kilometres for lengths (f32 keeps full precision at planet scale that way), per
// kilometre for coefficients. Radiance is scene-referred: the sun's irradiance E is
// `post.a_radii.w`; a white Lambertian surface facing the sun reads E / pi.

struct Post {
  inv_view_proj: mat4x4<f32>,
  p0: vec4<f32>, // exposure scale, bloom strength, star brightness, tonemap id
  p1: vec4<f32>, // saturation, contrast, z_near, sun disc size scale
  screen: vec4<f32>, // width, height, 1/width, 1/height
  a_planet: vec4<f32>, // xyz planet centre relative to the camera (km), w: 1 when the atmosphere is on
  a_radii: vec4<f32>, // x ground radius, y top radius (km), z sun angular radius, w sun irradiance
  a_ray: vec4<f32>, // rgb Rayleigh scattering per km, w scale height km
  a_mie: vec4<f32>, // x scattering, y absorption per km, z scale height km, w asymmetry g
  a_ozone: vec4<f32>, // rgb absorption per km, w peak height km
  a_ozone2: vec4<f32>, // x half width km, y aerial perspective distance scale, z in-scatter gain on geometry
  a_sun: vec4<f32>, // xyz unit vector towards the sun
  a_ground: vec4<f32>, // rgb ground albedo, w sea-surface wind speed (m/s)
  c0: vec4<f32>, // clouds: enabled, base km, top km, steps
  c1: vec4<f32>, // clouds: drift angle, coverage, extinction per km, gain
  x0: vec4<f32>, // auto exposure: enabled, min EV, max EV, key luminance
  x1: vec4<f32>, // auto exposure: adaptation per frame
  m0: vec4<f32>, // moon: xyz unit vector towards it, w angular radius (0: no moon)
  m1: vec4<f32>, // moon: albedo, moonlight strength, sidereal angle of the star field
  g0: vec4<f32>, // sun glare: level 0 weight, weight ratios of levels 1 to 3
  g1: vec4<f32>, // sun glare: ratios of levels 4 and 5, source luminance
  g2: vec4<f32>, // sun glare: sun uv, streaks on, level count
  r0: vec4<f32>, // ray tracing: shadows, ambient occlusion, reflections flags, frame
  r1: vec4<f32>, // ray tracing: shadow samples, ao samples, ao radius (m), bias scale
  view_proj: mat4x4<f32>,
  r2: vec4<f32>, // ray tracing: denoise on (blue-noise sampling)
  c2: vec4<f32>, // clouds: x map tilt (radians)
};
@group(0) @binding(0) var<uniform> post: Post;
@group(1) @binding(0) var trans_lut: texture_2d<f32>;
@group(1) @binding(1) var ms_lut: texture_2d<f32>;
@group(1) @binding(2) var lut_smp: sampler;
@group(1) @binding(3) var irr_lut: texture_2d<f32>;

struct FsIn { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> FsIn {
  var o: FsIn;
  let x = f32((vi << 1u) & 2u);
  let y = f32(vi & 2u);
  o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
  o.uv = vec2<f32>(x, y);
  return o;
}

const PI: f32 = 3.14159265358979;
const TRANS_W: f32 = 256.0;
const TRANS_H: f32 = 64.0;
const MS_SIZE: f32 = 32.0;

fn bot_km() -> f32 { return post.a_radii.x; }
fn top_km() -> f32 { return post.a_radii.y; }

struct MediumSample { sr: vec3<f32>, sm: f32, ext: vec3<f32> };

// Rayleigh and Mie scattering and total extinction at a height above the ground (exponential
// density profiles; ozone absorption with a tent profile).
fn sample_medium(h_km: f32) -> MediumSample {
  let h = max(h_km, 0.0);
  let dr = exp(-h / post.a_ray.w);
  let dm = exp(-h / post.a_mie.z);
  let doz = max(0.0, 1.0 - abs(h - post.a_ozone.w) / post.a_ozone2.x);
  var s: MediumSample;
  s.sr = post.a_ray.xyz * dr;
  s.sm = post.a_mie.x * dm;
  s.ext = s.sr + vec3<f32>((post.a_mie.x + post.a_mie.y) * dm) + post.a_ozone.xyz * doz;
  return s;
}

fn rayleigh_phase(c: f32) -> f32 {
  return 3.0 / (16.0 * PI) * (1.0 + c * c);
}

// Cornette-Shanks phase function.
fn mie_phase(c: f32, g: f32) -> f32 {
  let g2 = g * g;
  let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
  return k * (1.0 + c * c) / pow(max(1.0 + g2 - 2.0 * g * c, 1.0e-4), 1.5);
}

// Distance along a ray from radius r with zenith cosine mu to the top sphere.
fn dist_to_top(r: f32, mu: f32) -> f32 {
  let top = top_km();
  let disc = r * r * (mu * mu - 1.0) + top * top;
  return max(-r * mu + sqrt(max(disc, 0.0)), 0.0);
}

// Distance to the ground sphere, or -1 when the ray does not hit it.
fn dist_to_ground(r: f32, mu: f32) -> f32 {
  let bot = bot_km();
  let disc = r * r * (mu * mu - 1.0) + bot * bot;
  if (mu < 0.0 && disc >= 0.0) {
    return -r * mu - sqrt(disc);
  }
  return -1.0;
}

fn unit_to_sub(u: f32, size: f32) -> f32 {
  return (u * (size - 1.0) + 0.5) / size;
}
fn sub_to_unit(u: f32, size: f32) -> f32 {
  return (u - 0.5 / size) / (1.0 - 1.0 / size);
}

// Transmittance table coordinates (Bruneton and Neyret 2008, section 4).
fn trans_uv(r_in: f32, mu_in: f32) -> vec2<f32> {
  let bot = bot_km();
  let top = top_km();
  let r = clamp(r_in, bot, top);
  let mu = clamp(mu_in, -1.0, 1.0);
  let h = sqrt(max(top * top - bot * bot, 0.0));
  let rho = sqrt(max(r * r - bot * bot, 0.0));
  let d = dist_to_top(r, mu);
  let d_min = top - r;
  let d_max = rho + h;
  let x_mu = clamp((d - d_min) / max(d_max - d_min, 1.0e-6), 0.0, 1.0);
  let x_r = clamp(rho / h, 0.0, 1.0);
  return vec2<f32>(unit_to_sub(x_mu, TRANS_W), unit_to_sub(x_r, TRANS_H));
}

fn trans_lookup(r: f32, mu: f32) -> vec3<f32> {
  return textureSampleLevel(trans_lut, lut_smp, trans_uv(r, mu), 0.0).rgb;
}

fn ms_lookup(mu_s: f32, r_in: f32) -> vec3<f32> {
  let bot = bot_km();
  let top = top_km();
  let r = clamp(r_in, bot, top);
  let uv = vec2<f32>(
    unit_to_sub(clamp(mu_s * 0.5 + 0.5, 0.0, 1.0), MS_SIZE),
    unit_to_sub(clamp((r - bot) / (top - bot), 0.0, 1.0), MS_SIZE));
  return textureSampleLevel(ms_lut, lut_smp, uv, 0.0).rgb;
}

// Sky irradiance on a horizontal plane per unit sun irradiance (plan 15-03), by sun zenith cosine
// and radius.
fn irr_lookup(mu_s: f32, r_in: f32) -> vec3<f32> {
  let bot = bot_km();
  let top = top_km();
  let r = clamp(r_in, bot, top);
  let uv = vec2<f32>(
    unit_to_sub(clamp(mu_s * 0.5 + 0.5, 0.0, 1.0), MS_SIZE),
    unit_to_sub(clamp((r - bot) / (top - bot), 0.0, 1.0), MS_SIZE));
  return textureSampleLevel(irr_lut, lut_smp, uv, 0.0).rgb;
}

// Fraction of the sun's disc above the horizon seen from radius r with the sun at zenith cosine
// mu_s. The edge is as wide as the sun's angular size, which is the physical penumbra and what
// softens the terminator.
fn sun_visibility(r: f32, mu_s: f32) -> f32 {
  let bot = bot_km();
  let sh = bot / max(r, bot);
  let cos_h = -sqrt(max(1.0 - sh * sh, 0.0));
  let delta = max(post.a_radii.z * sh, 1.0e-4);
  return smoothstep(cos_h - delta, cos_h + delta, mu_s);
}
