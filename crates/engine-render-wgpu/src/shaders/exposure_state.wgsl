// Exposure state from the reduced histogram (Phase 27, GRADE-02): the tail of `fs_lum` in
// post.wgsl (target from the metered luminance, clamp, adaptation step) so the composite reads the
// same 1x1 state texel whichever meter produced it. x = adapted EV, y = metered luminance, w = 1.

struct U { a: vec4<f32> };   // min ev, max ev, key, adapt
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var prev_state: texture_2d<f32>;
@group(0) @binding(2) var<storage, read> res: array<vec4<f32>, 1>;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

@fragment fn fs_state(i: VsOut) -> @location(0) vec4<f32> {
  let r = res[0];
  var target_ev = u.a.y;
  var mean_l = 0.0;
  if (r.y > 0.5) {
    mean_l = r.x;
    target_ev = clamp(log2(u.a.z / mean_l), u.a.x, u.a.y);
  }
  let prev = textureLoad(prev_state, vec2<i32>(0, 0), 0);
  var ev = target_ev;
  if (prev.w > 0.5) {
    ev = prev.x + (target_ev - prev.x) * clamp(u.a.w, 0.0, 1.0);
  }
  return vec4<f32>(ev, mean_l, 0.0, 1.0);
}
