// TAA resolve and temporal upscale (Phase 27, TAA-02 to TAA-04). CPU twin:
// `engine_render::taa_resolve`. Reads the composited (tone-mapped, linear) current frame at the
// internal size, last frame's output at the display size and the motion vectors; writes the
// display target and the new history. The 3x3 taps are unrolled and unconditional.

struct U {
  fb: vec4<f32>,      // feedback min, feedback max, history valid (0/1)
  isize: vec4<f32>,   // internal w, h, 1/w, 1/h
  dsize: vec4<f32>,   // display w, h, 1/w, 1/h
  jit: vec4<f32>,     // this frame's jitter in internal pixels (x right, y down)
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var cur: texture_2d<f32>;
@group(0) @binding(2) var hist: texture_2d<f32>;
@group(0) @binding(3) var vel: texture_2d<f32>;
@group(0) @binding(4) var smp: sampler;

struct VsOut { @builtin(position) pos: vec4<f32> };
@vertex fn vs_full(@builtin(vertex_index) vi: u32) -> VsOut {
  var o: VsOut;
  let xy = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
  o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

fn tap(ip: vec2<i32>, dx: i32, dy: i32) -> vec3<f32> {
  let hi = vec2<i32>(i32(u.isize.x) - 1, i32(u.isize.y) - 1);
  let q = clamp(ip + vec2<i32>(dx, dy), vec2<i32>(0), hi);
  return textureLoad(cur, q, 0).rgb;
}

struct Out { @location(0) color: vec4<f32>, @location(1) history: vec4<f32> };

@fragment fn fs_taa(i: VsOut) -> Out {
  let uv = i.pos.xy * u.dsize.zw;
  let ip = vec2<i32>(floor(uv * u.isize.xy));
  let c0 = tap(ip, -1, -1);
  let c1 = tap(ip, 0, -1);
  let c2 = tap(ip, 1, -1);
  let c3 = tap(ip, -1, 0);
  let c4 = tap(ip, 0, 0);
  let c5 = tap(ip, 1, 0);
  let c6 = tap(ip, -1, 1);
  let c7 = tap(ip, 0, 1);
  let c8 = tap(ip, 1, 1);
  let mn = min(min(min(c0, c1), min(c2, c3)), min(min(c4, c5), min(c6, min(c7, c8))));
  let mx = max(max(max(c0, c1), max(c2, c3)), max(max(c4, c5), max(c6, max(c7, c8))));
  // Upscaling: the nearest internal pixel (each jittered frame lands its own samples; a bilinear
  // tap would blur what the accumulation reconstructs). At native scale the two are the same.
  let center = c4;
  let v = textureLoad(vel, ip, 0).xy;
  let huv = uv + v;
  let h = textureSampleLevel(hist, smp, huv, 0.0).rgb;
  let inside = huv.x > 0.0 && huv.x < 1.0 && huv.y > 0.0 && huv.y < 1.0;
  let mid = (mn + mx) * 0.5;
  let half = (mx - mn) * 0.5 + vec3<f32>(1.0e-5);
  let a = abs((h - mid) / half);
  let m = max(a.x, max(a.y, a.z));
  let clipped = select(h, mid + (h - mid) / m, m > 1.0);
  let vpx = length(v * u.dsize.xy);
  let fb = mix(u.fb.y, u.fb.x, clamp(vpx / 4.0, 0.0, 1.0));
  // Upscaling: a display pixel only takes the new sample in proportion to how close the
  // jittered sample really lies to it (native scale keeps the plain exponential blend).
  let sample_at = vec2<f32>(ip) + vec2<f32>(0.5) - u.jit.xy;
  let d = uv * u.isize.xy - sample_at;
  let w = exp(-3.0 * dot(d, d));
  let upscale = select(0.0, 1.0, u.isize.x < u.dsize.x - 0.5 || u.isize.y < u.dsize.y - 0.5);
  let fb_eff = 1.0 - (1.0 - fb) * mix(1.0, w, upscale);
  let blended = center + (clipped - center) * fb_eff;
  let ok = u.fb.z > 0.5 && inside;
  let rgb = select(center, blended, ok);
  var o: Out;
  o.color = vec4<f32>(rgb, 1.0);
  o.history = vec4<f32>(rgb, 1.0);
  return o;
}
