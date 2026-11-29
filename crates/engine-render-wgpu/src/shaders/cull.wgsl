// Horizon and frustum culling of drawn cells into indexed indirect draw arguments (ADR-0028).
// Line for line the arithmetic of `engine_render::cull_visible` (the CPU twin, f32).

struct Frame {
  planes: array<vec4<f32>, 6>,
  eye: vec4<f32>,    // xyz eye position (planet centred), w eye radius
  misc: vec4<f32>,   // x occluder radius, y has frustum (0 or 1), z horizon slack
  count: vec4<u32>,  // x item count
};

struct Item {
  b0: vec4<f32>,     // xyz cone axis, w cos of the half angle
  b1: vec4<f32>,     // x sin of the half angle, y mid radius, z max radius, w bound radius
  draw: vec4<u32>,   // x first index, y index count
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> items: array<Item>;
// Five u32 per item: index count, instance count, first index, base vertex, first instance.
@group(0) @binding(2) var<storage, read_write> args: array<u32>;

fn is_visible(it: Item) -> bool {
  let occluder = frame.misc.x;
  let slack = frame.misc.z;
  let e_len = frame.eye.w;
  let dir = it.b0.xyz;
  let cos_delta = it.b0.w;
  let sin_delta = it.b1.x;
  let mid_radius = it.b1.y;
  let max_radius = it.b1.z;
  let bound_radius = it.b1.w;
  if (e_len <= 0.0) {
    return true;
  }
  let cos_t = dot(frame.eye.xyz, dir) / e_len;
  // The cell under the camera is never culled.
  if (cos_t >= cos_delta - slack) {
    return true;
  }
  if (occluder > 0.0 && e_len > occluder && max_radius > occluder) {
    let s2 = 1.0 - cos_t * cos_t;
    var sin_t = 0.0;
    if (s2 > 0.0) { sin_t = sqrt(s2); }
    let cos_phi = cos_t * cos_delta + sin_t * sin_delta;
    let cos_ae = occluder / e_len;
    let sin_ae = sqrt(max(1.0 - cos_ae * cos_ae, 0.0));
    let cos_a1 = occluder / max_radius;
    let sin_a1 = sqrt(max(1.0 - cos_a1 * cos_a1, 0.0));
    let cos_sum = cos_ae * cos_a1 - sin_ae * sin_a1;
    if (cos_phi < cos_sum - slack) {
      return false;
    }
  }
  if (frame.misc.y > 0.5) {
    let c = dir * mid_radius - frame.eye.xyz;
    for (var k = 0u; k < 6u; k = k + 1u) {
      let p = frame.planes[k];
      if (p.x * c.x + p.y * c.y + p.z * c.z + p.w < -bound_radius) {
        return false;
      }
    }
  }
  return true;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  if (i >= frame.count.x) {
    return;
  }
  let it = items[i];
  var instances = 0u;
  if (is_visible(it)) {
    instances = 1u;
  }
  let o = i * 5u;
  args[o] = it.draw.y;
  args[o + 1u] = instances;
  args[o + 2u] = it.draw.x;
  args[o + 3u] = 0u;
  args[o + 4u] = 0u;
}
