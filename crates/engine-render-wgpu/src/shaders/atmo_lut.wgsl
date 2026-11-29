// Precomputed tables of the atmosphere (plan 15-02): transmittance and multiple scattering.
// Prepended with atmosphere.wgsl.

// Transmittance from a point to the top of the atmosphere along a direction, by midpoint
// integration of the extinction (Bruneton and Neyret 2008).
@fragment fn fs_trans(i: FsIn) -> @location(0) vec4<f32> {
  let bot = bot_km();
  let top = top_km();
  let x_mu = clamp(sub_to_unit(i.pos.x / TRANS_W, TRANS_W), 0.0, 1.0);
  let x_r = clamp(sub_to_unit(i.pos.y / TRANS_H, TRANS_H), 0.0, 1.0);
  let h = sqrt(max(top * top - bot * bot, 0.0));
  let rho = h * x_r;
  let r = sqrt(rho * rho + bot * bot);
  let d_min = top - r;
  let d_max = rho + h;
  let d = d_min + x_mu * (d_max - d_min);
  var mu = 1.0;
  if (d > 0.0) {
    mu = clamp((h * h - rho * rho - d * d) / (2.0 * r * d), -1.0, 1.0);
  }
  let len = dist_to_top(r, mu);
  let ds = len / 40.0;
  var tau = vec3<f32>(0.0);
  for (var k = 0.0; k < 40.0; k = k + 1.0) {
    let t = (k + 0.5) * ds;
    let rs = sqrt(max(t * t + 2.0 * r * mu * t + r * r, 0.0));
    tau = tau + sample_medium(rs - bot).ext * ds;
  }
  return vec4<f32>(exp(-tau), 1.0);
}

// Multiple scattering (Hillaire 2020): for a point at radius r and a sun at zenith cosine mu_s,
// the radiance of the second order scattering per unit scattering coefficient, summed over the
// geometric series of higher orders with the average scattering albedo f_ms:
//   psi = L_2 / (1 - f_ms),  L_2 = mean over directions of the single-scattered radiance,
// each scattering event treated as isotropic. The sun has unit irradiance here.
@fragment fn fs_ms(i: FsIn) -> @location(0) vec4<f32> {
  let bot = bot_km();
  let top = top_km();
  let mu_s = clamp(sub_to_unit(i.pos.x / MS_SIZE, MS_SIZE) * 2.0 - 1.0, -1.0, 1.0);
  let r = bot + clamp(sub_to_unit(i.pos.y / MS_SIZE, MS_SIZE), 0.0, 1.0) * (top - bot);
  let sun = vec3<f32>(sqrt(max(1.0 - mu_s * mu_s, 0.0)), mu_s, 0.0);
  let p0 = vec3<f32>(0.0, r, 0.0);
  var l2 = vec3<f32>(0.0);
  var fms = vec3<f32>(0.0);
  for (var a = 0.0; a < 8.0; a = a + 1.0) {
    for (var b = 0.0; b < 8.0; b = b + 1.0) {
      let cz = 1.0 - 2.0 * (a + 0.5) / 8.0;
      let sz = sqrt(max(1.0 - cz * cz, 0.0));
      let ph = 2.0 * PI * (b + 0.5) / 8.0;
      let dir = vec3<f32>(sz * cos(ph), cz, sz * sin(ph));
      let gd = dist_to_ground(r, cz);
      var tmax = dist_to_top(r, cz);
      if (gd > 0.0) {
        tmax = gd;
      }
      let ds = tmax / 20.0;
      var thr = vec3<f32>(1.0);
      var ls = vec3<f32>(0.0);
      var fm = vec3<f32>(0.0);
      for (var s = 0.0; s < 20.0; s = s + 1.0) {
        let p = p0 + dir * ((s + 0.5) * ds);
        let rs = length(p);
        let m = sample_medium(rs - bot);
        let scat = m.sr + vec3<f32>(m.sm);
        let step_t = exp(-m.ext * ds);
        let mus = dot(p, sun) / rs;
        let tsun = trans_lookup(rs, mus) * sun_visibility(rs, mus);
        let integ = (vec3<f32>(1.0) - step_t) / max(m.ext, vec3<f32>(1.0e-9));
        ls = ls + thr * tsun * scat * (1.0 / (4.0 * PI)) * integ;
        fm = fm + thr * scat * integ;
        thr = thr * step_t;
      }
      if (gd > 0.0) {
        let pg = p0 + dir * gd;
        let mug = dot(pg, sun) / length(pg);
        let tsun = trans_lookup(bot, mug) * sun_visibility(bot, mug);
        ls = ls + thr * tsun * max(mug, 0.0) * post.a_ground.xyz / PI;
      }
      l2 = l2 + ls;
      fms = fms + fm;
    }
  }
  l2 = l2 / 64.0;
  fms = fms / 64.0;
  let psi = l2 / (vec3<f32>(1.0) - min(fms, vec3<f32>(0.99)));
  return vec4<f32>(psi, 1.0);
}

