// Post-processing passes (plans 15-01, 15-02): sky/space/atmosphere composite, bloom chain,
// tone-map composite. Prepended with atmosphere.wgsl (the Post uniform, the tables, FsIn, vs_full).
//
// All passes draw one full-screen triangle. Scene-referred units: a white Lambertian surface
// facing the sun reads about 1.0 before exposure.
//
// Bloom: 13-tap downsample and 3x3 tent upsample (Jimenez, SIGGRAPH 2014 Advances in Real-Time
// Rendering course), Karis-style luminance weighting on the first level against fireflies.
// Tone curve: Narkowicz fit of the ACES filmic curve.

@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var aux: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var depth_tex: texture_depth_2d;
@group(0) @binding(5) var gbuf: texture_2d<f32>;

fn pcg(v: u32) -> u32 {
  let s = v * 747796405u + 2891336453u;
  let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
  return (w >> 22u) ^ w;
}
fn hash3(p: vec3<i32>) -> u32 {
  return pcg(u32(p.x) + pcg(u32(p.y) + pcg(u32(p.z))));
}
fn u01(h: u32) -> f32 {
  return f32(h >> 8u) * (1.0 / 16777216.0);
}

// World direction of a pixel (camera-relative space, the camera sits at the origin).
fn pixel_dir(uv: vec2<f32>) -> vec3<f32> {
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let p = post.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
  return normalize(p.xyz / p.w);
}

// Procedural star field (unrolled: the software-adapter shader compiler crashes on loops here): point stars in cells of the unit direction sphere. Brightness follows a
// steep power law (few bright stars), colour a rough temperature range, and each star is a
// Gaussian of about 0.6 pixel so it does not alias when the view moves.
fn star_cell(c: vec3<i32>, d: vec3<f32>, ang_px: f32) -> vec3<f32> {
  let h = hash3(c);
  let h1 = pcg(h ^ 0x9e3779b9u);
  let h2 = pcg(h1);
  let h3 = pcg(h2);
  let h4 = pcg(h3);
  let s = vec3<f32>(c) + vec3<f32>(u01(h1), u01(h2), u01(h3));
  let sep = length(normalize(s) - d);
  let r = sep / max(ang_px, 1.0e-7);
  let w = exp(-0.5 * r * r / 0.36);
  let m = u01(h4);
  let m2 = m * m;
  let m4 = m2 * m2;
  let amp = 0.05 + 0.95 * m4 * m4 * m;
  let t = u01(pcg(h4));
  let tint = mix(vec3<f32>(1.0, 0.82, 0.62), vec3<f32>(0.70, 0.80, 1.0), t);
  // About one cell in six holds a star.
  let present = select(0.0, 1.0, u01(h) <= 0.17);
  return tint * (amp * w * present);
}

