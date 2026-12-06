// Motion vectors of moving geometry (Phase 27, TAA-01): the draws the app reports as moving are
// drawn again over the static vectors, depth tested against the scene depth, with the position
// transformed by this frame's and last frame's model-view-projection (both un-jittered; the
// jittered matrix only places the pixels so they land on the scene's own depth).

struct Obj {
  mvp_jittered: mat4x4<f32>,
  mvp: mat4x4<f32>,
  prev_mvp: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> obj: Obj;

struct VsIn { @location(0) pos: vec3<f32> };
struct VsOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) cur: vec4<f32>,
  @location(1) prv: vec4<f32>,
};
@vertex fn vs_obj(i: VsIn) -> VsOut {
  var o: VsOut;
  let p = vec4<f32>(i.pos, 1.0);
  o.clip = obj.mvp_jittered * p;
  o.cur = obj.mvp * p;
  o.prv = obj.prev_mvp * p;
  return o;
}
@fragment fn fs_obj(i: VsOut) -> @location(0) vec4<f32> {
  let c = i.cur.xy / i.cur.w;
  let p = i.prv.xy / i.prv.w;
  let d = (p - c) * vec2<f32>(0.5, -0.5);
  return vec4<f32>(d, 0.0, 0.0);
}
