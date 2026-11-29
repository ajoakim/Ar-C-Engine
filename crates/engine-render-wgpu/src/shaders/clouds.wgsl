// Clouds (plan 15-04): a global cloud shell between two spheres, shaded per pixel by a short
// ray march, with analytic cloud shadows on the surface. Prepended after atmosphere.wgsl.
//
// Cover: a low-resolution equirectangular map (`cloud_tex`, red = cover, green = convective)
// holds the large scale weather. The map is generated procedurally on the GPU (`fs_cloud_gen`:
// latitude climatology of an Earth-like planet, domain warped fractal noise for swirls) or
// uploaded by the app (a real cover map). Below the map's resolution the density is eroded by
// three octaves of 3D value noise, each faded by the pixel footprint so nothing aliases.
//
// Shading: Beer-Lambert extinction, a dual-lobe Henyey-Greenstein phase (Henyey and Greenstein,
// 1941) and the multiple-scattering octave approximation of Wrenninge ("Production Volume
// Rendering", 2012: attenuation, phase eccentricity and contribution each scaled by a factor per
// octave), sun light through the atmosphere transmittance table, sky irradiance from the
// irradiance table for the ambient.

@group(1) @binding(4) var cloud_tex: texture_2d<f32>;
@group(1) @binding(5) var cloud_smp: sampler;

fn cloud_on() -> bool { return post.c0.x > 0.5; }
fn cloud_base_r() -> f32 { return bot_km() + post.c0.y; }
fn cloud_top_r() -> f32 { return bot_km() + post.c0.z; }

fn vh3(p: vec3<i32>, salt: u32) -> f32 {
  let h = pcg(u32(p.x) + pcg(u32(p.y) + pcg(u32(p.z) + salt)));
  return f32(h >> 8u) * (1.0 / 16777216.0);
}
// Value noise in [0, 1].
fn vn3(x: vec3<f32>, salt: u32) -> f32 {
  let ip = floor(x);
  let f = x - ip;
  let i0 = vec3<i32>(ip);
  let u = f * f * (vec3<f32>(3.0) - 2.0 * f);
  let a = mix(vh3(i0, salt), vh3(i0 + vec3<i32>(1, 0, 0), salt), u.x);
  let b = mix(vh3(i0 + vec3<i32>(0, 1, 0), salt), vh3(i0 + vec3<i32>(1, 1, 0), salt), u.x);
  let c = mix(vh3(i0 + vec3<i32>(0, 0, 1), salt), vh3(i0 + vec3<i32>(1, 0, 1), salt), u.x);
  let d = mix(vh3(i0 + vec3<i32>(0, 1, 1), salt), vh3(i0 + vec3<i32>(1, 1, 1), salt), u.x);
  return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}
// Five octaves, unrolled (software adapter compilers dislike loops around integer hashing).
fn fbm3(x: vec3<f32>, salt: u32) -> f32 {
  let o = vec3<f32>(17.1, 3.7, 9.2);
  var p = x;
  var s = 0.5 * vn3(p, salt);
  p = p * 2.03 + o;
  s = s + 0.25 * vn3(p, salt);
  p = p * 2.03 + o;
  s = s + 0.125 * vn3(p, salt);
  p = p * 2.03 + o;
  s = s + 0.0625 * vn3(p, salt);
  p = p * 2.03 + o;
  s = s + 0.03125 * vn3(p, salt);
  return s / 0.96875;
}

