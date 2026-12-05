// Temporal accumulation and spatial filter of the ray-traced visibility (plan 16-04c). Prepended
// with atmosphere.wgsl (the Post uniform at group 0 binding 0); this file's own bindings are at
// group 2 because atmosphere.wgsl takes group 1.
//
// cs_temporal: reproject the previous frame's accumulated visibility (camera-relative positions
// plus the f64-derived camera motion, projected with the previous camera-relative view-projection),
// reject on off-screen, depth mismatch or a history reset, clamp to the 3x3 range of the new
// samples, blend. Also stores each pixel's view distance for the next frame and the spatial pass.
// cs_spatial: 5x5 depth- and normal-aware filter of the accumulated visibility, and a hole fill of
// the mirror-ray hits (the hit texture is never accumulated).

struct Den {
  prev_view_proj: mat4x4<f32>,
  motion: vec4<f32>, // camera motion xyz (m), blend weight of the new sample
  params: vec4<f32>, // x: history unusable
};

@group(0) @binding(4) var depth_tex: texture_depth_2d;
@group(0) @binding(5) var gbuf: texture_2d<f32>;
@group(2) @binding(0) var<uniform> den: Den;
@group(2) @binding(1) var vis_raw: texture_2d<f32>;
@group(2) @binding(2) var hist_prev: texture_2d<f32>;
@group(2) @binding(3) var dist_prev: texture_2d<f32>;
@group(2) @binding(4) var hist_w: texture_storage_2d<rgba16float, write>;
@group(2) @binding(5) var dist_w: texture_storage_2d<r32float, write>;
@group(2) @binding(6) var hist_r: texture_2d<f32>;
@group(2) @binding(7) var dist_r: texture_2d<f32>;
@group(2) @binding(8) var refl_raw: texture_2d<f32>;
@group(2) @binding(9) var vis_out: texture_storage_2d<rgba16float, write>;
@group(2) @binding(10) var refl_out: texture_storage_2d<rgba32float, write>;

fn load_size() -> vec2<i32> {
  return vec2<i32>(i32(post.screen.x), i32(post.screen.y));
}

@compute @workgroup_size(8, 8, 1)
fn cs_temporal(@builtin(global_invocation_id) gid: vec3<u32>) {
  let size = load_size();
  let ip = vec2<i32>(gid.xy);
  if (ip.x >= size.x || ip.y >= size.y) {
    return;
  }
  let cur = textureLoad(vis_raw, ip, 0);
  let depth = textureLoad(depth_tex, ip, 0);
  let g = textureLoad(gbuf, ip, 0);
  if (!(depth > 0.0 && g.w > 0.5)) {
    textureStore(hist_w, ip, cur);
    textureStore(dist_w, ip, vec4<f32>(0.0));
    return;
  }
  let uv = (vec2<f32>(gid.xy) + vec2<f32>(0.5)) * post.screen.zw;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let wp = post.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
  let pv = wp.xyz / wp.w;
  textureStore(dist_w, ip, vec4<f32>(length(pv), 0.0, 0.0, 0.0));
  var lo = vec3<f32>(1.0);
  var hi = vec3<f32>(0.0);
  for (var dy = -1; dy <= 1; dy = dy + 1) {
    for (var dx = -1; dx <= 1; dx = dx + 1) {
      let q = clamp(ip + vec2<i32>(dx, dy), vec2<i32>(0), size - vec2<i32>(1));
      let c = textureLoad(vis_raw, q, 0).rgb;
      lo = min(lo, c);
      hi = max(hi, c);
    }
  }
  var res = cur;
  if (den.params.x < 0.5) {
    // Previous camera-relative position of this surface point.
    let pp = pv + den.motion.xyz;
    let clip = den.prev_view_proj * vec4<f32>(pp, 1.0);
    if (clip.w > 0.0) {
      let pn = clip.xy / clip.w;
      let puv = vec2<f32>(pn.x * 0.5 + 0.5, 0.5 - pn.y * 0.5);
      if (all(puv >= vec2<f32>(0.0)) && all(puv < vec2<f32>(1.0))) {
        let q = clamp(vec2<i32>(puv * post.screen.xy), vec2<i32>(0), size - vec2<i32>(1));
        let pd = textureLoad(dist_prev, q, 0).x;
        let expect = length(pp);
        if (pd > 0.0 && abs(pd - expect) <= 0.02 * expect) {
          let h = clamp(textureLoad(hist_prev, q, 0).rgb, lo, hi);
          res = vec4<f32>(mix(h, cur.rgb, den.motion.w), 1.0);
        }
      }
    }
  }
  textureStore(hist_w, ip, res);
}

@compute @workgroup_size(8, 8, 1)
fn cs_spatial(@builtin(global_invocation_id) gid: vec3<u32>) {
  let size = load_size();
  let ip = vec2<i32>(gid.xy);
  if (ip.x >= size.x || ip.y >= size.y) {
    return;
  }
  let g = textureLoad(gbuf, ip, 0);
  let dc = textureLoad(dist_r, ip, 0).x;
  var vis = textureLoad(hist_r, ip, 0);
  var refl = textureLoad(refl_raw, ip, 0);
  if (dc > 0.0 && g.w > 0.5) {
    let nc = normalize(g.xyz);
    var sum = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var dy = -2; dy <= 2; dy = dy + 1) {
      for (var dx = -2; dx <= 2; dx = dx + 1) {
        let q = ip + vec2<i32>(dx, dy);
        if (any(q < vec2<i32>(0)) || any(q >= size)) {
          continue;
        }
        let dq = textureLoad(dist_r, q, 0).x;
        let gq = textureLoad(gbuf, q, 0);
        if (dq <= 0.0 || gq.w < 0.5 || abs(dq - dc) > 0.02 * dc) {
          continue;
        }
        // The temporal pass already removed most noise, so a visibility step between the two
        // pixels is a real shadow edge and must not be blurred across.
        let v = textureLoad(hist_r, q, 0).rgb;
        let dv = abs(v - vis.rgb);
        let w = smoothstep(0.8, 0.98, dot(normalize(gq.xyz), nc)) * exp(-12.0 * max(dv.x, max(dv.y, dv.z)));
        sum = sum + v * w;
        wsum = wsum + w;
      }
    }
    if (wsum > 0.0) {
      vis = vec4<f32>(sum / wsum, 1.0);
    }
    // Hole fill: a water pixel whose mirror ray found nothing, surrounded by hits.
    if (g.w > 1.7 && refl.y < 0.5) {
      var count = 0;
      var best = vec4<f32>(0.0);
      var best_d = 99;
      for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
          let q = ip + vec2<i32>(dx, dy);
          if ((dx == 0 && dy == 0) || any(q < vec2<i32>(0)) || any(q >= size)) {
            continue;
          }
          let gq = textureLoad(gbuf, q, 0);
          let dq = textureLoad(dist_r, q, 0).x;
          let r = textureLoad(refl_raw, q, 0);
          if (gq.w > 1.7 && abs(dq - dc) <= 0.01 * dc && r.y > 0.5) {
            count = count + 1;
            let d = abs(dx) + abs(dy);
            if (d < best_d) {
              best_d = d;
              best = r;
            }
          }
        }
      }
      if (count >= 3) {
        refl = best;
      }
    }
  }
  textureStore(vis_out, ip, vis);
  textureStore(refl_out, ip, refl);
}
