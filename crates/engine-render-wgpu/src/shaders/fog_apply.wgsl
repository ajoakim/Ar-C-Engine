// Apply: scene * transmittance + scattering from the integrated volume, blended onto the colour
// target (src One, dst SrcAlpha; the alpha channel is untouched). Geometry is looked up at its
// view depth, sky pixels at the far end of the volume. Trilinear over the volume buffer.
struct ApplyU {
  inv_vp: mat4x4<f32>,
  grid: vec4<u32>,
  depth: vec4<f32>,   // near, far, ln(far / near), unused
  screen: vec4<f32>,  // 1 / width, 1 / height
};
@group(0) @binding(0) var<uniform> u: ApplyU;
@group(0) @binding(1) var<storage, read> volume: array<vec4<f32>>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

fn vol_at(x: i32, y: i32, z: i32) -> vec4<f32> {
  // z = -1 is the camera: nothing scattered, fully transmitted.
  if (z < 0) {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
  }
  let ix = u32(clamp(x, 0, i32(u.grid.x) - 1));
  let iy = u32(clamp(y, 0, i32(u.grid.y) - 1));
  let iz = u32(clamp(z, 0, i32(u.grid.z) - 1));
  return volume[(iz * u.grid.y + iy) * u.grid.x + ix];
}

@fragment fn fs_apply(i: VsOut) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let depth = textureLoad(depth_tex, ip, 0);
  let uv = (vec2<f32>(ip) + vec2<f32>(0.5)) * u.screen.xy;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  var z = u.depth.y;
  if (depth > 0.0) {
    let p = u.inv_vp * vec4<f32>(ndc, depth, 1.0);
    let c = u.inv_vp * vec4<f32>(0.0, 0.0, 1.0, 1.0);
    z = clamp(dot(p.xyz / p.w, normalize(c.xyz / c.w)), u.depth.x, u.depth.y);
  }
  // Boundary index of the volume: element k holds the far boundary of slice k.
  let kf = log(z / u.depth.x) / u.depth.z * f32(u.grid.z) - 1.0;
  let fx = uv.x * f32(u.grid.x) - 0.5;
  let fy = uv.y * f32(u.grid.y) - 0.5;
  let x0 = i32(floor(fx));
  let y0 = i32(floor(fy));
  let z0 = i32(floor(kf));
  let tx = fx - floor(fx);
  let ty = fy - floor(fy);
  let tz = kf - floor(kf);
  let a = mix(mix(vol_at(x0, y0, z0), vol_at(x0 + 1, y0, z0), tx), mix(vol_at(x0, y0 + 1, z0), vol_at(x0 + 1, y0 + 1, z0), tx), ty);
  let b = mix(mix(vol_at(x0, y0, z0 + 1), vol_at(x0 + 1, y0, z0 + 1), tx), mix(vol_at(x0, y0 + 1, z0 + 1), vol_at(x0 + 1, y0 + 1, z0 + 1), tx), ty);
  let v = mix(a, b, tz);
  return vec4<f32>(v.xyz, v.w);
}