// Sky irradiance on a horizontal plane (plan 15-03): for a point at radius r and a sun at zenith
// cosine mu_s, the cosine-weighted integral over the upper hemisphere of the sky radiance (single
// scattering with both phase functions plus the multiple-scattering term), per unit sun
// irradiance. Cosine-weighted directions (z = sqrt(u)) make the integral pi times the mean.
@fragment fn fs_irr(i: FsIn) -> @location(0) vec4<f32> {
  let bot = bot_km();
  let top = top_km();
  let mu_s = clamp(sub_to_unit(i.pos.x / MS_SIZE, MS_SIZE) * 2.0 - 1.0, -1.0, 1.0);
  let r = bot + clamp(sub_to_unit(i.pos.y / MS_SIZE, MS_SIZE), 0.0, 1.0) * (top - bot);
  let sun = vec3<f32>(sqrt(max(1.0 - mu_s * mu_s, 0.0)), mu_s, 0.0);
  let p0 = vec3<f32>(0.0, r, 0.0);
  var acc = vec3<f32>(0.0);
  for (var a = 0.0; a < 8.0; a = a + 1.0) {
    for (var b = 0.0; b < 8.0; b = b + 1.0) {
      let cz = sqrt((a + 0.5) / 8.0);
      let sz = sqrt(max(1.0 - cz * cz, 0.0));
      let ph = 2.0 * PI * (b + 0.5) / 8.0;
      let dir = vec3<f32>(sz * cos(ph), cz, sz * sin(ph));
      let len = dist_to_top(r, cz);
      let cos_vs = dot(dir, sun);
      let ph_r = rayleigh_phase(cos_vs);
      let ph_m = mie_phase(cos_vs, post.a_mie.w);
      var thr = vec3<f32>(1.0);
      var ls = vec3<f32>(0.0);
      for (var s = 0.0; s < 16.0; s = s + 1.0) {
        let y0 = s / 16.0;
        let y1 = (s + 1.0) / 16.0;
        let ta = len * y0 * y0;
        let tb = len * y1 * y1;
        let ds = tb - ta;
        let p = p0 + dir * (0.5 * (ta + tb));
        let rs = length(p);
        let m = sample_medium(rs - bot);
        let step_t = exp(-m.ext * ds);
        let mus = dot(p, sun) / rs;
        let tsun = trans_lookup(rs, mus) * sun_visibility(rs, mus);
        let ms = ms_lookup(mus, rs);
        let sc = tsun * (m.sr * ph_r + vec3<f32>(m.sm * ph_m)) + ms * (m.sr + vec3<f32>(m.sm));
        let integ = (vec3<f32>(1.0) - step_t) / max(m.ext, vec3<f32>(1.0e-9));
        ls = ls + thr * sc * integ;
        thr = thr * step_t;
      }
      acc = acc + ls;
    }
  }
  return vec4<f32>(acc * (PI / 64.0), 1.0);
}
