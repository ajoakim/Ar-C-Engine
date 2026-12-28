// Moves the persistent instance models (relative to an anchor, uploaded when a bucket changes)
// to the camera: out = in with `offset` added to the translation column, one f32 add per
// component, exactly what the CPU twin `Mat4::w_axis + offset` does (ADR-0162).

struct Rebase {
  offset: vec4<f32>,  // xyz: the vector from the camera to the anchor
  count: vec4<u32>,   // x: instances
};

@group(0) @binding(0) var<uniform> frame: Rebase;
@group(0) @binding(1) var<storage, read> anchored: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read_write> models: array<mat4x4<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  let i = id.x;
  if (i >= frame.count.x) {
    return;
  }
  var m = anchored[i];
  m[3] = vec4<f32>(m[3].xyz + frame.offset.xyz, m[3].w);
  models[i] = m;
}
