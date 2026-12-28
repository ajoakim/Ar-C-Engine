// Frustum, distance and (optionally) depth-pyramid culling of instances into per-bucket visible
// lists and indirect draw arguments (Phase 24). The first part is line for line
// `engine_render::instance_visible` (the CPU twin, f32).
//
// mode 0: frustum and distance.
// mode 1 (occlusion phase 1): as 0 and the instance was visible last frame (`state`).
// mode 2 (occlusion phase 2): frustum, distance, then the depth pyramid built from the depth of
//   the scene plus phase 1; instances not drawn in phase 1 that pass are appended; `state`
//   becomes this frame's visibility for the next frame.
//
// Three entry points in one compute pass make the visible lists deterministic and in instance
// order (ADR-0121); no output position depends on the order in which invocations retire:
//   cull_flags   one flag per instance, the sum of the flags of each workgroup;
//   scan_sums    exclusive prefix sum over the workgroup sums (one workgroup);
//   scatter      instance i with flag 1 lands at (its rank among the flags) minus (the rank of its
//                bucket's first instance), and the bucket's first instance writes the count.

struct Frame {
  planes: array<vec4<f32>, 6>,
  view_proj: mat4x4<f32>,
  params: vec4<f32>,  // x distance limit (0 none), y,z size of pyramid level 0, w level count
  counts: vec4<u32>,  // x instances, y buckets, z mode, w first word of this phase in `args`
};
struct Batch {
  sphere: vec4<f32>,  // local bounding sphere centre and radius
  // x first instance, y instance count, z the bucket's index in `args` (the table is sorted by
  // first instance; slots between two buckets belong to none and are never visible)
  range: vec4<u32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> models: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read> batches: array<Batch>;
// Five u32 per bucket: index count, instance count, first index, base vertex, first instance.
@group(0) @binding(3) var<storage, read_write> args: array<u32>;
@group(0) @binding(4) var<storage, read_write> visible: array<u32>;
@group(0) @binding(5) var<storage, read_write> state: array<u32>;
@group(0) @binding(6) var hzb: texture_2d<f32>;
@group(0) @binding(7) var<storage, read_write> flags: array<u32>;
// One word per workgroup of 64 instances, then the total; exclusive prefix sums after scan_sums.
@group(0) @binding(8) var<storage, read_write> sums: array<u32>;

var<workgroup> sh: array<u32, 64>;
var<workgroup> part: array<u32, 256>;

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

// Number of flags set before instance `j` (`j` may be the instance count).
fn rank(j: u32) -> u32 {
  let n = frame.counts.x;
  if (j >= n) {
    return sums[(n + 63u) / 64u];
  }
  let w = j / 64u;
  var r = sums[w];
  for (var k = w * 64u; k < j; k = k + 1u) {
    r = r + flags[k];
  }
  return r;
}

@compute @workgroup_size(64)
fn cull_flags(
  @builtin(global_invocation_id) gid: vec3<u32>,
  @builtin(local_invocation_index) li: u32,
  @builtin(workgroup_id) wid: vec3<u32>,
) {
  let i = gid.x;
  var f = 0u;
  if (i < frame.counts.x) {
    let b = bucket_of(i);
    let inside = i < batches[b].range.x + batches[b].range.y;
    let m = models[i];
    let c = (m * vec4<f32>(batches[b].sphere.xyz, 1.0)).xyz;
    let sc = max(length(m[0].xyz), max(length(m[1].xyz), length(m[2].xyz)));
    let s = vec4<f32>(c, batches[b].sphere.w * sc);
    let mode = frame.counts.z;
    let seen = in_view(s);
    var want = false;
    if (mode == 0u) {
      want = seen;
    } else if (mode == 1u) {
      want = seen && state[i] == 1u;
    } else {
      let was = state[i] == 1u;
      let ok = seen && inside && !occluded(s);
      state[i] = select(0u, 1u, ok);
      want = ok && !was;
    }
    f = select(0u, 1u, want && inside);
    flags[i] = f;
  }
  sh[li] = f;
  workgroupBarrier();
  if (li == 0u) {
    var total = 0u;
    for (var k = 0u; k < 64u; k = k + 1u) {
      total = total + sh[k];
    }
    sums[wid.x] = total;
  }
}

@compute @workgroup_size(256)
fn scan_sums(@builtin(local_invocation_index) t: u32) {
  let groups = (frame.counts.x + 63u) / 64u;
  let chunk = (groups + 255u) / 256u;
  let lo = min(t * chunk, groups);
  let hi = min(lo + chunk, groups);
  var s = 0u;
  for (var e = lo; e < hi; e = e + 1u) {
    s = s + sums[e];
  }
  part[t] = s;
  workgroupBarrier();
  var before = 0u;
  for (var k = 0u; k < t; k = k + 1u) {
    before = before + part[k];
  }
  var run = before;
  for (var e = lo; e < hi; e = e + 1u) {
    let v = sums[e];
    sums[e] = run;
    run = run + v;
  }
  if (t == 255u) {
    sums[groups] = run;
  }
}

@compute @workgroup_size(64)
fn scatter(
  @builtin(global_invocation_id) gid: vec3<u32>,
  @builtin(local_invocation_index) li: u32,
  @builtin(workgroup_id) wid: vec3<u32>,
) {
  let i = gid.x;
  let live = i < frame.counts.x;
  var f = 0u;
  if (live) {
    f = flags[i];
  }
  sh[li] = f;
  workgroupBarrier();
  if (!live) {
    return;
  }
  var mine = sums[wid.x];
  for (var k = 0u; k < li; k = k + 1u) {
    mine = mine + sh[k];
  }
  let b = bucket_of(i);
  let first = batches[b].range.x;
  if (f == 1u) {
    visible[first + mine - rank(first)] = i;
  }
  if (i == first) {
    args[frame.counts.w + batches[b].range.z * 5u + 1u] = rank(first + batches[b].range.y) - mine;
  }
}
