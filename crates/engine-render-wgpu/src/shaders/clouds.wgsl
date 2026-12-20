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

// Synoptic systems (plan 15-05). The map is built from a latitude climatology (wet equatorial
// band, dry subtropics, storm tracks), a few vortices that twist the sampling direction
// (Rankine-like: the rotation angle falls off with the angular distance from the centre, so
// frontal bands and noise swirl into comma and spiral shapes; cyclonic: counter-clockwise in the
// north), stretched noise for frontal bands, cumulus streets and cirrus fans, and closed-cell
// stratocumulus decks (a Worley-style cell pattern, Worley 1996 "A cellular texture basis
// function") in the subtropics.
struct Sw { q: vec3<f32>, b: f32 };

fn rot_axis(q: vec3<f32>, c: vec3<f32>, ang: f32) -> vec3<f32> {
  let cs = cos(ang);
  let sn = sin(ang);
  return q * cs + cross(c, q) * sn + c * (dot(c, q) * (1.0 - cs));
}

// One vortex of a ring of `ncell` cells around the latitude circle `lat_c` (radians, mirrored by
// `hemi`), cell index `k` (raw, the hash uses it modulo `ncell`).
fn one_low(s: Sw, k: i32, hemi: f32, lat_c: f32, lat_j: f32, ncell: i32, rad0: f32, radj: f32, amp: f32, pres: f32, salt: u32) -> Sw {
  let kk = ((k % ncell) + ncell) % ncell;
  let h = pcg(u32(kk) * 2654435761u + salt);
  let h2 = pcg(h);
  let h3 = pcg(h2);
  let h4 = pcg(h3);
  let h5 = pcg(h4);
  if (u01(h5) > pres) {
    return s;
  }
  let lat = hemi * (lat_c + lat_j * (u01(h2) - 0.5) * 2.0);
  let lon = (f32(k) + 0.5 + 0.8 * (u01(h) - 0.5)) * (2.0 * PI / f32(ncell)) + select(3.0, 10.1, ncell == 7);
  let c = vec3<f32>(cos(lat) * cos(lon), sin(lat), -cos(lat) * sin(lon));
  let rad = rad0 + radj * u01(h3);
  let rr = acos(clamp(dot(s.q, c), -1.0, 1.0)) / rad;
  if (rr >= 1.0) {
    return s;
  }
  let f = 1.0 - rr;
  var o: Sw;
  o.q = rot_axis(s.q, c, hemi * amp * (0.7 + 0.6 * u01(h4)) * f * sqrt(f));
  o.b = s.b + f * f * (3.0 - 2.0 * f) * (0.55 + 0.45 * u01(h4));
  return o;
}

fn ring_ext(s_in: Sw, kc: i32, hemi: f32, salt: u32) -> Sw {
  var s = s_in;
  s = one_low(s, kc - 1, hemi, 0.86, 0.14, 7, 0.20, 0.10, 3.2, 0.75, salt);
  s = one_low(s, kc, hemi, 0.86, 0.14, 7, 0.20, 0.10, 3.2, 0.75, salt);
  s = one_low(s, kc + 1, hemi, 0.86, 0.14, 7, 0.20, 0.10, 3.2, 0.75, salt);
  return s;
}
// Tropical cyclones: rarer, smaller, tighter.
fn ring_trop(s_in: Sw, kc: i32, hemi: f32, salt: u32) -> Sw {
  var s = s_in;
  s = one_low(s, kc - 1, hemi, 0.24, 0.08, 4, 0.07, 0.05, 4.0, 0.5, salt);
  s = one_low(s, kc, hemi, 0.24, 0.08, 4, 0.07, 0.05, 4.0, 0.5, salt);
  s = one_low(s, kc + 1, hemi, 0.24, 0.08, 4, 0.07, 0.05, 4.0, 0.5, salt);
  return s;
}

