// Light: the radiance scattered towards the viewer by every froxel from the sun through the
// cascaded shadow map, the extra lights (uniform list, pool loop or the Phase 26 cluster lists),
// a constant ambient, then blended with the previous volume reprojected through the previous
// view-projection (temporal filtering; composes with TAA). Prepended with fog_common.wgsl.
// Units: a white surface facing a light of colour c reads c, so the irradiance is pi * c and the
// in-scattered radiance sigma_s * pi * c * phase.

struct Frame { light_dir: vec4<f32>, light_color: vec4<f32>, ambient: vec4<f32>, fog: vec4<f32> };
struct Light { pos_kind: vec4<f32>, dir_range: vec4<f32>, color: vec4<f32>, cone: vec4<f32> };
struct Lights { count: vec4<u32>, items: array<Light, 16> };
struct Shadow {
  vp: array<mat4x4<f32>, 4>,
  splits: vec4<f32>,
  texel: vec4<f32>,
  depth_range: vec4<f32>,
  params: vec4<f32>,
  bias: vec4<f32>,
  cam_fwd: vec4<f32>,
};
struct Ext {
  mode: vec4<u32>,
  grid: vec4<u32>,
  view: vec4<f32>,
  right: vec4<f32>,
  up: vec4<f32>,
  fwd: vec4<f32>,
  local: vec4<f32>,
  slot_light: vec4<u32>,
  slot_tile: vec4<u32>,
  probe_origin: vec4<f32>,
  probe_dims: vec4<u32>,
  probe_params: vec4<f32>,
  local2: vec4<f32>,
  slot0: vec4<f32>,
  slot1: vec4<f32>,
  slot2: vec4<f32>,
  slot3: vec4<f32>,
};
@group(0) @binding(1) var<uniform> frame: Frame;
@group(0) @binding(2) var<uniform> lights: Lights;
@group(0) @binding(3) var<uniform> shadow: Shadow;
@group(0) @binding(4) var shadow_map: texture_depth_2d_array;
@group(0) @binding(5) var shadow_cmp: sampler_comparison;
@group(0) @binding(6) var<storage, read> light_pool: array<Light>;
@group(0) @binding(7) var<storage, read> cluster_data: array<u32>;
@group(0) @binding(8) var<uniform> ext: Ext;
@group(0) @binding(9) var<storage, read> media: array<vec4<f32>>;
@group(0) @binding(10) var<storage, read> hist: array<vec4<f32>>;
@group(0) @binding(11) var<storage, read_write> light_out: array<vec4<f32>>;

fn hg(c: f32, g: f32) -> f32 {
  let g2 = g * g;
  return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * c, 1.0e-4), 1.5));
}

fn at4(v: vec4<f32>, i: i32) -> f32 {
  return select(select(select(v.x, v.y, i == 1), v.z, i == 2), v.w, i == 3);
}

fn cascade_index(depth: f32) -> i32 {
  let cnt = i32(shadow.params.y);
  var c = 0;
  if (cnt > 1 && depth > shadow.splits.x) {
    c = 1;
  }
  if (cnt > 2 && depth > shadow.splits.y) {
    c = 2;
  }
  if (cnt > 3 && depth > shadow.splits.z) {
    c = 3;
  }
  return c;
}