// Cover and a second channel (0 stratiform .. 1 convective) for a unit direction. The latitude
// climatology puts a wet band at the equator (the intertropical convergence zone), dry
// subtropics and storm tracks near 55 degrees, with swirls from a strong domain warp there.
fn cloud_map_value(dir: vec3<f32>) -> vec2<f32> {
  let lat = asin(clamp(dir.y, -1.0, 1.0));
  let alat = abs(lat);
  let itcz = exp(-pow(lat / 0.13, 2.0));
  let dry = exp(-pow((alat - 0.46) / 0.17, 2.0));
  let storm = exp(-pow((alat - 0.96) / 0.2, 2.0));
  let cover = 0.5 + 0.09 * itcz - 0.15 * dry + 0.2 * storm;
  let w = vec3<f32>(
    fbm3(dir * 2.1 + vec3<f32>(11.0), 3u),
    fbm3(dir * 2.1 + vec3<f32>(37.0), 5u),
    fbm3(dir * 2.1 + vec3<f32>(71.0), 7u)) - vec3<f32>(0.5);
  let q = dir * 3.4 + w * (1.2 + 2.6 * storm);
  let big = fbm3(q, 11u);
  let mid = fbm3(dir * 10.0 + w * 3.0, 13u);
  let fine = fbm3(dir * 38.0 + w * 5.0, 17u);
  let c = big * 0.55 + mid * 0.27 + fine * 0.18;
  let thr = 0.40 - (cover - 0.5) * 0.9;
  let d = smoothstep(thr, thr + 0.5, c);
  let conv = clamp(0.7 * itcz + 0.5 * dry + 0.5 * mid, 0.0, 1.0);
  return vec2<f32>(d, conv);
}

// Equirectangular cover map: u = longitude (atan2(-z, x), the latitude/longitude convention of
// the planet with +y polar), v = latitude from the north pole.
@fragment fn fs_cloud_gen(i: FsIn) -> @location(0) vec4<f32> {
  let lon = (i.uv.x - 0.5) * 2.0 * PI;
  let lat = (0.5 - i.uv.y) * PI;
  let dir = vec3<f32>(cos(lat) * cos(lon), sin(lat), -cos(lat) * sin(lon));
  let v = cloud_map_value(dir);
  return vec4<f32>(v, 0.0, 1.0);
}

fn rot_y(v: vec3<f32>, a: f32) -> vec3<f32> {
  let c = cos(a);
  let s = sin(a);
  return vec3<f32>(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

fn cloud_uv(dir: vec3<f32>) -> vec2<f32> {
  let d = rot_y(dir, post.c1.x);
  let lon = atan2(-d.z, d.x);
  let lat = asin(clamp(d.y, -1.0, 1.0));
  return vec2<f32>(lon / (2.0 * PI) + 0.5, 0.5 - lat / PI);
}

// Cloud density in [0, 1] at a planet-centred point (km); `foot` is the footprint of one pixel
// there (km) and sets how many noise octaves are resolved.
fn cloud_density(p: vec3<f32>, foot: f32, detail: bool) -> f32 {
  let r = length(p);
  let h0 = cloud_base_r();
  let h1 = cloud_top_r();
  let hf = clamp((r - h0) / (h1 - h0), 0.0, 1.0);
  let dir = p / r;
  let m = textureSampleLevel(cloud_tex, cloud_smp, cloud_uv(dir), 0.0);
  var cover = clamp(m.r * post.c1.y, 0.0, 1.0);
  // Mesoscale clustering below the map's resolution (cloud fields, streets and clear gaps),
  // faded in as the pixel footprint drops below a few tens of kilometres; mean about one.
  if (cover > 0.003 && foot < 40.0) {
    let qm = rot_y(p, post.c1.x);
    let wm = smoothstep(0.6 * foot, 2.5 * foot, 60.0);
    let m1 = vn3(qm * 0.017 + vec3<f32>(3.0), 31u);
    let m2 = vn3(qm * 0.06 + vec3<f32>(8.0), 37u);
    let meso = 0.15 + 1.7 * (0.65 * m1 + 0.35 * m2);
    cover = clamp(cover * mix(1.0, meso, wm), 0.0, 1.0);
  }
  if (cover <= 0.003) {
    return 0.0;
  }
  // Convective cloud is tall with a rounded top, stratiform is a thin sheet near the base.
  let tall = mix(0.35, 1.0, m.g);
  let prof = smoothstep(0.0, 0.12, hf) * (1.0 - smoothstep(tall * 0.55, tall, hf));
  var e = 0.5;
  // Detail resolved by the pixel: when the 4 km octave spans a few pixels the erosion noise
  // decides where cloud is (the threshold follows the cover, so the covered fraction of the
  // area matches it); below that the density is the smooth mean-field opacity of the cover
  // (so far views grade from clear through thin veil to overcast instead of saturating).
  let wdet = smoothstep(0.6 * foot, 2.5 * foot, 4.0);
  if (detail) {
    let q = rot_y(p, post.c1.x);
    let w2 = smoothstep(0.6 * foot, 2.5 * foot, 1.0);
    let w3 = smoothstep(0.6 * foot, 2.5 * foot, 0.25);
    let n1 = vn3(q * 0.25, 21u);
    let n2 = vn3(q + vec3<f32>(5.0), 23u);
    let n3 = vn3(q * 4.0 + vec3<f32>(9.0), 29u);
    e = 0.5 + wdet * (n1 - 0.5) + w2 * 0.6 * (n2 - 0.5) + w3 * 0.35 * (n3 - 0.5);
  }
  let t = 0.5 - 0.46 * (2.0 * cover - 1.0);
  let dd = prof * smoothstep(t - 0.05, t + 0.16, e);
  let mf = cover * cover * cover * prof * 1.4;
  return clamp(mix(mf, dd, wdet), 0.0, 1.0);
}

struct Shell { s0: vec2<f32>, s1: vec2<f32> };

fn sphere_hit(o: vec3<f32>, d: vec3<f32>, rad: f32) -> vec2<f32> {
  let b = dot(o, d);
  let c = dot(o, o) - rad * rad;
  let disc = b * b - c;
  if (disc < 0.0) {
    return vec2<f32>(1.0, -1.0);
  }
  let s = sqrt(disc);
  return vec2<f32>(-b - s, -b + s);
}

// The parts of the ray inside the shell, in [0, t_max]: up to two segments (in front of and
// behind the inner sphere); an empty segment has end <= start.
fn shell_segments(o: vec3<f32>, d: vec3<f32>, t_max: f32) -> Shell {
  var sh: Shell;
  sh.s0 = vec2<f32>(0.0);
  sh.s1 = vec2<f32>(0.0);
  let ou = sphere_hit(o, d, cloud_top_r());
  if (ou.y <= 0.0 || ou.y < ou.x) {
    return sh;
  }
  let inn = sphere_hit(o, d, cloud_base_r());
  let a0 = max(ou.x, 0.0);
  let a1 = min(ou.y, t_max);
  if (inn.y < inn.x) {
    sh.s0 = vec2<f32>(a0, a1);
    return sh;
  }
  sh.s0 = vec2<f32>(a0, min(inn.x, a1));
  sh.s1 = vec2<f32>(max(inn.y, a0), a1);
  return sh;
}

fn hg(c: f32, g: f32) -> f32 {
  let g2 = g * g;
  return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * c, 1.0e-3), 1.5));
}

