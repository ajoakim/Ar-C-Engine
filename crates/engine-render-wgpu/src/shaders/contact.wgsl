// Screen-space contact shadows (Phase 25, SHAD-05): every pixel ray-marches the depth buffer
// toward the sun for a short distance and darkens the already lit colour (multiply blend) where
// the ray goes behind nearer geometry. Surfaces facing away from the sun are skipped (their
// normal comes from the depth derivatives), so only the shadow side of a contact is darkened.
struct Contact {
  view_proj: mat4x4<f32>,
  inv_view_proj: mat4x4<f32>,
  light_dir: vec4<f32>,
  params: vec4<f32>,
  screen: vec4<f32>,
};
@group(0) @binding(0) var<uniform> c: Contact;
@group(0) @binding(1) var depth: texture_depth_2d;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn world_at(ip: vec2<i32>, d: f32) -> vec3<f32> {
  let uv = (vec2<f32>(ip) + 0.5) * c.screen.zw;
  let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
  let w = c.inv_view_proj * vec4<f32>(ndc, d, 1.0);
  return w.xyz / w.w;
}

@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
  let dims = vec2<i32>(i32(c.screen.x), i32(c.screen.y));
  let ip = vec2<i32>(pos.xy);
  let d = textureLoad(depth, ip, 0);
  if (d <= 0.0) {
    return vec4<f32>(1.0);
  }
  let p = world_at(ip, d);
  let ipx = min(ip + vec2<i32>(1, 0), dims - vec2<i32>(1));
  let ipy = min(ip + vec2<i32>(0, 1), dims - vec2<i32>(1));
  var n = normalize(cross(world_at(ipx, textureLoad(depth, ipx, 0)) - p, world_at(ipy, textureLoad(depth, ipy, 0)) - p));
  if (dot(n, p) > 0.0) {
    n = -n;
  }
  let to_light = -c.light_dir.xyz;
  if (dot(n, to_light) <= 0.05) {
    return vec4<f32>(1.0);
  }
  let steps = i32(c.params.y);
  let len = c.params.x;
  let thick = c.params.z;
  let jitter = fract(52.9829189 * fract(dot(pos.xy, vec2<f32>(0.06711056, 0.00583715))));
  let start = p + n * (0.004 * max(length(p), 1.0));
  var occ = 0.0;
  for (var k = 0; k < steps; k = k + 1) {
    let s = start + to_light * (len * (f32(k) + jitter + 0.25) / f32(steps));
    let clip = c.view_proj * vec4<f32>(s, 1.0);
    if (clip.w <= 0.0) {
      break;
    }
    let ndc = clip.xy / clip.w;
    if (abs(ndc.x) >= 1.0 || abs(ndc.y) >= 1.0) {
      break;
    }
    let sp = vec2<i32>(vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * c.screen.xy);
    let sd = textureLoad(depth, sp, 0);
    if (sd <= 0.0) {
      continue;
    }
    let behind = length(s) - length(world_at(sp, sd));
    if (behind > 0.0005 * length(s) && behind < thick) {
      occ = 1.0;
      break;
    }
  }
  return vec4<f32>(vec3<f32>(1.0 - c.params.w * occ), 1.0);
}
