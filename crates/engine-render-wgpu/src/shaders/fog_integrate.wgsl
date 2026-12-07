// Integrate: front to back along each column with the energy-conserving slice integral
// (CPU twin `fog_integrate_ray`). Output per slice: scattering rgb and transmittance accumulated
// up to the far boundary of the slice.
@group(0) @binding(1) var<storage, read> lit: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> volume: array<vec4<f32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= fog.grid.x || gid.y >= fog.grid.y) {
    return;
  }
  let cosf = dot(column_dir(gid.x, gid.y), view_fwd());
  var l = vec3<f32>(0.0);
  var t = 1.0;
  for (var k = 0u; k < fog.grid.z; k = k + 1u) {
    let i = (k * fog.grid.y + gid.y) * fog.grid.x + gid.x;
    let s = lit[i];
    let dt = (slice_z(f32(k + 1u)) - slice_z(f32(k))) / cosf;
    let t_slice = exp(-s.w * dt);
    var kk = dt;
    if (s.w > 1.0e-6) {
      kk = (1.0 - t_slice) / s.w;
    }
    l = l + t * s.xyz * kk;
    t = t * t_slice;
    volume[i] = vec4<f32>(l, t);
  }
}
