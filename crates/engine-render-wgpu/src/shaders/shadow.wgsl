// Depth-only cascade pass (Phase 25). `cascade.vp` maps camera-relative world positions to the
// light's clip space; draws use the same per-draw uniform as the scene pass (`model` is the
// camera-relative model matrix), instances read their camera-relative model from the bucket's
// storage buffer (every instance, not only the camera-visible ones).
struct Cascade { vp: mat4x4<f32> };
struct Draw { mvp: mat4x4<f32>, model: mat4x4<f32>, normal: mat3x3<f32>, base_color: vec4<f32>, params: vec4<f32> };
@group(0) @binding(0) var<uniform> cascade: Cascade;
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var<storage, read> inst_models: array<mat4x4<f32>>;
// The instances a shadow layer draws: the layer's own cull result, or the identity list.
@group(2) @binding(1) var<storage, read> inst_visible: array<u32>;
struct VsIn { @location(0) pos: vec3<f32> };
struct VsMorphIn { @location(0) pos: vec3<f32>, @location(3) mpos: vec3<f32> };
@vertex fn vs_shadow(i: VsIn) -> @builtin(position) vec4<f32> {
  return cascade.vp * (draw.model * vec4<f32>(i.pos, 1.0));
}
@vertex fn vs_shadow_morph(i: VsMorphIn) -> @builtin(position) vec4<f32> {
  let p = mix(i.pos, i.mpos, draw.params.x);
  return cascade.vp * (draw.model * vec4<f32>(p, 1.0));
}
@vertex fn vs_shadow_instanced(i: VsIn, @builtin(instance_index) ii: u32) -> @builtin(position) vec4<f32> {
  return cascade.vp * (inst_models[inst_visible[ii]] * vec4<f32>(i.pos, 1.0));
}
