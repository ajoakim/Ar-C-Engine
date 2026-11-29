
// Ray-traced inputs of the lighting step (ADR-0029). Group 2 holds the visibility texture (r sun,
// g moon, b sky visibility) and the reflection hit texture (x hit distance m, y hit flag) of the
// compute pass in rt.wgsl; with ray tracing off both are 1x1 dummies and `post.r0` is zero, so
// none of this is read and the output is bit-identical to the raster-only path.
@group(2) @binding(0) var rt_vis_tex: texture_2d<f32>;
@group(2) @binding(1) var rt_refl_tex: texture_2d<f32>;
var<private> g_rt: vec4<f32> = vec4<f32>(1.0, 1.0, 1.0, 1.0);
var<private> g_refl: vec4<f32> = vec4<f32>(0.0);
var<private> g_pv: vec3<f32> = vec3<f32>(0.0);

// What a water pixel's mirror ray lands on: the traced hit distance gives a camera-relative hit
// point, which is projected into the current frame; the albedo and normal stored there (the
// g-buffer) are lit with the same atmosphere tables (land only, no relief, no recursion) and seen
// through the air between the water and the hit. Falls back to the sky radiance when the hit is
// off screen, not the visible surface at that pixel (occluded), or water.
fn rt_reflection(pos: vec3<f32>, rd: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
  let t = g_refl.x;
  let hp = g_pv + rd * t;
  let clip = post.view_proj * vec4<f32>(hp, 1.0);
  if (clip.w <= 0.0) {
    return fallback;
  }
  let ndc = clip.xy / clip.w;
  if (abs(ndc.x) >= 1.0 || abs(ndc.y) >= 1.0) {
    return fallback;
  }
  let px = vec2<i32>(vec2<f32>((ndc.x * 0.5 + 0.5) * post.screen.x, (0.5 - ndc.y * 0.5) * post.screen.y));
  let dh = textureLoad(depth_tex, px, 0);
  if (dh <= 0.0) {
    return fallback;
  }
  let wp = post.inv_view_proj * vec4<f32>(ndc, dh, 1.0);
  let q = wp.xyz / wp.w;
  if (abs(length(q) - length(hp)) > 0.03 * length(hp) + 3.0) {
    return fallback;
  }
  let g = textureLoad(gbuf, px, 0);
  if (g.w < 0.5 || g.w > 1.7) {
    return fallback;
  }
  var alb = textureLoad(src, px, 0).rgb;
  let l = dot(alb, vec3<f32>(0.2126, 0.7152, 0.0722));
  alb = max(vec3<f32>(l) + (alb - vec3<f32>(l)) * 1.45, vec3<f32>(0.0)) * 0.82;
  let hpos = pos + rd * (t * 0.001);
  let r = max(length(hpos), bot_km());
  let up = hpos / max(length(hpos), 1.0e-3);
  let sun = post.a_sun.xyz;
  let mu_s = dot(up, sun);
  let n = normalize(g.xyz);
  let t_sun = trans_lookup(r, mu_s) * sun_visibility(r, mu_s);
  let hemi = 0.5 + 0.5 * dot(n, up);
  let incident = t_sun * max(dot(n, sun), 0.0) + irr_lookup(mu_s, r) * hemi;
  let surf = alb * (incident * (post.a_radii.w / PI) + vec3<f32>(0.0035, 0.0050, 0.0095));
  let sc = atmosphere_ray(pos, rd, t * 0.001);
  return surf * sc.t + sc.l;
}
