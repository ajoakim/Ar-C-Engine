// Ground cloud shadows (v1.29, ADR-0142): the maths shared by the mask pass (post.wgsl) and the
// forward lit shader (lit_textured.wgsl embeds this text verbatim; a test compares the two). The
// CPU twins are `engine_render::cloud_shadow_uv`, `cloud_shadow_edge` and `cloud_shadow_transmit`.
// The mask is an orthographic view along the sun: `rel` is camera-relative, `e1` and `e2` span the
// plane across the sun's rays, `inv_extent` is 1 / the window side in metres.
fn cloud_shadow_uv(rel: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, inv_extent: f32) -> vec2<f32> {
  return vec2<f32>(dot(rel, e1), dot(rel, e2)) * inv_extent + vec2<f32>(0.5);
}
fn cloud_shadow_edge(uv: vec2<f32>) -> f32 {
  let d = max(abs(uv.x - 0.5), abs(uv.y - 0.5)) * 2.0;
  let t = clamp((d - 0.8) / 0.2, 0.0, 1.0);
  return 1.0 - t * t * (3.0 - 2.0 * t);
}
fn cloud_shadow_transmit(tau: f32) -> f32 {
  return 0.12 + 0.88 * exp(-0.5 * tau);
}
fn cloud_shadow_ambient(s: f32) -> f32 {
  return 1.0 - 0.3 * (1.0 - s);
}
