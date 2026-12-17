// Light shafts (v1.22): a radial march towards the sun's screen position over the depth buffer.
// CPU reference: `engine_render::LightShafts::apply_image` (same Bayer offset, sample count,
// decay weighting and squared falloff). A sample on the sky (depth 0 under reverse-Z) is open.

struct ShU {
  sun: vec4<f32>,   // sun pixel x, y, reach (px), density
  color: vec4<f32>, // rgb colour, intensity
  p: vec4<f32>,     // decay, width, height
};
@group(0) @binding(0) var<uniform> u: ShU;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;

const SAMPLES: i32 = 48;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

fn bayer(x: u32, y: u32) -> f32 {
  let xm = x & 3u;
  let ym = y & 3u;
  let v = ((xm ^ ym) & 1u) * 8u + (ym & 1u) * 4u + (((xm ^ ym) >> 1u) & 1u) * 2u + ((ym >> 1u) & 1u);
  return f32(v) / 16.0;
}

@fragment fn fs_shafts(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let ip = vec2<i32>(pos.xy);
  let c = textureLoad(src, ip, 0);
  let d = u.sun.xy - pos.xy;
  let k0 = 1.0 - clamp(length(d) / u.sun.z, 0.0, 1.0);
  let fall = k0 * k0;
  if (fall <= 0.0) {
    return c;
  }
  let step = d * u.sun.w / 48.0;
  let jitter = bayer(u32(ip.x), u32(ip.y));
  let hi = vec2<f32>(u.p.y - 1.0, u.p.z - 1.0);
  var acc = 0.0;
  var wsum = 0.0;
  var atten = 1.0;
  for (var i = 0; i < SAMPLES; i = i + 1) {
    let k = f32(i) + jitter;
    let q = clamp(floor(pos.xy + step * k), vec2<f32>(0.0), hi);
    if (textureLoad(depth_tex, vec2<i32>(q), 0) <= 0.0) {
      acc = acc + atten;
    }
    wsum = wsum + atten;
    atten = atten * u.p.x;
  }
  let s = acc / wsum * fall * u.color.w;
  return vec4<f32>(c.rgb + u.color.rgb * s, c.a);
}