// Visibility of the point `rel` in cascade `c` towards the sun (no surface: the normal is the
// direction to the sun, so the normal bias is zero and the slope term is the constant one).
fn shadow_tap(c: i32, rel: vec3<f32>) -> f32 {
  let texel = at4(shadow.texel, c);
  var m = shadow.vp[0];
  if (c == 1) {
    m = shadow.vp[1];
  } else if (c == 2) {
    m = shadow.vp[2];
  } else if (c == 3) {
    m = shadow.vp[3];
  }
  let q = m * vec4<f32>(rel, 1.0);
  let uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0 || q.z > 1.0) {
    return 1.0;
  }
  let z = q.z - (shadow.bias.y * texel) / at4(shadow.depth_range, c);
  var sum = 0.0;
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(-1.0, -1.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(0.0, -1.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(1.0, -1.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(-1.0, 0.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(0.0, 0.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(1.0, 0.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(-1.0, 1.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(0.0, 1.0) * shadow.bias.w, c, z);
  sum = sum + textureSampleCompareLevel(shadow_map, shadow_cmp, uv + vec2<f32>(1.0, 1.0) * shadow.bias.w, c, z);
  return sum * (1.0 / 9.0);
}

// Fraction of the sun reaching `rel` (the cascade choice and blend of the lit shader).
fn sun_vis(rel: vec3<f32>) -> f32 {
  let cnt = i32(shadow.params.y);
  let depth = dot(rel, shadow.cam_fwd.xyz);
  if (depth > at4(shadow.splits, cnt - 1)) {
    return 1.0;
  }
  let c = cascade_index(depth);
  let c2 = min(c + 1, cnt - 1);
  let lo = select(shadow.cam_fwd.w, at4(shadow.splits, max(c - 1, 0)), c > 0);
  let hi = at4(shadow.splits, c);
  let band = max(shadow.params.z * (hi - lo), 1.0e-4);
  let t = select(0.0, clamp((depth - (hi - band)) / band, 0.0, 1.0), c + 1 < cnt);
  return mix(shadow_tap(c, rel), shadow_tap(c2, rel), t);
}

// One extra light's in-scattering at `rel` for view direction `dn` (the lit shader's attenuation).
fn light_term(l: Light, rel: vec3<f32>, dn: vec3<f32>) -> vec3<f32> {
  let kind = u32(l.pos_kind.w);
  var to_l = -l.dir_range.xyz;
  var s = 1.0;
  if (kind != 0u) {
    let d = l.pos_kind.xyz - rel;
    let dist = length(d);
    if (dist <= 1.0e-6) {
      return vec3<f32>(0.0);
    }
    to_l = d / dist;
    let q = dist / l.dir_range.w;
    let w = clamp(1.0 - q * q * q * q, 0.0, 1.0);
    s = w * w / max(dist * dist, 0.01);
    if (kind == 2u) {
      let span = max(l.cone.x - l.cone.y, 1.0e-6);
      let t = clamp((dot(-to_l, l.dir_range.xyz) - l.cone.y) / span, 0.0, 1.0);
      s = s * (t * t * (3.0 - 2.0 * t));
    }
  }
  return l.color.xyz * (s * PI * hg(dot(to_l, dn), fog.dens.y));
}

fn cluster_cell(rel: vec3<f32>) -> u32 {
  let gx = ext.grid.x;
  let gy = ext.grid.y;
  let gz = ext.grid.z;
  let z = dot(rel, ext.fwd.xyz);
  let zc = max(z, 1.0e-4);
  let u = dot(rel, ext.right.xyz) / (zc * ext.view.x) * 0.5 + 0.5;
  let v = 0.5 - dot(rel, ext.up.xyz) / (zc * ext.view.y) * 0.5;
  let tx = u32(clamp(floor(u * f32(gx)), 0.0, f32(gx - 1u)));
  let ty = u32(clamp(floor(v * f32(gy)), 0.0, f32(gy - 1u)));
  var tz = 0u;
  if (z > ext.view.z) {
    tz = u32(clamp(floor(log(z / ext.view.z) / ext.view.w * f32(gz)), 0.0, f32(gz - 1u)));
  }
  return (tz * gy + ty) * gx + tx;
}

fn extra_in_scatter(rel: vec3<f32>, dn: vec3<f32>) -> vec3<f32> {
  var sum = vec3<f32>(0.0);
  if (lights.count.x > 0u) {
    for (var k = 0u; k < min(lights.count.x, 16u); k = k + 1u) {
      sum = sum + light_term(lights.items[k], rel, dn);
    }
  } else if (ext.mode.x != 0u) {
    let nd = ext.mode.z;
    for (var k = 0u; k < nd; k = k + 1u) {
      sum = sum + light_term(light_pool[k], rel, dn);
    }
    if (ext.mode.x == 1u) {
      for (var k = nd; k < ext.mode.y; k = k + 1u) {
        let l = light_pool[k];
        if (l.cone.z > 0.5) {
          continue;
        }
        sum = sum + light_term(l, rel, dn);
      }
    } else {
      let base = cluster_cell(rel) * (ext.grid.w + 1u);
      let count = min(cluster_data[base], ext.grid.w);
      for (var j = 0u; j < count; j = j + 1u) {
        sum = sum + light_term(light_pool[cluster_data[base + 1u + j]], rel, dn);
      }
    }
  }
  return sum;
}

fn hist_at(x: i32, y: i32, z: i32) -> vec4<f32> {
  let ix = u32(clamp(x, 0, i32(fog.grid.x) - 1));
  let iy = u32(clamp(y, 0, i32(fog.grid.y) - 1));
  let iz = u32(clamp(z, 0, i32(fog.grid.z) - 1));
  return hist[(iz * fog.grid.y + iy) * fog.grid.x + ix];
}

// The previous volume at the previous-frame position of the camera-relative point `rel`, trilinear.
// w < 0 when it was off screen or out of range.
fn history_at(rel: vec3<f32>) -> vec4<f32> {
  let pr = rel + fog.motion.xyz;
  let pc = fog.prev_vp * vec4<f32>(pr, 1.0);
  if (pc.w <= fog.depth.x) {
    return vec4<f32>(0.0, 0.0, 0.0, -1.0);
  }
  let ndc = pc.xy / pc.w;
  let u = ndc.x * 0.5 + 0.5;
  let v = 0.5 - ndc.y * 0.5;
  let kf = log(pc.w / fog.depth.x) / fog.depth.z * f32(fog.grid.z);
  if (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 || kf < 0.0 || kf > f32(fog.grid.z)) {
    return vec4<f32>(0.0, 0.0, 0.0, -1.0);
  }
  let fx = u * f32(fog.grid.x) - 0.5;
  let fy = v * f32(fog.grid.y) - 0.5;
  let fz = kf - 0.5;
  let x0 = i32(floor(fx));
  let y0 = i32(floor(fy));
  let z0 = i32(floor(fz));
  let tx = fx - floor(fx);
  let ty = fy - floor(fy);
  let tz = fz - floor(fz);
  let a = mix(mix(hist_at(x0, y0, z0), hist_at(x0 + 1, y0, z0), tx), mix(hist_at(x0, y0 + 1, z0), hist_at(x0 + 1, y0 + 1, z0), tx), ty);
  let b = mix(mix(hist_at(x0, y0, z0 + 1), hist_at(x0 + 1, y0, z0 + 1), tx), mix(hist_at(x0, y0 + 1, z0 + 1), hist_at(x0 + 1, y0 + 1, z0 + 1), tx), ty);
  return mix(a, b, tz);
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x >= fog.grid.x || gid.y >= fog.grid.y || gid.z >= fog.grid.z) {
    return;
  }
  let i = (gid.z * fog.grid.y + gid.y) * fog.grid.x + gid.x;
  let m = media[i];
  let dn = column_dir(gid.x, gid.y);
  let rel = dn * (slice_z(f32(gid.z) + fog.albedo.w) / dot(dn, view_fwd()));
  var scatter = vec3<f32>(0.0);
  if (m.w > 0.0) {
    var sun = frame.light_color.xyz * (PI * hg(dot(frame.light_dir.xyz, -dn), fog.dens.y));
    if (shadow.params.x > 0.5) {
      sun = sun * mix(1.0 - shadow.params.w, 1.0, sun_vis(rel));
    }
    scatter = m.xyz * (sun + extra_in_scatter(rel, dn) + frame.ambient.xyz * fog.dens.w);
  }
  var cur = vec4<f32>(scatter, m.w);
  if (fog.motion.w > 0.5 && fog.depth.w > 0.0) {
    let h = history_at(rel);
    if (h.w >= 0.0) {
      cur = mix(cur, h, fog.depth.w);
    }
  }
  light_out[i] = cur;
}
