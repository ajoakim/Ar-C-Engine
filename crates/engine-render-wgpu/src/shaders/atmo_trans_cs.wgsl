// Transmittance table (compute twin of fs_trans; CPU twin `transmittance_table`).
@group(0) @binding(1) var<storage, read_write> out_f32: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> out_f16: array<vec2<u32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= TRANS_W || gid.y >= TRANS_H) {
    return;
  }
  let bot = P.radii.x;
  let top = P.radii.y;
  let x_mu = f32(gid.x) / f32(TRANS_W - 1u);
  let x_r = f32(gid.y) / f32(TRANS_H - 1u);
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
  let len = dist_top(r, mu);
  let ds = len / 40.0;
  var tau = vec3<f32>(0.0);
  for (var k = 0.0; k < 40.0; k = k + 1.0) {
    let t = (k + 0.5) * ds;
    let rs = sqrt(max(t * t + 2.0 * r * mu * t + r * r, 0.0));
    tau = tau + medium_at(rs - bot).ext * ds;
  }
  let c = exp(-tau);
  let i = gid.y * TRANS_W + gid.x;
  out_f32[i] = vec4<f32>(c, 1.0);
  out_f16[i] = pack_texel(c);
}
