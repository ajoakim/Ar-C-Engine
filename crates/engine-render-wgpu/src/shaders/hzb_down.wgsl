// Depth pyramid level k from level k-1 (minimum of each 2x2 block, edges clamped).
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let d = textureDimensions(dst);
  if (g.x >= d.x || g.y >= d.y) {
    return;
  }
  let hi = vec2<i32>(textureDimensions(src)) - vec2<i32>(1);
  let p = vec2<i32>(g.xy) * 2;
  let a = textureLoad(src, min(p, hi), 0).x;
  let b = textureLoad(src, min(p + vec2<i32>(1, 0), hi), 0).x;
  let c = textureLoad(src, min(p + vec2<i32>(0, 1), hi), 0).x;
  let e = textureLoad(src, min(p + vec2<i32>(1, 1), hi), 0).x;
  textureStore(dst, vec2<i32>(g.xy), vec4<f32>(min(min(a, b), min(c, e)), 0.0, 0.0, 1.0));
}