fn lows_apply(q0: vec3<f32>) -> Sw {
  var s: Sw;
  s.q = q0;
  s.b = 0.0;
  let lon = atan2(-q0.z, q0.x);
  let kc = i32(floor((lon - 10.1) / (2.0 * PI / 7.0)));
  let kt = i32(floor((lon - 3.0) / (2.0 * PI / 4.0)));
  s = ring_ext(s, kc, 1.0, 101u);
  s = ring_ext(s, kc, -1.0, 141u);
  s = ring_trop(s, kt, 1.0, 203u);
  s = ring_trop(s, kt, -1.0, 263u);
  return s;
}

// Feature point of the Worley cell `c` (jittered), squared distance update of (F1, F2).
fn worley_upd(c: vec3<i32>, p: vec3<f32>, f: vec2<f32>) -> vec2<f32> {
  let h = hash3(c + vec3<i32>(7, 13, 29));
  let j = vec3<f32>(u01(pcg(h)), u01(pcg(h ^ 0x68bc21ebu)), u01(pcg(h ^ 0x02e90edcu)));
  let dd = p - (vec3<f32>(c) + j);
  let d2 = dot(dd, dd);
  var r = f;
  if (d2 < r.x) {
    r.y = r.x;
    r.x = d2;
  } else if (d2 < r.y) {
    r.y = d2;
  }
  return r;
}
// F1 and F2 (distances) from the 2x2x2 nearest cells: exact enough for a cell pattern.
fn worley2(p: vec3<f32>) -> vec2<f32> {
  let b = vec3<i32>(floor(p - vec3<f32>(0.5)));
  var f = vec2<f32>(9.0, 9.0);
  f = worley_upd(b, p, f);
  f = worley_upd(b + vec3<i32>(1, 0, 0), p, f);
  f = worley_upd(b + vec3<i32>(0, 1, 0), p, f);
  f = worley_upd(b + vec3<i32>(1, 1, 0), p, f);
  f = worley_upd(b + vec3<i32>(0, 0, 1), p, f);
  f = worley_upd(b + vec3<i32>(1, 0, 1), p, f);
  f = worley_upd(b + vec3<i32>(0, 1, 1), p, f);
  f = worley_upd(b + vec3<i32>(1, 1, 1), p, f);
  return sqrt(f);
}