fn star_field(d: vec3<f32>, ang_px: f32) -> vec3<f32> {
  let n = 56.0;
  let base = vec3<i32>(floor(d * n));
  var acc = vec3<f32>(0.0);
  acc = acc + star_cell(base + vec3<i32>(-1, -1, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, -1, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, -1, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, 0, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, 0, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, 0, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, 1, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, 1, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, 1, -1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, -1, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, -1, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, -1, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, 0, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, 0, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, 0, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, 1, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, 1, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, 1, 0), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, -1, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, -1, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, -1, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, 0, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, 0, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, 0, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(-1, 1, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(0, 1, 1), d, ang_px);
  acc = acc + star_cell(base + vec3<i32>(1, 1, 1), d, ang_px);
  return acc;
}

struct Scat { l: vec3<f32>, t: vec3<f32> };

// Integrate in-scattering and transmittance along o + d t for t in [t_start, t_end] (km, planet
// centred). The 4 to 12 samples (by length) are spaced quadratically, dense at the end of the segment when
// `dense_end` (the near side of the tangent point) and at its start otherwise, so a limb ray
// from orbit resolves the thin dense layer around its closest approach to the ground.
fn march(o: vec3<f32>, d: vec3<f32>, t_start: f32, t_end: f32, dense_end: bool, cos_vs: f32) -> Scat {
  var res: Scat;
  res.l = vec3<f32>(0.0);
  res.t = vec3<f32>(1.0);
  let len = t_end - t_start;
  if (len <= 1.0e-5) {
    return res;
  }
  let sun = post.a_sun.xyz;
  let bot = bot_km();
  let ph_r = rayleigh_phase(cos_vs);
  let ph_m = mie_phase(cos_vs, post.a_mie.w);
  // Short rays need few samples; the limb rays from orbit need the most.
  let n = clamp(ceil(len / 30.0), 4.0, 12.0);
  for (var k = 0.0; k < n; k = k + 1.0) {
    let y0 = k / n;
    let y1 = (k + 1.0) / n;
    var ta = t_start + len * y0 * y0;
    var tb = t_start + len * y1 * y1;
    if (dense_end) {
      ta = t_end - len * (1.0 - y0) * (1.0 - y0);
      tb = t_end - len * (1.0 - y1) * (1.0 - y1);
    }
    let ds = tb - ta;
    let p = o + d * (0.5 * (ta + tb));
    let r = length(p);
    let m = sample_medium(r - bot);
    let step_t = exp(-m.ext * ds);
    let mus = dot(p, sun) / r;
    let tsun = trans_lookup(r, mus) * sun_visibility(r, mus);
    let ms = ms_lookup(mus, r);
    let s = tsun * (m.sr * ph_r + vec3<f32>(m.sm * ph_m)) + ms * (m.sr + vec3<f32>(m.sm));
    let integ = (vec3<f32>(1.0) - step_t) / max(m.ext, vec3<f32>(1.0e-9));
    res.l = res.l + res.t * s * integ;
    res.t = res.t * step_t;
  }
  return res;
}

// In-scattering and transmittance of the atmosphere between the camera and the distance t_max
// (km) along d; the segment starts where the ray enters the atmosphere.
fn atmosphere_ray(o: vec3<f32>, d: vec3<f32>, t_max: f32) -> Scat {
  var none: Scat;
  none.l = vec3<f32>(0.0);
  none.t = vec3<f32>(1.0);
  let top = top_km();
  let r0 = length(o);
  let mu0 = dot(o, d) / r0;
  let disc = r0 * r0 * (mu0 * mu0 - 1.0) + top * top;
  if (disc <= 0.0) {
    return none;
  }
  let sq = sqrt(disc);
  var t0 = 0.0;
  if (r0 > top) {
    if (mu0 >= 0.0) {
      return none;
    }
    t0 = -r0 * mu0 - sq;
  }
  var t1 = min(t_max, -r0 * mu0 + sq);
  if (t1 <= t0) {
    return none;
  }
  // The closest approach to the planet centre splits the segment: samples gather there.
  let tc = clamp(-r0 * mu0, t0, t1);
  let cos_vs = dot(d, post.a_sun.xyz);
  let a = march(o, d, t0, tc, true, cos_vs);
  let b = march(o, d, tc, t1, false, cos_vs);
  var res: Scat;
  res.l = (a.l + a.t * b.l) * post.a_radii.w;
  res.t = a.t * b.t;
  return res;
}

// Light a surface pixel from the atmosphere (plan 15-03): the sun's irradiance at the point is
// attenuated by the transmittance table along the sun direction (extinction and reddening, the
// sun's angular size giving the penumbra at the terminator), the sky adds the irradiance table
// (blue by day, dim at night but not zero in twilight), and a little ground bounce fills the
// lower hemisphere. `albedo` is the unlit surface colour, `n` the shading normal, `pos` the
// planet-centred position (km) and `d` the view ray. Water adds Fresnel reflection of the sky
// radiance along the mirror ray and a sun glint from the Cox-Munk slope distribution (Cox and
// Munk, "Measurement of the roughness of the sea surface from photographs of the sun's glitter",
// 1954: isotropic Gaussian slopes with variance 0.003 + 0.00512 W for wind speed W).
const LAND_SATURATION: f32 = 1.45;
const LAND_GAIN: f32 = 0.82;
fn light_surface(albedo: vec3<f32>, n_in: vec3<f32>, water: bool, rough: f32, pos: vec3<f32>, d: vec3<f32>, foot: f32) -> vec3<f32> {
  let bot = bot_km();
  let r = max(length(pos), bot);
  let up = pos / max(length(pos), 1.0e-3);
  let sun = post.a_sun.xyz;
  var n = normalize(n_in);
  var relief = 1.0;
  if (!water && rough > 0.04) {
    // Relief seen from far away (plan 15-05): below the mesh resolution and above the fragment
    // detail, the ground's roughness class tilts the normal by the gradient of a few octaves of
    // value noise (2 to 20 km), so ridges catch and lose the sun coherently, and shades the
    // albedo a little where the noise is low (valleys). Faded out when a pixel spans more than
    // the feature, and in when the pixel is large enough that the fragment detail is gone.
    let fr = smoothstep(0.02, 0.15, foot) * (1.0 - smoothstep(1.5, 5.0, foot));
    if (fr > 0.01) {
      let q = pos * 0.07;
      let e = 0.08;
      // Each octave fades out once its wavelength (14 km and 4.6 km) spans fewer than a few
      // pixels: a feature that small is aliased noise (hard specks), not relief.
      let w1 = smoothstep(2.0 * foot, 6.0 * foot, 14.3);
      let w2 = 0.5 * smoothstep(2.0 * foot, 6.0 * foot, 4.6);
      let f0 = w1 * vn3(q, 71u) + w2 * vn3(q * 3.1 + vec3<f32>(4.0), 73u);
      let gx = w1 * vn3(q + vec3<f32>(e, 0.0, 0.0), 71u) + w2 * vn3((q + vec3<f32>(e, 0.0, 0.0)) * 3.1 + vec3<f32>(4.0), 73u) - f0;
      let gy = w1 * vn3(q + vec3<f32>(0.0, e, 0.0), 71u) + w2 * vn3((q + vec3<f32>(0.0, e, 0.0)) * 3.1 + vec3<f32>(4.0), 73u) - f0;
      let gz = w1 * vn3(q + vec3<f32>(0.0, 0.0, e), 71u) + w2 * vn3((q + vec3<f32>(0.0, 0.0, e)) * 3.1 + vec3<f32>(4.0), 73u) - f0;
      let g = vec3<f32>(gx, gy, gz) / e;
      let tg = g - n * dot(g, n);
      n = normalize(n - tg * (0.4 * rough * fr));
      relief = 1.0 + 0.8 * rough * fr * (f0 * (1.0 / 1.5) - 0.5 * (w1 + w2) / 1.5);
    }
  }
  let mu_s = dot(up, sun);
  let e_sun = post.a_radii.w;
  var t_sun = trans_lookup(r, mu_s) * sun_visibility(r, mu_s) * cloud_shadow(pos, sun, foot);
  if (post.r0.x > 0.5) {
    t_sun = t_sun * g_rt.x;
  }
  let ndl = max(dot(n, sun), 0.0);
  let irr = irr_lookup(mu_s, r);
  let hemi = 0.5 + 0.5 * dot(n, up);
  let e_h = t_sun * max(mu_s, 0.0) + irr;
  var incident = t_sun * ndl + irr * hemi + post.a_ground.xyz * e_h * (1.0 - hemi);
  if (post.r0.y > 0.5) {
    incident = t_sun * ndl + (irr * hemi + post.a_ground.xyz * e_h * (1.0 - hemi)) * g_rt.z;
  }
  // Starlight and airglow floor so the night side is dark, not void.
  var night = vec3<f32>(0.0035, 0.0050, 0.0095);
  if (post.m0.w > 0.0) {
    // Moonlight (ADR-0027): a faint blue-grey fill from the moon while it stands above the horizon.
    let md = post.m0.xyz;
    var moon_vis = 1.0;
    if (post.r0.x > 0.5) {
      moon_vis = g_rt.y;
    }
    night = night + vec3<f32>(0.45, 0.55, 0.8) * (moon_vis * post.m1.y * max(dot(n, md), 0.0) * smoothstep(-0.03, 0.08, dot(up, md)));
  }
  var alb = albedo;
  if (!water) {
    // Land: the dataset colours are a Blue Marble style composite (haze already baked in, pale
    // desert); deepen and saturate a little so desert reads rust and vegetation green once the
    // atmosphere has added its own haze on top.
    let l = dot(alb, vec3<f32>(0.2126, 0.7152, 0.0722));
    alb = max(vec3<f32>(l) + (alb - vec3<f32>(l)) * LAND_SATURATION, vec3<f32>(0.0)) * LAND_GAIN * relief;
    // Desert reads salmon and rust in photographs, not yellow: warm the sandy pixels.
    let mx = max(alb.r, max(alb.g, alb.b));
    let sandy = smoothstep(0.08, 0.3, (alb.r - alb.b) / (mx + 0.01));
    alb = alb * mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.8, 0.62), sandy * 0.85);
  } else {
    // Sea colour (plan 15-05): the baked water colour carries the bathymetric depth ramp but only
    // as a dull blue, so shelf water (the brightest water colours) is pushed to turquoise, and a
    // very large-scale variation (plankton, sediment) tints the open ocean a little.
    let lw = dot(alb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let shelf = smoothstep(0.03, 0.07, lw);
    alb = mix(alb, vec3<f32>(0.025, 0.22, 0.24) * (0.8 + 4.0 * lw), shelf * 0.75);
    let tn = vn3(pos * 0.0011, 79u) - 0.5;
    alb = alb * (vec3<f32>(1.0) + vec3<f32>(-0.25, 0.35, 0.1) * tn * (1.0 - shelf));
    // Open ocean is a darker, deeper navy than the dataset's blue.
    alb = alb * mix(vec3<f32>(0.62, 0.6, 0.58), vec3<f32>(1.0), shelf);
  }
  var col = alb * (incident * (e_sun / PI) + night);
  if (water) {
    let v = -d;
    let nv = max(dot(n, v), 0.02);
    let f0 = 0.02;
    let fr = f0 + (1.0 - f0) * pow(1.0 - nv, 5.0);
    var rd = reflect(d, n);
    rd = normalize(rd + up * max(0.02 - dot(rd, up), 0.0));
    var sky = atmosphere_ray(pos, rd, 1.0e9).l;
    if (post.r0.z > 0.5 && g_refl.y > 0.5) {
      sky = rt_reflection(pos, rd, sky);
    }
    var glint = vec3<f32>(0.0);
    if (ndl > 0.0) {
      let h = normalize(sun + v);
      let c = max(dot(n, h), 1.0e-3);
      let t2 = (1.0 - c * c) / (c * c);
      let s2 = 0.003 + 0.00512 * post.a_ground.w;
      let s2c = 0.0007 + 0.0006 * post.a_ground.w;
      let dist = (0.72 * exp(-t2 / s2) / (PI * s2) + 0.28 * exp(-t2 / s2c) / (PI * s2c)) / (c * c * c * c);
      let fh = f0 + (1.0 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
      glint = t_sun * (e_sun * fh * dist / (4.0 * nv)) * 0.5;
    }
    col = col * (1.0 - fr) + sky * fr + glint;
  }
  return col;
}

// Cloud pass (half resolution, plan 15-05): the clouds along the pixel's ray up to the surface
// (depth) or the ground sphere, with the aerial perspective between the camera and the cloud,
// premultiplied: rgb is added over the scene and a is the transmittance of the cloud. The sky
// pass samples this bilinearly.
@fragment fn fs_clouds(i: FsIn) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let none = vec4<f32>(0.0, 0.0, 0.0, 1.0);
  if (post.a_planet.w < 0.5 || !cloud_on()) {
    return none;
  }
  // The surface depth of this half-resolution pixel is the texel (2 ip) of its 2x2 footprint:
  // picked by integer arithmetic (a float round trip of the uv lands on a neighbouring row or
  // column at some window sizes, and the march end then jumps by a pixel footprint, tens of
  // kilometres at a grazing angle: stripes), and unprojected with that texel's own centre, so
  // the ray and the depth belong together.
  let tp = clamp(ip * 2, vec2<i32>(0), vec2<i32>(post.screen.xy) - vec2<i32>(1));
  let depth = textureLoad(depth_tex, tp, 0);
  let tuv = (vec2<f32>(tp) + vec2<f32>(0.5)) * post.screen.zw;
  let d = pixel_dir(i.uv);
  let ang_px = 2.0 * length(pixel_dir(i.uv + vec2<f32>(post.screen.z, 0.0)) - d);
  let o = -post.a_planet.xyz;
  var t_end = 1.0e9;
  if (depth > 0.0) {
    let ndc = vec2<f32>(tuv.x * 2.0 - 1.0, 1.0 - tuv.y * 2.0);
    let wp = post.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    t_end = max(dot(wp.xyz / wp.w, d), 0.0) * 0.001;
  } else {
    let r0 = length(o);
    let gd = dist_to_ground(r0, dot(o, d) / r0);
    if (gd > 0.0) {
      t_end = gd;
    }
  }
  let cl = cloud_total(o, d, t_end, ang_px, ip);
  if (cl.a >= 0.9995) {
    return none;
  }
  let sc = atmosphere_ray(o, d, max(cl.dist, 0.01));
  return vec4<f32>(cl.rad * sc.t + sc.l * (1.0 - cl.a), cl.a);
}

