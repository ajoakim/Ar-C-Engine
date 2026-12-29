// Depth of field (v1.21): a gather blur sized by each pixel's circle of confusion. CPU reference:
// `engine_render::DepthOfField::apply_image` (same Vogel disc, same rounding of the tap
// positions, same soft weight). The depth is the reversed-Z infinite-far buffer: z = z_near / d.

struct DofU {
  p: vec4<f32>, // x focus (m), y radius at infinity (px), z z_near
};
@group(0) @binding(0) var<uniform> u: DofU;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;

struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
  return o;
}

const DISC = array<vec2<f32>, 24>(
  vec2<f32>(0.1443, 0.0), vec2<f32>(-0.1843, 0.1689), vec2<f32>(0.0282, -0.3215),
  vec2<f32>(0.2324, 0.3031), vec2<f32>(-0.4264, -0.0754), vec2<f32>(0.4039, -0.2569),
  vec2<f32>(-0.1351, 0.5026), vec2<f32>(-0.2577, -0.4961), vec2<f32>(0.559, 0.2041),
  vec2<f32>(-0.5816, 0.2401), vec2<f32>(0.2803, -0.5991), vec2<f32>(0.2072, 0.6605),
  vec2<f32>(-0.6244, -0.3619), vec2<f32>(0.7325, -0.161), vec2<f32>(-0.447, 0.6359),
  vec2<f32>(-0.1033, -0.797), vec2<f32>(0.634, 0.5343), vec2<f32>(-0.8532, 0.0353),
  vec2<f32>(0.6223, -0.6193), vec2<f32>(-0.0416, 0.9004), vec2<f32>(-0.5922, -0.7096),
  vec2<f32>(0.938, 0.1262), vec2<f32>(-0.7948, 0.553), vec2<f32>(0.2172, -0.9654));

fn depth_at(p: vec2<i32>) -> f32 {
  let sd = vec2<i32>(textureDimensions(src));
  let dd = vec2<i32>(textureDimensions(depth_tex));
  let q = clamp(p, vec2<i32>(0), sd - vec2<i32>(1));
  // The depth may be smaller than the frame (an upscaled frame): nearest texel. Integer maths:
  // the f32 form `q * dd / sd` divides inexactly on some GPUs (RADV: 1 ulp low, so a same-size
  // depth was read one texel up and left; ADR-0164).
  let r = q * dd / sd;
  return textureLoad(depth_tex, r, 0);
}

fn coc(d: f32) -> f32 {
  if (d <= 0.0) {
    return u.p.y;
  }
  return min(abs(1.0 - u.p.x * d / u.p.z) * u.p.y, u.p.y);
}

fn color_at(p: vec2<i32>) -> vec3<f32> {
  let sd = vec2<i32>(textureDimensions(src));
  return textureLoad(src, clamp(p, vec2<i32>(0), sd - vec2<i32>(1)), 0).rgb;
}

@fragment fn fs_dof(i: VsOut) -> @location(0) vec4<f32> {
  let p = vec2<i32>(i.pos.xy);
  let c0 = coc(depth_at(p));
  var acc = color_at(p);
  if (c0 < 0.5) {
    return vec4<f32>(acc, 1.0);
  }
  var wsum = 1.0;
  for (var k = 0; k < 24; k = k + 1) {
    let o = DISC[k] * c0;
    let q = p + vec2<i32>(floor(o + vec2<f32>(0.5)));
    let cs = coc(depth_at(q));
    let wt = clamp(cs - length(o) + 1.0, 0.0, 1.0);
    acc = acc + wt * color_at(q);
    wsum = wsum + wt;
  }
  return vec4<f32>(acc / wsum, 1.0);
}