// Cover (red: soft-edged low and mid cloud 0..1), convective index (green) and cirrus (blue) for
// a unit direction.
fn cloud_map_value(dir: vec3<f32>) -> vec3<f32> {
  let lat = asin(clamp(dir.y, -1.0, 1.0));
  let alat = abs(lat);
  let itcz = exp(-pow((lat - 0.08) / 0.085, 2.0));
  let dry = exp(-pow((alat - 0.47) / 0.17, 2.0));
  let storm = exp(-pow((alat - 0.95) / 0.26, 2.0));
  let polar = smoothstep(1.2, 1.45, alat);
  let clim = 0.60 + 0.05 * itcz - 0.2 * dry + 0.12 * storm + 0.04 * polar;
  let sw = lows_apply(dir);
  let q = sw.q;
  let w = vec3<f32>(
    fbm3(q * 3.1 + vec3<f32>(11.0), 3u),
    fbm3(q * 3.1 + vec3<f32>(37.0), 5u),
    fbm3(q * 3.1 + vec3<f32>(71.0), 7u)) - vec3<f32>(0.5);
  let qw = q + w * 0.22;
  // Where weather exists at all (continental scale blobs): clumped, not uniform.
  let gate = fbm3(q * 1.6 + vec3<f32>(5.0, 1.0, 9.0), 41u);
  let mw = clamp(storm, 0.0, 1.0);
  let big = fbm3(qw * 4.5, 11u);
  let band = fbm3(vec3<f32>(qw.x * 3.4, qw.y * 6.0, qw.z * 3.4) + vec3<f32>(3.0), 43u);
  let mid = fbm3(qw * 15.0 + w * 2.0, 13u);
  let trade = smoothstep(0.1, 0.2, alat) * (1.0 - smoothstep(0.42, 0.58, alat));
  // The small scales follow only the gentle warp, not the vortex twist (which would shear
  // them into hair-like streaks).
  let qf = dir + w * 0.22;
  let fine_i = fbm3(qf * 55.0 + w * 4.0, 17u);
  let fine_s = fbm3(vec3<f32>(qf.x * 26.0, qf.y * 95.0, qf.z * 26.0), 19u);
  let fine = mix(fine_i, fine_s, trade * 0.6);
  let tiny = fbm3(qf * 170.0, 23u);
  let bb = mix(big, band, 0.35 * mw);
  let c = 0.28 * bb + 0.24 * mid + 0.27 * fine + 0.21 * tiny;
  let ex = clim + 0.8 * (gate - 0.5) + 0.45 * sw.b;
  let thr = clamp(0.5 + (0.5 - ex) * 0.62, 0.36, 0.75);
  var cov = smoothstep(thr - 0.04, thr + 0.30, c);
  // Closed-cell stratocumulus decks over the cooler subtropical oceans.
  let deck = smoothstep(0.69, 0.77, fbm3(dir * 2.3 + vec3<f32>(21.0), 53u)) * smoothstep(0.2, 0.32, alat) * (1.0 - smoothstep(0.5, 0.62, alat));
  if (deck > 0.01) {
    let wc = worley2(qw * 42.0);
    let cell = smoothstep(0.03, 0.25, wc.y - wc.x);
    cov = max(cov, deck * (0.5 + 0.2 * cell) * (0.8 + 0.4 * tiny));
  }
  let conv = clamp(0.8 * itcz + 0.3 * trade * (1.0 - deck) + 0.4 * (tiny - 0.5) + 0.25 * sw.b, 0.0, 1.0) * (1.0 - 0.7 * deck);
  // Cirrus: fibrous, stretched along the flow, strong along the jets and above convection.
  let jet = clamp(0.9 * exp(-pow((alat - 0.78) / 0.3, 2.0)) + 0.5 * itcz + 0.3 * sw.b, 0.0, 1.0);
  let ci = fbm3(vec3<f32>(qw.x * 4.0, qw.y * 20.0, qw.z * 4.0) + vec3<f32>(9.0), 47u);
  let cg = fbm3(q * 2.2 + vec3<f32>(14.0), 59u);
  let cpatch = smoothstep(0.38, 0.62, fbm3(qf * 7.0 + vec3<f32>(31.0), 67u));
  let cirr = smoothstep(0.56, 0.78, ci + 0.45 * (cg - 0.5)) * (0.2 + 0.7 * jet) * cpatch;
  return vec3<f32>(cov, conv, cirr);
}

// Equirectangular cover map: u = longitude (atan2(-z, x), the latitude/longitude convention of
// the planet with +y polar), v = latitude from the north pole.
@fragment fn fs_cloud_gen(i: FsIn) -> @location(0) vec4<f32> {
  let lon = (i.uv.x - 0.5) * 2.0 * PI;
  let lat = (0.5 - i.uv.y) * PI;
  let dir = vec3<f32>(cos(lat) * cos(lon), sin(lat), -cos(lat) * sin(lon));
  let v = cloud_map_value(dir);
  return vec4<f32>(v, 1.0);
}

fn rot_y(v: vec3<f32>, a: f32) -> vec3<f32> {
  let c = cos(a);
  let s = sin(a);
  return vec3<f32>(c * v.x + s * v.z, v.y, -s * v.x + c * v.z);
}

fn cloud_uv(dir: vec3<f32>) -> vec2<f32> {
  let d0 = rot_y(dir, post.c1.x);
  // Tilt the map's pole away from the vertical (rotation about world x): see CloudSettings.
  let ct = cos(post.c2.x);
  let st = sin(post.c2.x);
  let d = vec3<f32>(d0.x, ct * d0.y - st * d0.z, st * d0.y + ct * d0.z);
  let lon = atan2(-d.z, d.x);
  let lat = asin(clamp(d.y, -1.0, 1.0));
  return vec2<f32>(lon / (2.0 * PI) + 0.5, 0.5 - lat / PI);
}

