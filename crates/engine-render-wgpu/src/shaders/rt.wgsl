// Ray-traced visibility pass (ADR-0029, plan 17-01). Compute, one thread per pixel. Prepended with
// `enable wgpu_ray_query;` and atmosphere.wgsl (the Post uniform at group 0 binding 0).
//
// Inputs: the scene depth (reverse-Z) and the g-buffer (shading normal, material id). The surface
// position is reconstructed exactly like the sky pass does, in camera-relative metres, which is
// also the space of the acceleration structure (instance transforms are the camera-relative model
// matrices), so every f32 here stays small near the camera and has centimetre ulp up to 1e5 m.
//
// Output (rgba8): r = sun visibility, g = moon visibility, b = sky visibility (ambient
// occlusion), a = 1. Output 2 (rgba32f): x = reflection ray hit distance (m), y = 1 when the
// mirror ray hit scene geometry (water pixels only).
//
// Sampling: interleaved gradient noise (Jimenez, "Next Generation Post Processing in Call of
// Duty: Advanced Warfare", SIGGRAPH 2014) for the per-pixel rotation, stratified radii/angles.

@group(0) @binding(4) var depth_tex: texture_depth_2d;
@group(0) @binding(5) var gbuf: texture_2d<f32>;
@group(0) @binding(6) var blue_tex: texture_2d<f32>;
@group(2) @binding(0) var tlas: acceleration_structure;
@group(2) @binding(1) var out_vis: texture_storage_2d<rgba8unorm, write>;
@group(2) @binding(2) var out_refl: texture_storage_2d<rgba32float, write>;
// Half-resolution shadows (r2.y, `shadow_half`): cs_shadow_half writes x sun, y moon visibility and
// z the source pixel's view distance (0 = sky or unlit) per 2x2 block; cs_trace upsamples it.
@group(2) @binding(3) var half_tex: texture_2d<f32>;
@group(2) @binding(4) var out_half: texture_storage_2d<rgba32float, write>;

const TMAX: f32 = 1.0e7;

fn ign(p: vec2<f32>, frame: f32) -> f32 {
  let q = p + vec2<f32>(5.588238 * frame);
  return fract(52.9829189 * fract(dot(q, vec2<f32>(0.06711056, 0.00583715))));
}

// Blue-noise tile (64x64, R8) shifted by the R2 low-discrepancy sequence each frame, so a pixel's
// rotation changes every frame and neighbouring pixels stay decorrelated (denoise mode only).
fn blue(p: vec2<u32>, frame: f32) -> f32 {
  let off = vec2<u32>(floor(fract(vec2<f32>(0.7548776662, 0.5698402910) * frame) * 64.0));
  let t = textureLoad(blue_tex, vec2<i32>((p + off) & vec2<u32>(63u)), 0).x;
  return (t * 255.0 + 0.5) / 256.0;
}

fn basis(n: vec3<f32>) -> mat3x3<f32> {
  let s = select(-1.0, 1.0, n.z >= 0.0);
  let a = -1.0 / (s + n.z);
  let b = n.x * n.y * a;
  let t = vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
  let bt = vec3<f32>(b, s + n.y * n.y * a, -n.y);
  return mat3x3<f32>(t, bt, n);
}

// 1 when nothing blocks the segment, 0 when something does.
fn visible(o: vec3<f32>, d: vec3<f32>, tmin: f32, tmax: f32) -> f32 {
  var rq: ray_query;
  rayQueryInitialize(&rq, tlas, RayDesc(RAY_FLAG_TERMINATE_ON_FIRST_HIT, 0xFFu, tmin, tmax, o, d));
  while (rayQueryProceed(&rq)) {}
  let hit = rayQueryGetCommittedIntersection(&rq);
  return select(0.0, 1.0, hit.kind == RAY_QUERY_INTERSECTION_NONE);
}

// Fraction of `n` rays across a disc of angular radius `radius` around `dir` that escape.
fn disc_visibility(o: vec3<f32>, dir: vec3<f32>, radius: f32, n: u32, tmin: f32, noise: f32) -> f32 {
  let b = basis(dir);
  var vis = 0.0;
  for (var i = 0u; i < n; i = i + 1u) {
    let u = (f32(i) + noise) / f32(n);
    let phi = 6.2831853 * fract(f32(i) * 0.61803399 + noise);
    let r = radius * sqrt(u);
    let d = normalize(dir + b[0] * (r * cos(phi)) + b[1] * (r * sin(phi)));
    vis = vis + visible(o, d, tmin, TMAX);
  }
  return vis / f32(n);
}

