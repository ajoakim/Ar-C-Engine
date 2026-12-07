// Froxel fog (Phase 28, VOL-01; CPU twin: engine_render::fog). View-aligned grid of
// gx x gy columns by gz exponential depth slices between `near` and `far`; element (x, y, z) of a
// volume buffer is at (z * gy + y) * gx + x. Prepended to the inject, light and integrate kernels.

struct FogU {
  inv_vp: mat4x4<f32>,
  prev_vp: mat4x4<f32>,
  motion: vec4<f32>,   // xyz camera motion since the previous frame (m), w: 1 when the history may be used
  grid: vec4<u32>,     // gx, gy, gz, unused
  depth: vec4<f32>,    // near, far, ln(far / near), history weight
  dens: vec4<f32>,     // uniform density, anisotropy g, camera height, ambient strength
  albedo: vec4<f32>,   // rgb albedo, slice jitter in [0, 1)
  up: vec4<f32>,
  layers: array<vec4<f32>, 4>, // density, base, falloff, top
  counts: vec4<u32>,   // layer count
};
@group(0) @binding(0) var<uniform> fog: FogU;

const PI: f32 = 3.14159265358979;

fn slice_z(kf: f32) -> f32 {
  return fog.depth.x * exp(fog.depth.z * kf / f32(fog.grid.z));
}

// The camera-relative point of clip position `ndc` on the near plane: its direction is the ray.
fn near_point(ndc: vec2<f32>) -> vec3<f32> {
  let p = fog.inv_vp * vec4<f32>(ndc, 1.0, 1.0);
  return p.xyz / p.w;
}

fn column_dir(x: u32, y: u32) -> vec3<f32> {
  let u = (f32(x) + 0.5) / f32(fog.grid.x);
  let v = (f32(y) + 0.5) / f32(fog.grid.y);
  return normalize(near_point(vec2<f32>(u * 2.0 - 1.0, 1.0 - v * 2.0)));
}

fn view_fwd() -> vec3<f32> {
  return normalize(near_point(vec2<f32>(0.0, 0.0)));
}

fn density_at(h: f32) -> f32 {
  var d = fog.dens.x;
  for (var i = 0u; i < fog.counts.x; i = i + 1u) {
    let l = fog.layers[i];
    if (h <= l.w) {
      d = d + l.x * exp(-l.z * max(h - l.y, 0.0));
    }
  }
  return max(d, 0.0);
}
