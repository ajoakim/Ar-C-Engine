// Inject: the medium of every froxel from the uniform density and the height layers.
// Output (sigma_s rgb, sigma_t) at the jittered depth inside the slice.
@group(0) @binding(1) var<storage, read_write> media: array<vec4<f32>>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= fog.grid.x || gid.y >= fog.grid.y || gid.z >= fog.grid.z) {
    return;
  }
  let dn = column_dir(gid.x, gid.y);
  let z = slice_z(f32(gid.z) + fog.albedo.w);
  let rel = dn * (z / dot(dn, view_fwd()));
  let sigma = density_at(fog.dens.z + dot(rel, fog.up.xyz));
  media[(gid.z * fog.grid.y + gid.y) * fog.grid.x + gid.x] = vec4<f32>(sigma * fog.albedo.xyz, sigma);
}
