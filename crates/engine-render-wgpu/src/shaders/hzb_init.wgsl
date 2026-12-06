// Depth pyramid level 0: the minimum of each 2x2 block of the reverse-Z depth (the farthest of
// the nearest surfaces, so a box nearer than it is certainly not hidden by anything in the block).
@group(0) @binding(0) var src: texture_depth_2d;
@group(0) @binding(1) var dst: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let d = textureDimensions(dst);
  if (g.x >= d.x || g.y >= d.y) {
    return;
  }
  let hi = vec2<i32>(textureDimensions(src)) - vec2<i32>(1);
  let p = vec2<i32>(g.xy) * 2;
  let a = textureLoad(src, min(p, hi), 0);
  let b = textureLoad(src, min(p + vec2<i32>(1, 0), hi), 0);
  let c = textureLoad(src, min(p + vec2<i32>(0, 1), hi), 0);
  let e = textureLoad(src, min(p + vec2<i32>(1, 1), hi), 0);
  textureStore(dst, vec2<i32>(g.xy), vec4<f32>(min(min(a, b), min(c, e)), 0.0, 0.0, 1.0));
}
