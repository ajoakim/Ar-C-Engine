// Wind sway (v1.30, ADR-0143): the maths of the vertex displacement of foliage, embedded verbatim in
// the lit shader (a test compares the two). The CPU twins are `engine_render::wind_weight` and
// `wind_offset`. `ph` is the time angle over one period (the frame uniform carries `1 + ph`, 0 for no
// wind), `amp` the material's sway in metres, `weight` how much of it this vertex takes.
fn wind_weight(y: f32) -> f32 {
  let w = clamp(y * 0.08, 0.0, 1.0);
  return w * w;
}
// Ground cover (v1.31, ADR-0144): a material whose sway is negative moves like grass, flowers and
// ivy: the whole of it from a third of a metre up, not the 12 m of a tree.
fn wind_weight_low(y: f32) -> f32 {
  let w = clamp(y * 3.0, 0.0, 1.0);
  return w * w;
}
fn wind_offset(pos: vec3<f32>, phase: f32, ph: f32, amp: f32, weight: f32) -> vec3<f32> {
  let a = 10.0 * ph + phase + pos.y * 0.35;
  let b = 17.0 * ph + phase * 1.7 + pos.x * 0.5;
  let s = (sin(a) * 0.65 + sin(b) * 0.35 + 0.35) * amp * weight;
  return vec3<f32>(0.8 * s, 0.0, 0.6 * s);
}