fn apply_clouds_half(base: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
  // The march jitters its start per half-resolution pixel (interleaved gradient noise); four
  // bilinear taps one full-resolution pixel off the centre average that pattern out.
  let o = vec2<f32>(post.screen.z, post.screen.w);
  let cs = 0.25 * (textureSampleLevel(aux, smp, uv + vec2<f32>(o.x, o.y), 0.0)
    + textureSampleLevel(aux, smp, uv + vec2<f32>(-o.x, o.y), 0.0)
    + textureSampleLevel(aux, smp, uv + vec2<f32>(o.x, -o.y), 0.0)
    + textureSampleLevel(aux, smp, uv + vec2<f32>(-o.x, -o.y), 0.0));
  return base * cs.a + cs.rgb;
}

// Pass 1: sky, space and atmosphere composite. Where nothing was drawn (depth 0 under reverse-Z)
// the ray shows the sky (or black space with stars and the sun disc); where geometry was drawn
// its colour is attenuated by the atmosphere between it and the camera and the in-scattered
// light is added (aerial perspective), so one integrator covers the sky, the terrain and the
// ocean from the ground to orbit with no seam.
@fragment fn fs_sky(i: FsIn) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let scene = textureLoad(src, ip, 0);
  let depth = textureLoad(depth_tex, ip, 0);
  let d = pixel_dir(i.uv);
  let ang_px = length(pixel_dir(i.uv + vec2<f32>(post.screen.z, 0.0)) - d);
  let atmo_on = post.a_planet.w > 0.5;
  let o = -post.a_planet.xyz;
  var out = scene;
  if (depth > 0.0) {
    if (atmo_on) {
      let ndc = vec2<f32>(i.uv.x * 2.0 - 1.0, 1.0 - i.uv.y * 2.0);
      let wp = post.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
      let pv = wp.xyz / wp.w;
      let dist_km = length(pv) * 0.001 * post.a_ozone2.y;
      var surf = scene.rgb;
      let g = textureLoad(gbuf, ip, 0);
      g_pv = pv;
      if ((post.r0.x + post.r0.y + post.r0.z) > 0.5) {
        g_rt = textureLoad(rt_vis_tex, ip, 0);
        g_refl = textureLoad(rt_refl_tex, ip, 0);
      }
      if (g.w > 0.5) {
        let is_water = g.w > 1.7;
        let rough = clamp((g.w - 1.0 - select(0.0, 1.0, is_water)) / 0.45, 0.0, 1.0);
        surf = light_surface(scene.rgb, g.xyz, is_water, rough, o + pv * 0.001, d, max(dist_km * ang_px, 0.02));
      }
      let sc = atmosphere_ray(o, d, dist_km);
      var lit = surf * sc.t + sc.l * post.a_ozone2.z;
      if (cloud_on()) {
        lit = apply_clouds_half(lit, i.uv);
      }
      out = vec4<f32>(lit, scene.a);
    }
  } else {
    var col = vec3<f32>(0.0);
    var tr = vec3<f32>(1.0);
    var hits_planet = false;
    var moon_edge = 0.0;
    if (atmo_on) {
      let r0 = length(o);
      let mu0 = dot(o, d) / r0;
      let gd = dist_to_ground(r0, mu0);
      var tmax = 1.0e9;
      if (gd > 0.0) {
        tmax = gd;
        hits_planet = true;
      }
      var sc = atmosphere_ray(o, d, tmax);
      if (hits_planet) {
        // Where no geometry was drawn (the mesh ends well short of the true horizon from a low
        // camera) the ray to the ground sphere has a shorter in-scatter path than the sky just
        // above it, which left a dark row. Blend to the sky radiance over the ring just below the
        // geometric horizon (cosine units: about 0.6 degrees at the ground).
        let mu_h = -sqrt(max(1.0 - (bot_km() * bot_km()) / (r0 * r0), 0.0));
        let w = 1.0 - smoothstep(0.0, 0.01, mu_h - mu0);
        if (w > 0.0) {
          let sf = atmosphere_ray(o, d, 1.0e9);
          sc.l = mix(sc.l, sf.l, w);
          sc.t = mix(sc.t, sf.t, w);
        }
      }
      col = sc.l;
      tr = sc.t;
      let ca = dot(d, post.a_sun.xyz);
      if (!hits_planet && ca > cos(post.a_radii.z * post.p1.w * 3.0)) {
        let ang = acos(clamp(ca, -1.0, 1.0));
        let edge = 1.0 - smoothstep(post.a_radii.z * post.p1.w - 0.5 * ang_px, post.a_radii.z * post.p1.w + 0.5 * ang_px, ang);
        // Sun radiance: irradiance over the solid angle of the disc.
        let l_sun = post.a_radii.w / (PI * post.a_radii.z * post.a_radii.z);
        col = col + tr * (l_sun * edge);
      }
      if (!hits_planet && post.m0.w > 0.0) {
        // The moon (ADR-0027): a lit sphere at infinity, Lommel-Seeliger shading (flat at full
        // moon), grey albedo with soft procedural maria, seen through the atmosphere like the sun.
        let md = post.m0.xyz;
        let rm = post.m0.w;
        let cm = dot(d, md);
        if (cm > cos(rm * 2.0)) {
          let ang = acos(clamp(cm, -1.0, 1.0));
          moon_edge = 1.0 - smoothstep(rm - 0.5 * ang_px, rm + 0.5 * ang_px, ang);
          if (moon_edge > 0.0) {
            let x = (d - md * cm) / sin(rm);
            let z = sqrt(max(1.0 - dot(x, x), 0.0));
            let mn = normalize(x - md * z);
            let ndl = max(dot(mn, post.a_sun.xyz), 0.0);
            let ndv = max(z, 0.05);
            let mar = smoothstep(0.42, 0.58, 0.7 * vn3(mn * 2.2, 101u) + 0.3 * vn3(mn * 5.3, 103u));
            let alb = post.m1.x * mix(1.0, 0.55, mar) * (1.0 + 0.3 * (vn3(mn * 14.0, 107u) - 0.5));
            let rad = alb * (post.a_radii.w / PI) * (2.0 * ndl / (ndl + ndv));
            col = col + tr * (vec3<f32>(1.0, 0.98, 0.94) * rad * moon_edge);
          }
        }
      }
    }
    if (post.p0.z > 0.0 && !hits_planet) {
      // Stars fade out against a bright sky (daylight, the limb glow).
      let fade = 1.0 / (1.0 + 120.0 * luma(col));
      var sd = d;
      if (post.m1.z != 0.0) {
        // Stars are fixed in inertial space: turn the view direction back by the sidereal angle.
        let cs = cos(post.m1.z);
        let sn = sin(post.m1.z);
        let be = -d.z;
        sd = vec3<f32>(d.x * cs - be * sn, d.y, -(d.x * sn + be * cs));
      }
      col = col + star_field(sd, ang_px) * (0.4 * post.p0.z * fade * (1.0 - moon_edge)) * tr;
    }
    if (atmo_on && cloud_on()) {
      col = apply_clouds_half(col, i.uv);
    }
    out = vec4<f32>(col, 0.0);
  }
  return out;
}