// Camera-relative surface position of pixel `p` at reverse-Z `depth`.
fn surface(p: vec2<u32>, depth: f32) -> vec3<f32> {
  let uv = (vec2<f32>(p) + vec2<f32>(0.5)) * post.screen.zw;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let wp = post.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
  return wp.xyz / wp.w;
}

fn pixel_noise(p: vec2<u32>) -> f32 {
  if (post.r2.x > 0.5) {
    return blue(p, post.r0.w);
  }
  return ign(vec2<f32>(p), post.r0.w);
}

// Origin bias along the normal and the ray: f32 position error grows with distance from the
// camera (ulp 0.06 m at 1000 km), and the BLAS holds the blend-0 mesh while the raster draws
// the geomorphed one, so the bias is a floor plus a distance term, scaled by r1.w.
fn ray_bias(dist: f32) -> f32 {
  return (0.05 + 1.0e-4 * dist) * post.r1.w;
}

// Ray tracing is skipped beyond the r2.z shadow distance cap (metres, 0 = none).
fn shadow_capped(dist: f32) -> bool {
  return post.r2.z > 0.0 && dist > post.r2.z;
}

fn moon_lit(n: vec3<f32>) -> bool {
  return post.m0.w > 0.0 && dot(n, post.m0.xyz) > 0.0;
}

// Sun (x) and moon (y) disc visibility; 1 where a ray is skipped (facing away, moon down).
fn shadow_rays(pv: vec3<f32>, n: vec3<f32>, bias: f32, noise: f32) -> vec2<f32> {
  var v = vec2<f32>(1.0);
  let sun = post.a_sun.xyz;
  if (dot(n, sun) > 0.0) {
    let o = pv + n * bias + sun * bias;
    v.x = disc_visibility(o, sun, post.a_radii.z, u32(post.r1.x), bias, noise);
  }
  if (moon_lit(n)) {
    let md = post.m0.xyz;
    let o = pv + n * bias + md * bias;
    v.y = disc_visibility(o, md, post.m0.w, max(u32(post.r1.x) / 2u, 1u), bias, noise);
  }
  return v;
}

fn half_size() -> vec2<u32> {
  return (vec2<u32>(u32(post.screen.x), u32(post.screen.y)) + vec2<u32>(1u)) / 2u;
}

// Source pixel offset inside each 2x2 block: top-left, cycling through the block under denoise.
fn half_offset() -> vec2<u32> {
  if (post.r2.x > 0.5) {
    let f = u32(post.r0.w) & 3u;
    return vec2<u32>(f & 1u, f >> 1u);
  }
  return vec2<u32>(0u);
}

@compute @workgroup_size(8, 8, 1)
fn cs_shadow_half(@builtin(global_invocation_id) gid: vec3<u32>) {
  let hs = half_size();
  if (gid.x >= hs.x || gid.y >= hs.y) {
    return;
  }
  let size = vec2<u32>(u32(post.screen.x), u32(post.screen.y));
  let src = min(gid.xy * 2u + half_offset(), size - vec2<u32>(1u));
  var out = vec4<f32>(1.0, 1.0, 0.0, 0.0);
  let depth = textureLoad(depth_tex, vec2<i32>(src), 0);
  let g = textureLoad(gbuf, vec2<i32>(src), 0);
  if (depth > 0.0 && g.w > 0.5) {
    let pv = surface(src, depth);
    let dist = length(pv);
    out.z = dist;
    if (!shadow_capped(dist)) {
      let v = shadow_rays(pv, normalize(g.xyz), ray_bias(dist), pixel_noise(src));
      out.x = v.x;
      out.y = v.y;
    }
  }
  textureStore(out_half, vec2<i32>(gid.xy), out);
}

