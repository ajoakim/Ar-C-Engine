// Bilinear transmittance fetch over the f32 storage table (the sampler of the sky pass spelled
// out). Prepended after atmo_cs_common.wgsl; the kernel declares `trans` at binding 1.

fn trans_texel(x: u32, y: u32) -> vec3<f32> {
  return trans[y * TRANS_W + x].xyz;
}

fn trans_lookup(r_in: f32, mu_in: f32) -> vec3<f32> {
  let bot = P.radii.x;
  let top = P.radii.y;
  let r = clamp(r_in, bot, top);
  let mu = clamp(mu_in, -1.0, 1.0);
  let h = sqrt(max(top * top - bot * bot, 0.0));
  let rho = sqrt(max(r * r - bot * bot, 0.0));
  let d = dist_top(r, mu);
  let d_min = top - r;
  let d_max = rho + h;
  let x_mu = clamp((d - d_min) / max(d_max - d_min, 1.0e-6), 0.0, 1.0);
  let x_r = clamp(rho / h, 0.0, 1.0);
  let fx = x_mu * f32(TRANS_W - 1u);
  let fy = x_r * f32(TRANS_H - 1u);
  let x0 = u32(floor(fx));
  let y0 = u32(floor(fy));
  let x1 = min(x0 + 1u, TRANS_W - 1u);
  let y1 = min(y0 + 1u, TRANS_H - 1u);
  let tx = fx - f32(x0);
  let ty = fy - f32(y0);
  let a = mix(trans_texel(x0, y0), trans_texel(x1, y0), tx);
  let b = mix(trans_texel(x0, y1), trans_texel(x1, y1), tx);
  return mix(a, b, ty);
}