struct CloudOut { rad: vec3<f32>, a: f32, dist: f32 };

// March one ray segment; accumulates radiance, transmittance (a) and the weighted distance.
fn cloud_segment(o: vec3<f32>, d: vec3<f32>, seg: vec2<f32>, steps: f32, jitter: f32, ang_px: f32, acc: CloudOut) -> CloudOut {
  var res = acc;
  let len = seg.y - seg.x;
  if (len <= 1.0e-4) {
    return res;
  }
  let sun = post.a_sun.xyz;
  let e_sun = post.a_radii.w;
  let sigma = post.c1.z;
  let cos_vs = dot(d, sun);
  let ds = len / steps;
  let h0 = cloud_base_r();
  let h1 = cloud_top_r();
  for (var k = 0.0; k < steps; k = k + 1.0) {
    if (res.a < 0.01) {
      break;
    }
    let t = seg.x + (k + jitter) * ds;
    let p = o + d * t;
    let foot = max(t * ang_px, 0.02);
    let dn = cloud_density(p, foot, true);
    if (dn <= 0.002) {
      continue;
    }
    let r = length(p);
    let up = p / r;
    let hf = clamp((r - h0) / (h1 - h0), 0.0, 1.0);
    let mu_s = dot(up, sun);
    let tsun = trans_lookup(r, mu_s) * sun_visibility(r, mu_s);
    // Optical depth towards the sun: two probes inside the layer and an analytic tail.
    let d1 = cloud_density(p + sun * 0.5, foot, false);
    let d2 = cloud_density(p + sun * 1.6, foot, false);
    let tail = (1.0 - hf) * (h1 - h0) / max(mu_s, 0.15) * 0.4 * dn;
    let tau_s = sigma * (0.5 * d1 + 1.1 * d2 + tail);
    // Multiple scattering octaves.
    var sun_l = 0.0;
    var a = 1.0;
    var b = 1.0;
    var c = 1.0;
    for (var q = 0.0; q < 3.0; q = q + 1.0) {
      let ph = 0.7 * hg(cos_vs, 0.55 * b) + 0.3 * hg(cos_vs, -0.25 * b);
      sun_l = sun_l + a * ph * exp(-tau_s * c);
      a = a * 0.5;
      b = b * 0.5;
      c = c * 0.5;
    }
    let irr = irr_lookup(mu_s, r);
    let bounce = post.a_ground.xyz * (tsun * max(mu_s, 0.0) + irr) * (1.0 - hf) * 0.5;
    let amb = e_sun * (irr * mix(0.55, 1.0, hf) + bounce) * (1.0 / (4.0 * PI));
    let l = (e_sun * tsun * sun_l + amb) * post.c1.w;
    let ext = sigma * dn * ds;
    let tr = exp(-ext);
    let w = res.a * (1.0 - tr);
    res.rad = res.rad + w * l;
    res.dist = res.dist + w * t;
    res.a = res.a * tr;
  }
  return res;
}