// Depth- and normal-aware bilinear upsample of the half-resolution sun/moon visibility at pixel p.
fn shadow_upsample(p: vec2<u32>, dist: f32, n: vec3<f32>) -> vec2<f32> {
  let hs = vec2<i32>(half_size());
  let off = vec2<f32>(half_offset());
  // Half texel h holds source pixel 2h + off, so pixel p sits at (p - off) / 2 in texel units.
  let hf = (vec2<f32>(p) - off) * 0.5;
  let h0 = vec2<i32>(floor(hf));
  let f = hf - floor(hf);
  // 0.5 % of the distance: 2 % let a caster 5 % nearer bleed its light into the shadow behind it.
  let sigma = 0.005 * dist + 0.1;
  let size = vec2<i32>(i32(post.screen.x), i32(post.screen.y));
  var acc = vec2<f32>(0.0);
  var wsum = 0.0;
  var best = vec2<f32>(1.0);
  var best_dz = 3.4e38;
  for (var k = 0; k < 4; k = k + 1) {
    let o = vec2<i32>(k & 1, k >> 1);
    let h = clamp(h0 + o, vec2<i32>(0), hs - vec2<i32>(1));
    let t = textureLoad(half_tex, h, 0);
    if (t.z <= 0.0) {
      continue;
    }
    let dz = abs(t.z - dist);
    if (dz < best_dz) {
      best_dz = dz;
      best = t.xy;
    }
    let src = min(h * 2 + vec2<i32>(half_offset()), size - vec2<i32>(1));
    let ni = normalize(textureLoad(gbuf, src, 0).xyz);
    let wb = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
    let w = wb * exp(-dz / sigma) * pow(max(dot(n, ni), 0.0), 8.0);
    acc = acc + t.xy * w;
    wsum = wsum + w;
  }
  if (wsum < 1.0e-4) {
    return best;
  }
  return acc / wsum;
}

@compute @workgroup_size(8, 8, 1)
fn cs_trace(@builtin(global_invocation_id) gid: vec3<u32>) {
  let size = vec2<u32>(u32(post.screen.x), u32(post.screen.y));
  if (gid.x >= size.x || gid.y >= size.y) {
    return;
  }
  let ip = vec2<i32>(gid.xy);
  var vis = vec4<f32>(1.0);
  var refl = vec4<f32>(0.0);
  let depth = textureLoad(depth_tex, ip, 0);
  let g = textureLoad(gbuf, ip, 0);
  if (depth > 0.0 && g.w > 0.5) {
    let pv = surface(gid.xy, depth);
    let dist = length(pv);
    let n = normalize(g.xyz);
    let bias = ray_bias(dist);
    let noise = pixel_noise(gid.xy);
    if (post.r0.x > 0.5 && !shadow_capped(dist)) {
      if (post.r2.y > 0.5) {
        let sun_lit = dot(n, post.a_sun.xyz) > 0.0;
        let ml = moon_lit(n);
        if (sun_lit || ml) {
          let up = shadow_upsample(gid.xy, dist, n);
          if (sun_lit) {
            vis.x = up.x;
          }
          if (ml) {
            vis.y = up.y;
          }
        }
      } else {
        let v = shadow_rays(pv, n, bias, noise);
        vis.x = v.x;
        vis.y = v.y;
      }
    }
    if (post.r0.y > 0.5) {
      let b = basis(n);
      let ns = u32(post.r1.y);
      var acc = 0.0;
      for (var i = 0u; i < ns; i = i + 1u) {
        let u1 = (f32(i) + noise) / f32(ns);
        let u2 = fract(f32(i) * 0.75487767 + noise * 1.618);
        // Cosine-weighted hemisphere sample.
        let r = sqrt(u1);
        let phi = 6.2831853 * u2;
        let d = b * vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(1.0 - u1, 0.0)));
        acc = acc + visible(pv + n * bias, d, bias, post.r1.z);
      }
      vis.z = acc / f32(ns);
    }
    if (post.r0.z > 0.5 && g.w > 1.7) {
      // Water: the mirror ray (same up-lift as the shading code applies) against the scene.
      let v = normalize(pv);
      var rd = reflect(v, n);
      let up = normalize(-post.a_planet.xyz * 1000.0 + pv);
      rd = normalize(rd + up * max(0.02 - dot(rd, up), 0.0));
      var rq: ray_query;
      rayQueryInitialize(&rq, tlas, RayDesc(0u, 0xFFu, bias, TMAX, pv + n * bias, rd));
      while (rayQueryProceed(&rq)) {}
      let hit = rayQueryGetCommittedIntersection(&rq);
      if (hit.kind != RAY_QUERY_INTERSECTION_NONE) {
        refl = vec4<f32>(hit.t, 1.0, 0.0, 0.0);
      }
    }
  }
  textureStore(out_vis, ip, vis);
  textureStore(out_refl, ip, refl);
}
