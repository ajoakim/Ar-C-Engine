// Motion vectors of static geometry (Phase 27, TAA-01): reproject every pixel's camera-relative
// position with the previous frame's view-projection. The camera moved by `motion` metres since
// the previous frame (subtracted in f64 by the runtime), so the previous camera-relative
// position is the current one plus `motion`. Sky pixels (depth 0) have w = 0 and rotate only.
// Output: the uv offset from this pixel to where it was last frame.

struct U {
  inv_vp: mat4x4<f32>,
  prev_vp: mat4x4<f32>,
  motion: vec4<f32>,
  screen: vec4<f32>,   // w, h, 1/w, 1/h of the internal image
  jitter: vec4<f32>,   // this frame's jitter in NDC (the depth was drawn with it)
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var depth_tex: texture_depth_2d;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

@fragment fn fs_static(i: VsOut) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let depth = textureLoad(depth_tex, ip, 0);
  let uv = (vec2<f32>(ip) + vec2<f32>(0.5)) * u.screen.zw;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0) - u.jitter.xy;
  let p = u.inv_vp * vec4<f32>(ndc, depth, 1.0);
  let pc = u.prev_vp * vec4<f32>(p.xyz + u.motion.xyz * p.w, p.w);
  let pn = pc.xy / pc.w;
  let prev_uv = vec2<f32>(pn.x * 0.5 + 0.5, 0.5 - pn.y * 0.5);
  // True motion of the geometry: the jitter moved both samples, not the surface.
  let g_uv = uv - vec2<f32>(u.jitter.x * 0.5, -u.jitter.y * 0.5);
  return vec4<f32>(prev_uv - g_uv, 0.0, 0.0);
}