fn luma(c: vec3<f32>) -> f32 {
  return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn karis(c: vec3<f32>) -> vec3<f32> {
  return c / (1.0 + luma(c));
}

// 13 taps around uv; (texel) is the source texel size.
fn down13(uv: vec2<f32>, t: vec2<f32>, first: bool) -> vec3<f32> {
  let a = textureSampleLevel(src, smp, uv + t * vec2<f32>(-2.0, -2.0), 0.0).rgb;
  let b = textureSampleLevel(src, smp, uv + t * vec2<f32>(0.0, -2.0), 0.0).rgb;
  let c = textureSampleLevel(src, smp, uv + t * vec2<f32>(2.0, -2.0), 0.0).rgb;
  let d = textureSampleLevel(src, smp, uv + t * vec2<f32>(-2.0, 0.0), 0.0).rgb;
  let e = textureSampleLevel(src, smp, uv, 0.0).rgb;
  let f = textureSampleLevel(src, smp, uv + t * vec2<f32>(2.0, 0.0), 0.0).rgb;
  let g = textureSampleLevel(src, smp, uv + t * vec2<f32>(-2.0, 2.0), 0.0).rgb;
  let h = textureSampleLevel(src, smp, uv + t * vec2<f32>(0.0, 2.0), 0.0).rgb;
  let i = textureSampleLevel(src, smp, uv + t * vec2<f32>(2.0, 2.0), 0.0).rgb;
  let j = textureSampleLevel(src, smp, uv + t * vec2<f32>(-1.0, -1.0), 0.0).rgb;
  let k = textureSampleLevel(src, smp, uv + t * vec2<f32>(1.0, -1.0), 0.0).rgb;
  let l = textureSampleLevel(src, smp, uv + t * vec2<f32>(-1.0, 1.0), 0.0).rgb;
  let m = textureSampleLevel(src, smp, uv + t * vec2<f32>(1.0, 1.0), 0.0).rgb;
  if (first) {
    let g0 = (a + b + d + e) * 0.25;
    let g1 = (b + c + e + f) * 0.25;
    let g2 = (d + e + g + h) * 0.25;
    let g3 = (e + f + h + i) * 0.25;
    let g4 = (j + k + l + m) * 0.25;
    var r = karis(g0) * 0.125 + karis(g1) * 0.125 + karis(g2) * 0.125 + karis(g3) * 0.125 + karis(g4) * 0.5;
    // Undo the weight with the luminance of the result so energy is roughly preserved.
    return r * (1.0 + luma(r));
  }
  return e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
}

@fragment fn fs_down_first(i: FsIn) -> @location(0) vec4<f32> {
  let dim = vec2<f32>(textureDimensions(src));
  return vec4<f32>(down13(i.uv, 1.0 / dim, true), 1.0);
}
@fragment fn fs_down(i: FsIn) -> @location(0) vec4<f32> {
  let dim = vec2<f32>(textureDimensions(src));
  return vec4<f32>(down13(i.uv, 1.0 / dim, false), 1.0);
}

// Tent upsample (3x3), added onto the larger level by the blend state.
@fragment fn fs_up(i: FsIn) -> @location(0) vec4<f32> {
  let dim = vec2<f32>(textureDimensions(src));
  let t = 1.0 / dim;
  var c = textureSampleLevel(src, smp, i.uv + t * vec2<f32>(-1.0, -1.0), 0.0).rgb;
  c = c + 2.0 * textureSampleLevel(src, smp, i.uv + t * vec2<f32>(0.0, -1.0), 0.0).rgb;
  c = c + textureSampleLevel(src, smp, i.uv + t * vec2<f32>(1.0, -1.0), 0.0).rgb;
  c = c + 2.0 * textureSampleLevel(src, smp, i.uv + t * vec2<f32>(-1.0, 0.0), 0.0).rgb;
  c = c + 4.0 * textureSampleLevel(src, smp, i.uv, 0.0).rgb;
  c = c + 2.0 * textureSampleLevel(src, smp, i.uv + t * vec2<f32>(1.0, 0.0), 0.0).rgb;
  c = c + textureSampleLevel(src, smp, i.uv + t * vec2<f32>(-1.0, 1.0), 0.0).rgb;
  c = c + 2.0 * textureSampleLevel(src, smp, i.uv + t * vec2<f32>(0.0, 1.0), 0.0).rgb;
  c = c + textureSampleLevel(src, smp, i.uv + t * vec2<f32>(1.0, 1.0), 0.0).rgb;
  return vec4<f32>(c * (1.0 / 16.0) * 0.55, 1.0);
}

// Sun glare (veiling glare around the sun, see `GlarePsf` in engine-render). The energy of the
// scene above the source luminance (the sun disc, never diffuse surfaces or sky) is blurred down
// a pyramid of levels (level 0 is a quarter of the screen size, each next one half). Every level
// holds its energy weight times the blur of the source: with a tail exponent of 3 each octave of
// the point-spread function carries half the energy of the one inside it. The levels are summed
// back up with a tent filter and added to the scene. Uniform: g0 = (w0, r1, r2, r3),
// g1 = (r4, r5, source luminance, -), g2 = (sun uv, streaks, level count), where `rk` is the
// ratio of the weights of levels k and k-1.
fn glare_ratio(k: i32) -> f32 {
  if (k == 1) { return post.g0.y; }
  if (k == 2) { return post.g0.z; }
  if (k == 3) { return post.g0.w; }
  if (k == 4) { return post.g1.x; }
  return post.g1.y;
}

@fragment fn fs_glare_src(i: FsIn) -> @location(0) vec4<f32> {
  let dim = vec2<f32>(textureDimensions(src));
  let t = 1.0 / dim;
  var expo = post.p0.x;
  if (post.x0.x > 0.5) {
    expo = expo * exp2(textureLoad(gbuf, vec2<i32>(0, 0), 0).x);
  }
  var acc = vec3<f32>(0.0);
  for (var k = 0; k < 4; k = k + 1) {
    let o = vec2<f32>(select(-1.0, 1.0, (k & 1) == 1), select(-1.0, 1.0, (k & 2) == 2));
    let c = min(textureSampleLevel(src, smp, i.uv + t * o, 0.0).rgb, vec3<f32>(60000.0));
    // The threshold is on the exposed luminance: what saturates the display feeds the glare.
    let l = max(luma(c) * expo, 1.0e-3);
    // The strength follows the logarithm of the exposed luminance between the threshold and
    // 2^14 times it, a saturating response as in an eye or a sensor: a disc many thousand times
    // the display white blows out about as much as one a few hundred times, while a disc that
    // is only partly visible (a sun at the limb) still grows with the visible part.
    let eff = post.g1.w * clamp(log2(l / post.g1.z) / 11.0, 0.0, 1.0);
    acc = acc + c * (eff / l);
  }
  return vec4<f32>(acc * (0.25 * post.g0.x), 1.0);
}

@fragment fn fs_glare_down(i: FsIn) -> @location(0) vec4<f32> {
  let dim = vec2<f32>(textureDimensions(src));
  // The source is glare level j; this pass writes level j + 1.
  let j = i32(round(log2(post.screen.x / dim.x))) - 2;
  return vec4<f32>(down13(i.uv, 1.0 / dim, false) * glare_ratio(j + 1), 1.0);
}

// Round upsample filter: the centre and a hexagon of six bilinear taps (a separable tent leaves
// square contours once the result is clipped by the display).
fn tent3(uv: vec2<f32>, t: vec2<f32>) -> vec3<f32> {
  var c = 0.25 * textureSampleLevel(src, smp, uv, 0.0).rgb;
  c = c + 0.125 * textureSampleLevel(src, smp, uv + t * vec2<f32>(1.35, 0.0), 0.0).rgb;
  c = c + 0.125 * textureSampleLevel(src, smp, uv + t * vec2<f32>(0.675, 1.169), 0.0).rgb;
  c = c + 0.125 * textureSampleLevel(src, smp, uv + t * vec2<f32>(-0.675, 1.169), 0.0).rgb;
  c = c + 0.125 * textureSampleLevel(src, smp, uv + t * vec2<f32>(-1.35, 0.0), 0.0).rgb;
  c = c + 0.125 * textureSampleLevel(src, smp, uv + t * vec2<f32>(-0.675, -1.169), 0.0).rgb;
  c = c + 0.125 * textureSampleLevel(src, smp, uv + t * vec2<f32>(0.675, -1.169), 0.0).rgb;
  return c;
}

@fragment fn fs_glare_up(i: FsIn) -> @location(0) vec4<f32> {
  return vec4<f32>(tent3(i.uv, 1.0 / vec2<f32>(textureDimensions(src))), 1.0);
}

// Optional lens streaks and ghosts (default off), driven by the flux the coarsest level holds at
// the sun's position: three diffraction spikes (a six-bladed aperture) and a few faint ghosts of
// the aperture on the line through the screen centre.
fn glare_lens(uv: vec2<f32>) -> vec3<f32> {
  let n = i32(post.g2.w);
  var w = post.g0.x;
  for (var k = 1; k < n; k = k + 1) {
    w = w * glare_ratio(k);
  }
  let texel = 4.0 * exp2(f32(n - 1));
  let s = post.g2.xy;
  let flux = textureSampleLevel(aux, smp, s, 0.0).rgb / max(w, 1.0e-9) * (texel * texel);
  let px = (uv - s) * post.screen.xy;
  let r = length(px);
  let h = post.screen.y;
  var streak = 0.0;
  for (var a = 0; a < 3; a = a + 1) {
    let ang = 0.2618 + 1.0472 * f32(a);
    let nrm = vec2<f32>(-sin(ang), cos(ang));
    let d = dot(px, nrm);
    let wd = 0.0025 * h + 0.01 * r;
    streak = streak + exp(-d * d / (wd * wd));
  }
  streak = streak * 1.0 / (1.0 + r / (0.03 * h)) / (1.0 + r / (0.03 * h));
  var col = flux * (streak * 3.0e-8 * h);
  let c = vec2<f32>(0.5);
  var ghosts = vec3<f32>(0.0);
  for (var g = 0; g < 3; g = g + 1) {
    let k = -0.3 - 0.55 * f32(g);
    let gp = c + (s - c) * k;
    let rad = (0.035 + 0.02 * f32(g)) * h;
    let gd = length((uv - gp) * post.screen.xy) / rad;
    let tint = select(select(vec3<f32>(0.6, 1.0, 0.8), vec3<f32>(1.0, 0.7, 0.5), g == 1), vec3<f32>(0.6, 0.7, 1.0), g == 0);
    ghosts = ghosts + tint * (smoothstep(1.0, 0.7, gd) * (0.4 + 0.6 * gd));
  }
  col = col + flux * ghosts * (1.5e-9 * h);
  return col;
}

@fragment fn fs_glare_final(i: FsIn) -> @location(0) vec4<f32> {
  var c = tent3(i.uv, 1.0 / vec2<f32>(textureDimensions(src)));
  if (post.g2.z > 0.5) {
    c = c + glare_lens(i.uv);
  }
  return vec4<f32>(c, 0.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
  let y = x * (2.51 * x + vec3<f32>(0.03)) / (x * (2.43 * x + vec3<f32>(0.59)) + vec3<f32>(0.14));
  return clamp(y, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Hable (Uncharted 2) partial curve; mirrors `engine_render::filmic_channel`.
fn hable(x: vec3<f32>) -> vec3<f32> {
  return ((x * (0.15 * x + vec3<f32>(0.05)) + vec3<f32>(0.004)) / (x * (0.15 * x + vec3<f32>(0.5)) + vec3<f32>(0.06))) - vec3<f32>(0.02 / 0.3);
}

// Khronos PBR Neutral; mirrors `engine_render::neutral_rgb`.
fn neutral(c0: vec3<f32>) -> vec3<f32> {
  let c1 = max(c0, vec3<f32>(0.0));
  let x = min(c1.r, min(c1.g, c1.b));
  let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
  let c = c1 - vec3<f32>(offset);
  let peak = max(c.r, max(c.g, c.b));
  let start = 0.76;
  let d = 1.0 - start;
  let new_peak = 1.0 - d * d / (peak + d - start);
  let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
  let squeezed = mix(c * (new_peak / max(peak, 1.0e-6)), vec3<f32>(new_peak), g);
  return clamp(select(squeezed, c, peak < start), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn tonemap(x: vec3<f32>, mode: u32) -> vec3<f32> {
  if (mode == 0u) {
    return aces(x);
  }
  if (mode == 1u) {
    return clamp(x * (vec3<f32>(1.0) + x / 64.0) / (vec3<f32>(1.0) + x), vec3<f32>(0.0), vec3<f32>(1.0));
  }
  if (mode == 3u) {
    return clamp(hable(2.0 * x) / hable(vec3<f32>(11.2)), vec3<f32>(0.0), vec3<f32>(1.0));
  }
  if (mode == 4u) {
    return neutral(x);
  }
  return clamp(x, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Auto exposure (plan 15-05): the weighted mean log luminance of the lit part of the scene on a
// 16x16 grid (centre weighted, black pixels such as space ignored, bright pixels clamped so the
// sun disc does not dominate), the exposure in stops that brings it to the key (clamped), and
// the state stepped towards it. `gbuf` holds the previous state: x = adapted EV, w = 1 once
// initialised. Mirrors `AutoExposure::target_ev` and `step_ev` in engine-render.
@fragment fn fs_lum(i: FsIn) -> @location(0) vec4<f32> {
  var sum = 0.0;
  var wsum = 0.0;
  for (var y = 0.0; y < 16.0; y = y + 1.0) {
    for (var x = 0.0; x < 16.0; x = x + 1.0) {
      let uv = vec2<f32>((x + 0.5) / 16.0, (y + 0.5) / 16.0);
      let c = textureSampleLevel(src, smp, uv, 0.0).rgb;
      let l = min(luma(c), 4.0);
      let r = length(uv - vec2<f32>(0.5));
      let w = smoothstep(2.0e-4, 2.0e-3, l) * (1.0 - 0.6 * smoothstep(0.0, 0.7, r));
      sum = sum + w * log2(l + 1.0e-4);
      wsum = wsum + w;
    }
  }
  var target_ev = post.x0.z;
  var mean_l = 0.0;
  if (wsum > 0.2) {
    mean_l = exp2(sum / wsum);
    target_ev = clamp(log2(post.x0.w / mean_l), post.x0.y, post.x0.z);
  }
  let prev = textureLoad(gbuf, vec2<i32>(0, 0), 0);
  var ev = target_ev;
  if (prev.w > 0.5) {
    ev = prev.x + (target_ev - prev.x) * clamp(post.x1.x, 0.0, 1.0);
  }
  return vec4<f32>(ev, mean_l, 0.0, 1.0);
}

// Final pass: add bloom, exposure, tone curve, grading; writes the display target (the hardware
// encodes to sRGB).
@fragment fn fs_composite(i: FsIn) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let scene = textureLoad(src, ip, 0).rgb;
  let bloom = textureSampleLevel(aux, smp, i.uv, 0.0).rgb;
  var expo = post.p0.x;
  if (post.x0.x > 0.5) {
    expo = expo * exp2(textureLoad(gbuf, vec2<i32>(0, 0), 0).x);
  }
  var c = (scene + bloom * post.p0.y) * expo;
  c = max(c, vec3<f32>(0.0));
  var t = tonemap(c, u32(post.p0.w));
  let lum = luma(t);
  t = vec3<f32>(lum) + (t - vec3<f32>(lum)) * post.p1.x;
  t = clamp(t, vec3<f32>(0.0), vec3<f32>(1.0));
  if (abs(post.p1.y - 1.0) > 1.0e-4) {
    t = clamp(0.18 * pow(t / 0.18, vec3<f32>(post.p1.y)), vec3<f32>(0.0), vec3<f32>(1.0));
  }
  return vec4<f32>(t, 1.0);
}

// Ground cloud shadow mask (v1.29, ADR-0142), drawn before the scene: one texel is the share of
// the sun that reaches the points on that sun ray. The window is `extent` metres across, centred
// on the camera, in the plane through the camera across the sun's rays; the forward lit shader
// finds a fragment's texel with `cloud_shadow_uv`, so the shadow does not depend on height.
struct CloudShadowParams { e1: vec4<f32>, e2: vec4<f32> };
@group(3) @binding(0) var<uniform> cshadow_p: CloudShadowParams;
@fragment fn fs_cloud_shadow(i: FsIn) -> @location(0) vec4<f32> {
  let extent = 1.0 / cshadow_p.e1.w;
  let rel = cshadow_p.e1.xyz * ((i.uv.x - 0.5) * extent) + cshadow_p.e2.xyz * ((i.uv.y - 0.5) * extent);
  // Planet-centred position in km: the camera is at minus the planet centre.
  let pos = -post.a_planet.xyz + rel * 0.001;
  let t = cloud_ground_shadow(pos, post.a_sun.xyz, 0.05);
  return vec4<f32>(t, t, t, 1.0);
}
