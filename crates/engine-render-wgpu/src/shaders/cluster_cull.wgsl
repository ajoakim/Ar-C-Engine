// Clustered light culling (Phase 26, ADR-0038): one invocation per cluster lists the point and
// spot lights whose bounding sphere touches the cluster's view-space AABB. Line for line the
// arithmetic of `engine_render::assign_lights` (the CPU twin, f32). Lights are listed in
// ascending pool index, so the lists are deterministic.

struct Ext {
  mode: vec4<u32>,   // x mode, y pool light count, z directional count (first local light), w probes on
  grid: vec4<u32>,   // gx, gy, gz, max lights per cluster
  view: vec4<f32>,   // tan_x, tan_y, near, ln(far / near)
  right: vec4<f32>,
  up: vec4<f32>,
  fwd: vec4<f32>,
  local: vec4<f32>,
  slot_light: vec4<u32>,
  slot_tile: vec4<u32>,
  probe_origin: vec4<f32>,
  probe_dims: vec4<u32>,
  probe_params: vec4<f32>,
  local2: vec4<f32>,
  slot0: vec4<f32>,
  slot1: vec4<f32>,
  slot2: vec4<f32>,
  slot3: vec4<f32>,
};
struct Light { pos_kind: vec4<f32>, dir_range: vec4<f32>, color: vec4<f32>, cone: vec4<f32> };
@group(0) @binding(0) var<uniform> ext: Ext;
@group(0) @binding(1) var<storage, read> lights: array<Light>;
@group(0) @binding(2) var<storage, read_write> data: array<u32>;

const OPEN_FAR: f32 = 1.0e7;
const PAD_REL: f32 = 1.0e-3;
const PAD_ABS: f32 = 1.0e-2;

fn slice_depth(k: u32) -> f32 {
  return ext.view.z * exp(ext.view.w * f32(k) / f32(ext.grid.z));
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let gx = ext.grid.x;
  let gy = ext.grid.y;
  let gz = ext.grid.z;
  let cell = gid.x;
  if (cell >= gx * gy * gz) {
    return;
  }
  let ix = cell % gx;
  let iy = (cell / gx) % gy;
  let iz = cell / (gx * gy);
  var z0 = 0.0;
  if (iz > 0u) {
    z0 = slice_depth(iz);
  }
  var z1 = OPEN_FAR;
  if (iz + 1u < gz) {
    z1 = slice_depth(iz + 1u);
  }
  let nx0 = -1.0 + 2.0 * f32(ix) / f32(gx);
  let nx1 = -1.0 + 2.0 * f32(ix + 1u) / f32(gx);
  let ny1 = 1.0 - 2.0 * f32(iy) / f32(gy);
  let ny0 = 1.0 - 2.0 * f32(iy + 1u) / f32(gy);
  let tx = ext.view.x;
  let ty = ext.view.y;
  let bmin = vec3<f32>(
    min(min(nx0 * tx * z0, nx0 * tx * z1), min(nx1 * tx * z0, nx1 * tx * z1)),
    min(min(ny0 * ty * z0, ny0 * ty * z1), min(ny1 * ty * z0, ny1 * ty * z1)),
    z0);
  let bmax = vec3<f32>(
    max(max(nx0 * tx * z0, nx0 * tx * z1), max(nx1 * tx * z0, nx1 * tx * z1)),
    max(max(ny0 * ty * z0, ny0 * ty * z1), max(ny1 * ty * z0, ny1 * ty * z1)),
    z1);
  let stride = ext.grid.w + 1u;
  var count = 0u;
  for (var i = ext.mode.z; i < ext.mode.y; i = i + 1u) {
    let l = lights[i];
    // Shadowed local lights are evaluated separately (cone.z = 1).
    if (l.cone.z > 0.5) {
      continue;
    }
    let p = l.pos_kind.xyz;
    let c = vec3<f32>(dot(p, ext.right.xyz), dot(p, ext.up.xyz), dot(p, ext.fwd.xyz));
    let r = l.dir_range.w * (1.0 + PAD_REL) + PAD_ABS;
    let d = max(bmin - c, vec3<f32>(0.0)) + max(c - bmax, vec3<f32>(0.0));
    if (dot(d, d) <= r * r) {
      if (count < ext.grid.w) {
        data[cell * stride + 1u + count] = i;
      }
      count = count + 1u;
    }
  }
  // Unclamped: a count above the capacity is the overflow (the readers clamp).
  data[cell * stride] = count;
}
