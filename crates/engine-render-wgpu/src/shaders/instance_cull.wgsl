// Frustum, distance and (optionally) depth-pyramid culling of instances into per-bucket visible
// lists and indirect draw arguments (Phase 24). The first part is line for line
// `engine_render::instance_visible` (the CPU twin, f32).
//
// mode 0: frustum and distance.
// mode 1 (occlusion phase 1): as 0 and the instance was visible last frame (`state`).
// mode 2 (occlusion phase 2): frustum, distance, then the depth pyramid built from the depth of
//   the scene plus phase 1; instances not drawn in phase 1 that pass are appended; `state`
//   becomes this frame's visibility for the next frame.

struct Frame {
  planes: array<vec4<f32>, 6>,
  view_proj: mat4x4<f32>,
  params: vec4<f32>,  // x distance limit (0 none), y,z size of pyramid level 0, w level count
  counts: vec4<u32>,  // x instances, y buckets, z mode, w first word of this phase in `args`
};
struct Batch {
  sphere: vec4<f32>,  // local bounding sphere centre and radius
  range: vec4<u32>,   // x first instance, y instance count
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> models: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read> batches: array<Batch>;
// Five u32 per bucket: index count, instance count, first index, base vertex, first instance.
@group(0) @binding(3) var<storage, read_write> args: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> visible: array<u32>;
@group(0) @binding(5) var<storage, read_write> state: array<u32>;
@group(0) @binding(6) var hzb: texture_2d<f32>;

fn bucket_of(i: u32) -> u32 {
  var lo = 0u;
  var hi = frame.counts.y;
  while (hi - lo > 1u) {
    let mid = (lo + hi) / 2u;
    if (batches[mid].range.x <= i) { lo = mid; } else { hi = mid; }
  }
  return lo;
}

fn in_view(s: vec4<f32>) -> bool {
  for (var k = 0u; k < 6u; k = k + 1u) {
    let p = frame.planes[k];
    if (p.x * s.x + p.y * s.y + p.z * s.z + p.w < -s.w) {
      return false;
    }
  }
  return !(frame.params.x > 0.0 && length(s.xyz) - s.w > frame.params.x);
}

// Whether the pyramid proves the sphere hidden: the nearest depth of the sphere's bounding box
// is farther than the farthest "nearest surface" over the texels it covers (reverse-Z: larger is
// nearer, the pyramid keeps the minimum).
fn occluded(s: vec4<f32>) -> bool {
  var lo = vec2<f32>(1.0e30);
  var hi = vec2<f32>(-1.0e30);
  var near_z = -1.0e30;
  for (var k = 0u; k < 8u; k = k + 1u) {
    let o = vec3<f32>(
      select(-s.w, s.w, (k & 1u) != 0u),
      select(-s.w, s.w, (k & 2u) != 0u),
      select(-s.w, s.w, (k & 4u) != 0u));
    let c = frame.view_proj * vec4<f32>(s.xyz + o, 1.0);
    if (c.w <= 1.0e-3) {
      return false;
    }
    let n = c.xyz / c.w;
    lo = min(lo, n.xy);
    hi = max(hi, n.xy);
    near_z = max(near_z, n.z);
  }
  let uv_lo = clamp(vec2<f32>(lo.x * 0.5 + 0.5, 0.5 - hi.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
  let uv_hi = clamp(vec2<f32>(hi.x * 0.5 + 0.5, 0.5 - lo.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
  let ext = (uv_hi - uv_lo) * frame.params.yz;
  let levels = i32(frame.params.w);
  let lvl = clamp(i32(ceil(log2(max(max(ext.x, ext.y), 1.0)))), 0, levels - 1);
  let dims = vec2<f32>(textureDimensions(hzb, lvl));
  let p0 = vec2<i32>(clamp(uv_lo * dims, vec2<f32>(0.0), dims - vec2<f32>(1.0)));
  let p1 = vec2<i32>(clamp(uv_hi * dims, vec2<f32>(0.0), dims - vec2<f32>(1.0)));
  let d = min(
    min(textureLoad(hzb, vec2<i32>(p0.x, p0.y), lvl).x, textureLoad(hzb, vec2<i32>(p1.x, p0.y), lvl).x),
    min(textureLoad(hzb, vec2<i32>(p0.x, p1.y), lvl).x, textureLoad(hzb, vec2<i32>(p1.x, p1.y), lvl).x));
  return near_z < d * 0.999;
}

fn append(b: u32, i: u32) {
  let slot = atomicAdd(&args[frame.counts.w + b * 5u + 1u], 1u);
  visible[batches[b].range.x + slot] = i;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  if (i >= frame.counts.x) {
    return;
  }
  let b = bucket_of(i);
  let m = models[i];
  let c = (m * vec4<f32>(batches[b].sphere.xyz, 1.0)).xyz;
  let sc = max(length(m[0].xyz), max(length(m[1].xyz), length(m[2].xyz)));
  let s = vec4<f32>(c, batches[b].sphere.w * sc);
  let mode = frame.counts.z;
  let seen = in_view(s);
  if (mode == 0u) {
    if (seen) { append(b, i); }
  } else if (mode == 1u) {
    if (seen && state[i] == 1u) { append(b, i); }
  } else {
    let was = state[i] == 1u;
    let ok = seen && !occluded(s);
    state[i] = select(0u, 1u, ok);
    if (ok && !was) { append(b, i); }
  }
}
