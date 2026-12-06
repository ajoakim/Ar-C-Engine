// Weighted blended OIT resolve (Phase 27): blends the average transparent colour over the image
// by the coverage (1 - revealage). The pipeline's blend is out = src.rgb + dst * src.a, so the
// shader returns (average * coverage, revealage). CPU twin: `engine_render::oit_resolve`.

@group(0) @binding(0) var accum: texture_2d<f32>;
@group(0) @binding(1) var reveal: texture_2d<f32>;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

@fragment fn fs_resolve(i: VsOut) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(i.pos.xy);
  let a = textureLoad(accum, ip, 0);
  let r = textureLoad(reveal, ip, 0).r;
  let avg = a.rgb / max(a.a, 1.0e-5);
  return vec4<f32>(avg * (1.0 - r), r);
}
