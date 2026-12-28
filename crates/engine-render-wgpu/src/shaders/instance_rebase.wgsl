// Moves the persistent instance models (relative to an anchor, uploaded when a bucket changes)
// to the camera (ADR-0162). The translation of a model is two f32: `m[3].xyz` and, in the unused
// bottom row, `m[0].w, m[1].w, m[2].w` (the rounding error of the first). The camera offset is
// split the same way. `rebase` is `engine_render::rebase_model`, operation for operation: a
// two-sum of the high parts, then the low parts added to its error, then to the sum.
//
// The two-sum is zero in real arithmetic, and a shader compiler may treat float adds as real
// arithmetic (Vulkan allows it; the Intel driver does it: the result was off by an ulp in half
// the cases). `one`, a 1.0 the compiler cannot see, is multiplied into the intermediate sums so
// that nothing in the chain can be simplified; multiplying by 1.0 changes no value.

fn two_sum(a: f32, b: f32, one: f32) -> vec2<f32> {
  let s = (a + b) * one;
  let bb = (s - a) * one;
  return vec2<f32>(s, (a - (s - bb)) + (b - bb));
}

fn rebase(m: mat4x4<f32>, hi: vec3<f32>, lo: vec3<f32>, one: f32) -> mat4x4<f32> {
  let x = two_sum(m[3].x, hi.x, one);
  let y = two_sum(m[3].y, hi.y, one);
  let z = two_sum(m[3].z, hi.z, one);
  let t = vec3<f32>(
    x.x + (x.y + (m[0].w + lo.x)),
    y.x + (y.y + (m[1].w + lo.y)),
    z.x + (z.y + (m[2].w + lo.z)));
  return mat4x4<f32>(
    vec4<f32>(m[0].xyz, 0.0),
    vec4<f32>(m[1].xyz, 0.0),
    vec4<f32>(m[2].xyz, 0.0),
    vec4<f32>(t, m[3].w));
}

// ---- kernel
struct Rebase {
  offset_hi: vec4<f32>,  // xyz: the vector from the camera to the anchor, w: 1.0 (see two_sum)
  offset_lo: vec4<f32>,
  count: vec4<u32>,      // x: instances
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
  models[i] = rebase(anchored[i], frame.offset_hi.xyz, frame.offset_lo.xyz, frame.offset_hi.w);
}