// Low and mid cloud density in [0, 1] at a planet-centred point (km); `foot` is the footprint
// of one pixel there (km) and sets how many erosion octaves are resolved. The map gives a
// soft-edged cover; detail (4 km, 1 km, 250 m noise) erodes it Schneider-style (cover minus an
// erosion that grows where the noise is low), so thin edges stay translucent and nothing breaks
// into isolated blobs: the density is the map's shape, roughened, not a threshold of noise.
fn cloud_density(p: vec3<f32>, foot: f32, detail: bool) -> f32 {
  let r = length(p);
  let h0 = cloud_base_r();
  let h1 = cloud_top_r();
  let hf = clamp((r - h0) / (h1 - h0), 0.0, 1.0);
  let dir = p / r;
  let m = textureSampleLevel(cloud_tex, cloud_smp, cloud_uv(dir), 0.0);
  var cover = m.r * post.c1.y;
  if (cover <= 0.004) {
    return 0.0;
  }
  // Mesoscale texture inside the cloud (tens of km), multiplicative so it never creates cloud
  // where the map has none; fades out when a pixel spans more than the feature.
  let wm = smoothstep(60.0, 12.0, foot);
  if (wm > 0.01) {
    let qm = rot_y(p, post.c1.x);
    cover = clamp(cover * (1.0 + 0.9 * wm * (vn3(qm * 0.045, 31u) - 0.5)), 0.0, 1.0);
  }
  if (post.c2.y > 0.5) {
    // Cumulus (v1.23, ADR-0132): billows of 0.6 to 2 km and, with detail, the erosion octaves
    // decide where the cloud stands and how high; the shape is `cumulus_density`.
    let qc = rot_y(p, post.c1.x * cumulus_shear(hf));
    let wb = smoothstep(0.6 * foot, 2.5 * foot, 2.0);
    let bn = mix(0.5, 0.65 * vn3(qc * 0.55, 41u) + 0.35 * vn3(qc * 1.6 + vec3<f32>(7.0), 43u), wb);
    var ec = 0.5;
    if (detail) {
      let we = smoothstep(0.6 * foot, 2.5 * foot, 0.5);
      ec = 0.5 + we * (0.6 * (vn3(qc * 3.1 + vec3<f32>(2.0), 47u) - 0.5) + 0.4 * (vn3(qc * 7.3 + vec3<f32>(5.0), 49u) - 0.5));
    }
    return cumulus_density(cover, hf, ec, bn);
  }
  // Convective cloud is tall with a rounded top, stratiform is a thin sheet near the base.
  let tall = mix(0.3, 0.8, m.g);
  let prof = smoothstep(0.0, 0.1, hf) * (1.0 - smoothstep(tall * 0.5, tall, hf));
  var ef = 0.5;
  if (detail) {
    let q = rot_y(p, post.c1.x);
    let wdet = smoothstep(0.6 * foot, 2.5 * foot, 4.0);
    let w2 = smoothstep(0.6 * foot, 2.5 * foot, 1.0);
    let w3 = smoothstep(0.6 * foot, 2.5 * foot, 0.25);
    // Two lattices (the second rotated and at another scale): one axis-aligned value noise
    // thresholded by the erosion shows its square 4 km cells once the finer octaves have faded.
    let qr = vec3<f32>(dot(q, vec3<f32>(0.36, 0.48, -0.8)), dot(q, vec3<f32>(-0.8, 0.6, 0.0)), dot(q, vec3<f32>(0.48, 0.64, 0.6)));
    ef = 0.5 + 0.9 * wdet * (0.5 * (vn3(q * 0.25, 21u) + vn3(qr * 0.37 + vec3<f32>(3.0), 22u)) - 0.5);
    if (w2 > 0.02) {
      ef = ef + w2 * 0.5 * (vn3(q + vec3<f32>(5.0), 23u) - 0.5);
    }
    if (w3 > 0.02) {
      ef = ef + w3 * 0.3 * (vn3(q * 4.0 + vec3<f32>(9.0), 29u) - 0.5);
    }
  }
  let erode = clamp(0.2 * (1.0 - ef) + 0.06 * hf, 0.0, 0.8);
  let dd = clamp((cover - erode) / (1.0 - erode), 0.0, 1.0);
  return prof * dd;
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

// Light scattered towards the camera by cloud at radius r: sun through the transmittance table
// and the cloud's own optical depth towards the sun (tau_s) with three octaves of multiple
// scattering (Wrenninge 2012), plus the sky irradiance and a ground bounce for the ambient.
fn cloud_light(r: f32, up: vec3<f32>, cos_vs: f32, tau_s: f32, hf: f32, pw: f32) -> vec3<f32> {
  let sun = post.a_sun.xyz;
  let e_sun = post.a_radii.w;
  let mu_s = dot(up, sun);
  let tsun = trans_lookup(r, mu_s) * sun_visibility(r, mu_s);
  var sun_l = 0.0;
  var a = 1.0;
  var b = 1.0;
  var c = 1.0;
  for (var q = 0.0; q < 3.0; q = q + 1.0) {
    let ph = 0.65 * hg(cos_vs, 0.6 * b) + 0.35 * hg(cos_vs, -0.3 * b);
    sun_l = sun_l + a * ph * exp(-tau_s * c);
    a = a * 0.5;
    b = b * 0.5;
    c = c * 0.5;
  }
  let irr = irr_lookup(mu_s, r);
  let bounce = post.a_ground.xyz * (tsun * max(mu_s, 0.0) + irr) * (1.0 - hf) * 0.5;
  // A cumulus has a dark base and a bright top: less sky light reaches its underside (v1.26).
  let low = select(0.7, 0.55, post.c2.y > 0.5);
  let amb = e_sun * (irr * mix(low, 1.0, hf) + bounce) * (1.0 / (4.0 * PI));
  // Starlight and airglow floor, so clouds on the night side are visible against the sea.
  let night = vec3<f32>(0.0035, 0.0050, 0.0095) * 0.35;
  return (e_sun * tsun * sun_l * pw + amb + night) * post.c1.w;
}

// March one ray segment; accumulates radiance, transmittance (a) and the weighted distance.
fn cloud_segment(o: vec3<f32>, d: vec3<f32>, seg: vec2<f32>, steps: f32, jitter: f32, ang_px: f32, acc: CloudOut) -> CloudOut {
  var res = acc;
  let len = seg.y - seg.x;
  if (len <= 1.0e-4) {
    return res;
  }
  let sun = post.a_sun.xyz;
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
    // Optical depth towards the sun: one probe inside the layer and an analytic tail.
    let d1 = cloud_density(p + sun * 1.2, foot, false);
    let tail = (1.0 - hf) * (h1 - h0) / max(mu_s, 0.15) * 0.35 * dn;
    let tau_s = sigma * (1.6 * d1 + tail);
    // Powder effect: thin cloud edges receive less in-scattered sun.
    let pw = 1.0 - 0.55 * exp(-1.4 * sigma * dn);
    let l = cloud_light(r, up, cos_vs, tau_s, hf, pw);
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
  let n0 = clamp(steps * max(l0, 0.0) / tot * clamp(l0 / (4.0 * thick), 1.0, 4.0), 1.0, 4.0 * steps);
  let n1 = clamp(steps * max(l1, 0.0) / tot * clamp(l1 / (4.0 * thick), 1.0, 4.0), 1.0, 4.0 * steps);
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

// Thin cirrus: one translucent slab at 9.5 km (an ice cloud, strongly forward scattering),
// read from the map's blue channel, thickened along slant paths (so it shows as streaks at the
// limb), with a little stretched noise below the map's resolution.
const CIRRUS_KM: f32 = 9.5;
fn cirrus_layer(o: vec3<f32>, d: vec3<f32>, t_max: f32, ang_px: f32) -> CloudOut {
  var res: CloudOut;
  res.rad = vec3<f32>(0.0);
  res.a = 1.0;
  res.dist = 0.0;
  let rc = bot_km() + CIRRUS_KM;
  let hit = sphere_hit(o, d, rc);
  if (hit.y <= hit.x) {
    return res;
  }
  var t = hit.y;
  if (length(o) > rc) {
    t = hit.x;
  }
  if (t <= 0.0 || t >= t_max) {
    return res;
  }
  let p = o + d * t;
  let up = p / rc;
  let m = textureSampleLevel(cloud_tex, cloud_smp, cloud_uv(up), 0.0);
  var b = m.b;
  if (b <= 0.01) {
    return res;
  }
  let foot = max(t * ang_px, 0.02);
  let q = rot_y(p, post.c1.x);
  let wd = smoothstep(0.6 * foot, 2.5 * foot, 14.0);
  b = clamp(b * (1.0 + 1.1 * wd * (vn3(q * vec3<f32>(0.03, 0.16, 0.03), 61u) - 0.5)), 0.0, 1.0);
  let path = 1.4 / max(abs(dot(d, up)), 0.22);
  let tau = 0.11 * b * path;
  res.a = exp(-tau);
  let l = cloud_light(rc, up, dot(d, post.a_sun.xyz), 0.0, 1.0, 1.0);
  res.rad = (1.0 - res.a) * l * 0.8;
  res.dist = t;
  return res;
}

// The upper deck (v1.27, ADR-0140): one slab of patchy altocumulus at 6.2 km, the cover map seen
// at another longitude and drifting 2.2 times as fast, so it slides over the low layer; shaped by
// `alto_density`, lit like the cumulus.
const ALTO_KM: f32 = 6.2;
// Density of the upper deck at the point `p` of its slab, `up` the unit radial there and `foot` the
// footprint of a pixel in km.
fn alto_dens_at(p: vec3<f32>, up: vec3<f32>, foot: f32) -> f32 {
  let m = textureSampleLevel(cloud_tex, cloud_smp, cloud_uv(rot_y(up, 1.2 * post.c1.x + 2.3)), 0.0);
  // The deck is mostly noise-shaped: the map only modulates it, so it does not vanish where the
  // map has no weather at its shifted longitude.
  let cover = (0.25 + 0.65 * m.r) * post.c2.z * 1.4;
  if (cover <= 0.004) {
    return 0.0;
  }
  let q = rot_y(p, 2.2 * post.c1.x + 0.7);
  let wb = smoothstep(0.6 * foot, 2.5 * foot, 1.5);
  let we = smoothstep(0.6 * foot, 2.5 * foot, 0.6);
  let bn = mix(0.5, 0.65 * vn3(q * 0.4, 71u) + 0.35 * vn3(q * 1.1 + vec3<f32>(4.0), 73u), wb);
  let en = mix(0.5, 0.6 * vn3(q * 1.6 + vec3<f32>(8.0), 75u) + 0.4 * vn3(q * 3.5, 77u), we);
  return alto_density(cover, en, bn);
}
fn alto_layer(o: vec3<f32>, d: vec3<f32>, t_max: f32, ang_px: f32) -> CloudOut {
  var res: CloudOut;
  res.rad = vec3<f32>(0.0);
  res.a = 1.0;
  res.dist = 0.0;
  if (post.c2.z <= 0.0) {
    return res;
  }
  let rc = bot_km() + ALTO_KM;
  let hit = sphere_hit(o, d, rc);
  if (hit.y <= hit.x) {
    return res;
  }
  var t = hit.y;
  if (length(o) > rc) {
    t = hit.x;
  }
  if (t <= 0.0 || t >= t_max) {
    return res;
  }
  let p = o + d * t;
  let up = p / rc;
  let dens = alto_dens_at(p, up, max(t * ang_px, 0.02));
  if (dens <= 0.002) {
    return res;
  }
  let path = 1.0 / max(abs(dot(d, up)), 0.2);
  res.a = exp(-2.4 * dens * path);
  let l = cloud_light(rc, up, dot(d, post.a_sun.xyz), 1.4 * dens, 0.55, 1.0);
  res.rad = (1.0 - res.a) * l * 0.9;
  res.dist = t;
  return res;
}

// Front to back over two layers.
fn over2(f: CloudOut, k: CloudOut) -> CloudOut {
  var res: CloudOut;
  res.rad = f.rad + f.a * k.rad;
  res.a = f.a * k.a;
  let wf = 1.0 - f.a;
  let wb = f.a * (1.0 - k.a);
  res.dist = (f.dist * wf + k.dist * wb) / max(wf + wb, 1.0e-4);
  return res;
}

// The layers along a ray, in depth order: the low layer, the upper deck, the cirrus from below;
// the reverse from above the cirrus slab.
fn cloud_total(o: vec3<f32>, d: vec3<f32>, t_max: f32, ang_px: f32, ip: vec2<i32>) -> CloudOut {
  let low = cloud_layer(o, d, t_max, ang_px, ip);
  let al = alto_layer(o, d, t_max, ang_px);
  let ci = cirrus_layer(o, d, t_max, ang_px);
  if (length(o) > bot_km() + CIRRUS_KM) {
    return over2(ci, over2(al, low));
  }
  return over2(low, over2(al, ci));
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
    for (var k = 0.0; k < 3.0; k = k + 1.0) {
      let t = sh.s0.x + l0 * (k + 0.5) / 3.0;
      tau = tau + cloud_density(pos + sun * t, foot, false) * sigma * (l0 / 3.0);
    }
  }
  let l1 = sh.s1.y - sh.s1.x;
  if (l1 > 1.0e-4) {
    for (var k = 0.0; k < 3.0; k = k + 1.0) {
      let t = sh.s1.x + l1 * (k + 0.5) / 3.0;
      tau = tau + cloud_density(pos + sun * t, foot, false) * sigma * (l1 / 3.0);
    }
  }
  // Light scattered forward through the cloud fills in: shadows are never black.
  return exp(-tau * 0.5);
}

// Transmittance of the sun through the cloud layer for the ground cloud shadow mask (v1.29,
// ADR-0142): the planet path's `cloud_shadow` above is left as it is. 16 samples of the layer's
// shape (no erosion octaves: a march step is wider than they are) along the part of the sun ray
// that lies inside the shell, 4 for a camera inside the layer.
fn cloud_ground_shadow(pos: vec3<f32>, sun: vec3<f32>, foot: f32) -> f32 {
  if (!cloud_on()) {
    return 1.0;
  }
  let sh = shell_segments(pos, sun, 1.0e6);
  let sigma = post.c1.z;
  var tau = 0.0;
  let l0 = sh.s0.y - sh.s0.x;
  if (l0 > 1.0e-4) {
    for (var k = 0.0; k < 4.0; k = k + 1.0) {
      let t = sh.s0.x + l0 * (k + 0.5) / 4.0;
      tau = tau + cloud_density(pos + sun * t, foot, false) * sigma * (l0 / 4.0);
    }
  }
  let l1 = sh.s1.y - sh.s1.x;
  if (l1 > 1.0e-4) {
    for (var k = 0.0; k < 32.0; k = k + 1.0) {
      let t = sh.s1.x + l1 * (k + 0.5) / 32.0;
      tau = tau + cloud_density(pos + sun * t, foot, true) * sigma * (l1 / 32.0);
    }
  }
  // The upper deck: one slab, so one sample, thickened along the slant path as its own pass does.
  if (post.c2.z > 0.0) {
    let rc = bot_km() + ALTO_KM;
    let hit = sphere_hit(pos, sun, rc);
    if (hit.y > 0.0) {
      let p = pos + sun * hit.y;
      let up = p / rc;
      tau = tau + 2.4 * alto_dens_at(p, up, foot) / max(abs(dot(sun, up)), 0.2);
    }
  }
  // The sky march's extinction is set low so a cloud shades white to grey; real cumulus stops the
  // sun three times as hard, which is what makes a patch of shadow end at an edge.
  return cloud_shadow_transmit(tau * 3.0);
}
