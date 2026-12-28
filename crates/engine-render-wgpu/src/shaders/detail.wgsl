// Close-range surface detail (v1.44, ADR-0157), embedded verbatim in the lit shader after
// anti_tile.wgsl (it uses that file's `macro_noise`). The CPU twins are
// `engine_render::detail_height`, `detail_gain`, `detail_fade` and `detail_slope`.
// Positions are in metres on the surface. No loop: three octaves written out.
fn detail_height(p: vec2<f32>) -> f32 {
  return 0.4 * macro_noise(p * 9.0, 0xD001u) + 0.35 * macro_noise(p * 31.0, 0xD002u) + 0.25 * macro_noise(p * 113.0, 0xD003u);
}
fn detail_gain(p: vec2<f32>) -> f32 {
  let m = 0.5 * macro_noise(p * 2.7, 0xD004u) + 0.3 * macro_noise(p * 13.0, 0xD005u) + 0.2 * macro_noise(p * 61.0, 0xD006u);
  return 0.78 + 0.44 * m;
}
fn detail_fade(distance: f32) -> f32 {
  let x = clamp((distance - 2.0) / 7.0, 0.0, 1.0);
  return 1.0 - x * x * (3.0 - 2.0 * x);
}
// The tangent-space tilt the relief adds: the negative height gradient times 12 mm of relief times `k`.
fn detail_slope(p: vec2<f32>, k: f32) -> vec2<f32> {
  let h = detail_height(p);
  let hx = detail_height(p + vec2<f32>(0.004, 0.0));
  let hy = detail_height(p + vec2<f32>(0.0, 0.004));
  let s = -k * 0.012 / 0.004;
  return vec2<f32>(s * (hx - h), s * (hy - h));
}
