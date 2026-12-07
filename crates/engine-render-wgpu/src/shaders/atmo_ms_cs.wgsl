// Multiple-scattering table (compute twin of fs_ms; CPU twin `multiscatter_table`).
@group(0) @binding(1) var<storage, read> trans: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> out_f32: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> out_f16: array<vec2<u32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= MS_N || gid.y >= MS_N) {
    return;
  }
  let bot = P.radii.x;
  let top = P.radii.y;
  let mu_s = clamp(f32(gid.x) / f32(MS_N - 1u) * 2.0 - 1.0, -1.0, 1.0);
  let r = bot + f32(gid.y) / f32(MS_N - 1u) * (top - bot);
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
      let gd = dist_ground(r, cz);
      var tmax = dist_top(r, cz);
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
        let m = medium_at(rs - bot);
        let scat = m.sr + vec3<f32>(m.sm);
        let step_t = exp(-m.ext * ds);
        let mus = dot(p, sun) / rs;
        let tsun = trans_lookup(rs, mus) * sun_vis(rs, mus);
        let integ = (vec3<f32>(1.0) - step_t) / max(m.ext, vec3<f32>(1.0e-9));
        ls = ls + thr * tsun * scat * (1.0 / (4.0 * PI)) * integ;
        fm = fm + thr * scat * integ;
        thr = thr * step_t;
      }
      if (gd > 0.0) {
        let pg = p0 + dir * gd;
        let mug = dot(pg, sun) / length(pg);
        let tsun = trans_lookup(bot, mug) * sun_vis(bot, mug);
        ls = ls + thr * tsun * max(mug, 0.0) * P.ground.xyz / PI;
      }
      l2 = l2 + ls;
      fms = fms + fm;
    }
  }
  l2 = l2 / 64.0;
  fms = fms / 64.0;
  let psi = l2 / (vec3<f32>(1.0) - min(fms, vec3<f32>(0.99)));
  let i = gid.y * MS_N + gid.x;
  out_f32[i] = vec4<f32>(psi, 1.0);
  out_f16[i] = pack_texel(psi);
}