// Cloud layer along a camera ray up to t_max: radiance of the cloud (before the atmosphere
// between the camera and the cloud), remaining transmittance, and the mean distance of the cloud.
fn cloud_layer(o: vec3<f32>, d: vec3<f32>, t_max: f32, ang_px: f32, ip: vec2<i32>) -> CloudOut {
  var res: CloudOut;
  res.rad = vec3<f32>(0.0);
  res.a = 1.0;
  res.dist = 0.0;
  let sh = shell_segments(o, d, t_max);
  let l0 = sh.s0.y - sh.s0.x;
  let l1 = sh.s1.y - sh.s1.x;
  if (l0 <= 1.0e-4 && l1 <= 1.0e-4) {
    return res;
  }
  let steps = post.c0.w;
  let thick = post.c0.z - post.c0.y;
  let jitter = fract(52.9829189 * fract(0.06711056 * f32(ip.x) + 0.00583715 * f32(ip.y)));
  // Long grazing segments (the limb) get more steps, up to twice the base count.
  let tot = max(max(l0, 0.0) + max(l1, 0.0), 1.0e-4);
  let n0 = clamp(steps * max(l0, 0.0) / tot * clamp(l0 / (4.0 * thick), 1.0, 2.0), 1.0, 2.0 * steps);
  let n1 = clamp(steps * max(l1, 0.0) / tot * clamp(l1 / (4.0 * thick), 1.0, 2.0), 1.0, 2.0 * steps);
  if (l0 > 1.0e-4) {
    res = cloud_segment(o, d, sh.s0, floor(n0 + 0.5), jitter, ang_px, res);
  }
  if (l1 > 1.0e-4) {
    res = cloud_segment(o, d, sh.s1, floor(n1 + 0.5), jitter, ang_px, res);
  }
  let cov = 1.0 - res.a;
  if (cov > 1.0e-4) {
    res.dist = res.dist / cov;
  }
  return res;
}

// Transmittance of the sun's light through the cloud layer at a surface point: samples of the
// coarse density over the shell segments along the sun direction (cloud shadows).
fn cloud_shadow(pos: vec3<f32>, sun: vec3<f32>, foot: f32) -> f32 {
  if (!cloud_on()) {
    return 1.0;
  }
  let sh = shell_segments(pos, sun, 1.0e6);
  let sigma = post.c1.z;
  var tau = 0.0;
  let l0 = sh.s0.y - sh.s0.x;
  if (l0 > 1.0e-4) {
    for (var k = 0.0; k < 5.0; k = k + 1.0) {
      let t = sh.s0.x + l0 * (k + 0.5) / 5.0;
      tau = tau + cloud_density(pos + sun * t, foot, false) * sigma * (l0 / 5.0);
    }
  }
  let l1 = sh.s1.y - sh.s1.x;
  if (l1 > 1.0e-4) {
    for (var k = 0.0; k < 5.0; k = k + 1.0) {
      let t = sh.s1.x + l1 * (k + 0.5) / 5.0;
      tau = tau + cloud_density(pos + sun * t, foot, false) * sigma * (l1 / 5.0);
    }
  }
  // Light scattered forward through the cloud fills in: shadows are never black.
  return exp(-tau * 0.5);
}
