// Depth-only cascade pass for alpha-masked casters (v1.22). A glTF `MASK` material (cutoff in the
// PBR factor uniform, `pbr.c.z`) must cast the shadow of its cut-out, not of its whole quad: the
// fragment stage samples the base-colour alpha (map times the draw's factor, the same product the
// lit shader tests) and discards below the cutoff. CPU twin: `engine_render::alpha_test_passes`.
// Bindings follow the lit shader: group 1 the draw uniform, group 2 the material, group 3 the
// instance models (instanced buckets only).
struct Cascade { vp: mat4x4<f32> };
struct Draw { mvp: mat4x4<f32>, model: mat4x4<f32>, normal: mat3x3<f32>, base_color: vec4<f32>, params: vec4<f32> };
struct PbrParams { a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32> };
@group(0) @binding(0) var<uniform> cascade: Cascade;
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var base_tex: texture_2d<f32>;
@group(2) @binding(4) var<uniform> pbr: PbrParams;
@group(2) @binding(5) var pbr_smp: sampler;
@group(3) @binding(0) var<storage, read> inst_models: array<mat4x4<f32>>;
@group(3) @binding(1) var<storage, read> inst_visible: array<u32>;
struct VsIn { @location(0) pos: vec3<f32>, @location(2) uv: vec2<f32> };
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_shadow_masked(i: VsIn) -> VsOut {
  var o: VsOut;
  o.clip = cascade.vp * (draw.model * vec4<f32>(i.pos, 1.0));
  o.uv = i.uv;
  return o;
}
@vertex fn vs_shadow_masked_instanced(i: VsIn, @builtin(instance_index) ii: u32) -> VsOut {
  var o: VsOut;
  o.clip = cascade.vp * (inst_models[inst_visible[ii]] * vec4<f32>(i.pos, 1.0));
  o.uv = i.uv;
  return o;
}
@fragment fn fs_shadow_masked(i: VsOut) {
  let a = textureSample(base_tex, pbr_smp, i.uv).a * draw.base_color.a;
  if (pbr.c.z > 0.0 && a < pbr.c.z) {
    discard;
  }
}
