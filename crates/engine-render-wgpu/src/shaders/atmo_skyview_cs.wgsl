// Sky-view table (CPU twin `skyview_table`): sky radiance per unit sun irradiance for the camera
// radius and sun zenith cosine in P.view; column = azimuth from the sun (0..pi), row = skyview_mu.
@group(0) @binding(1) var<storage, read> trans: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> ms: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> out_f32: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> out_f16: array<vec2<u32>>;

const SV_W: u32 = 96u;
const SV_H: u32 = 48u;

fn ms_texel(x: u32, y: u32) -> vec3<f32> {
  return ms[y * MS_N + x].xyz;
}

fn ms_lookup(mu_s: f32, r_in: f32) -> vec3<f32> {
  let bot = P.radii.x;
  let top = P.radii.y;
  let r = clamp(r_in, bot, top);
  let fx = clamp(mu_s * 0.5 + 0.5, 0.0, 1.0) * f32(MS_N - 1u);
  let fy = clamp((r - bot) / (top - bot), 0.0, 1.0) * f32(MS_N - 1u);
  let x0 = u32(floor(fx));
  let y0 = u32(floor(fy));
  let x1 = min(x0 + 1u, MS_N - 1u);
  let y1 = min(y0 + 1u, MS_N - 1u);
  let tx = fx - f32(x0);
  let ty = fy - f32(y0);
  let a = mix(ms_texel(x0, y0), ms_texel(x1, y0), tx);
  let b = mix(ms_texel(x0, y1), ms_texel(x1, y1), tx);
  return mix(a, b, ty);
}

fn rayleigh_ph(c: f32) -> f32 {
  return 3.0 / (16.0 * PI) * (1.0 + c * c);
}

fn mie_ph(c: f32, g: f32) -> f32 {
  let g2 = g * g;
  let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
  return k * (1.0 + c * c) / pow(max(1.0 + g2 - 2.0 * g * c, 1.0e-4), 1.5);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= SV_W || gid.y >= SV_H) {
    return;
  }
  let bot = P.radii.x;
  let r = P.view.x;
  let mu_s = P.view.y;
  let sun = vec3<f32>(sqrt(max(1.0 - mu_s * mu_s, 0.0)), mu_s, 0.0);
  let p0 = vec3<f32>(0.0, r, 0.0);
  let sv = 1.0 - 2.0 * f32(gid.y) / f32(SV_H - 1u);
  let mu = sv * abs(sv);
  let sin_t = sqrt(max(1.0 - mu * mu, 0.0));
  let phi = f32(gid.x) / f32(SV_W - 1u) * PI;
  let dir = vec3<f32>(sin_t * cos(phi), mu, sin_t * sin(phi));
  let gd = dist_ground(r, mu);
  var tmax = dist_top(r, mu);
  if (gd > 0.0) {
    tmax = gd;
  }
  let ds = tmax / 32.0;
  let cos_vs = dot(dir, sun);
  let ph_r = rayleigh_ph(cos_vs);
  let ph_m = mie_ph(cos_vs, P.mie.w);
  var thr = vec3<f32>(1.0);
  var ls = vec3<f32>(0.0);
  for (var s = 0.0; s < 32.0; s = s + 1.0) {
    let p = p0 + dir * ((s + 0.5) * ds);
    let rs = length(p);
    let m = medium_at(rs - bot);
    let step_t = exp(-m.ext * ds);
    let mus = dot(p, sun) / rs;
    let tsun = trans_lookup(rs, mus) * sun_vis(rs, mus);
    let sc = tsun * (m.sr * ph_r + vec3<f32>(m.sm * ph_m)) + ms_lookup(mus, rs) * (m.sr + vec3<f32>(m.sm));
    let integ = (vec3<f32>(1.0) - step_t) / max(m.ext, vec3<f32>(1.0e-9));
    ls = ls + thr * sc * integ;
    thr = thr * step_t;
  }
  let i = gid.y * SV_W + gid.x;
  out_f32[i] = vec4<f32>(ls, 1.0);
  out_f16[i] = pack_texel(ls);
}
