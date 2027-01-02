struct Frame { light_dir: vec4<f32>, light_color: vec4<f32>, ambient: vec4<f32>, fog: vec4<f32>, cracks: vec4<f32>, crack_tint: vec4<f32> };
struct Draw { mvp: mat4x4<f32>, model: mat4x4<f32>, normal: mat3x3<f32>, base_color: vec4<f32>, params: vec4<f32> };
@group(0) @binding(0) var<uniform> frame: Frame;
// Extra lights and cascaded sun shadows (Phase 25, ADR-0037). `lights.count.x` is 0 and
// `shadow.params.x` is 0 when neither is in use, and the code below then does no extra arithmetic.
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
@group(0) @binding(1) var<uniform> lights: Lights;
@group(0) @binding(2) var<uniform> shadow: Shadow;
@group(0) @binding(3) var shadow_map: texture_depth_2d_array;
@group(0) @binding(4) var shadow_cmp: sampler_comparison;
// Phase 26 (ADR-0038): the light pool, per-cluster light lists, the extension uniform, shadowed
// local light matrices, the probe volume and the local shadow atlas. `ext.mode.x` is 0 (the
// uniform loop above), 1 (loop over the pool) or 2 (read the cluster lists).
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
@group(0) @binding(5) var<storage, read> light_pool: array<Light>;
@group(0) @binding(6) var<storage, read> cluster_data: array<u32>;
@group(0) @binding(7) var<uniform> ext: Ext;
@group(0) @binding(8) var<storage, read> local_vp: array<mat4x4<f32>>;
@group(0) @binding(9) var<storage, read> probes: array<vec4<f32>>;
@group(0) @binding(10) var local_map: texture_depth_2d_array;
// Phase 85 (ADR-0101): the image-based lighting environment (`engine_render::Environment`): nine
// irradiance coefficients, then five octahedral specular levels. `ext.probe_params.y` is its
// intensity and 0 when it is off.
@group(0) @binding(11) var<storage, read> ibl: array<vec4<f32>>;
// v1.29 (ADR-0142): the share of the sun that gets through the cloud layer, drawn before the scene
// into a window of `1 / cshadow.e1.w` metres seen along the sun. `cshadow.e1.w` is 0 when there is no
// mask (planets, scenes without cloud shadows): the lookup then returns 1 without a texture read.
struct CloudShadow { e1: vec4<f32>, e2: vec4<f32> };
@group(0) @binding(12) var<uniform> cshadow: CloudShadow;
@group(0) @binding(13) var cshadow_tex: texture_2d<f32>;
// Ground cloud shadows (v1.29, ADR-0142): the maths shared by the mask pass (post.wgsl) and the
// forward lit shader (lit_textured.wgsl embeds this text verbatim; a test compares the two). The
// CPU twins are `engine_render::cloud_shadow_uv`, `cloud_shadow_edge` and `cloud_shadow_transmit`.
// The mask is an orthographic view along the sun: `rel` is camera-relative, `e1` and `e2` span the
// plane across the sun's rays, `inv_extent` is 1 / the window side in metres.
fn cloud_shadow_uv(rel: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, inv_extent: f32) -> vec2<f32> {
  return vec2<f32>(dot(rel, e1), dot(rel, e2)) * inv_extent + vec2<f32>(0.5);
}
fn cloud_shadow_edge(uv: vec2<f32>) -> f32 {
  let d = max(abs(uv.x - 0.5), abs(uv.y - 0.5)) * 2.0;
  let t = clamp((d - 0.8) / 0.2, 0.0, 1.0);
  return 1.0 - t * t * (3.0 - 2.0 * t);
}
fn cloud_shadow_transmit(tau: f32) -> f32 {
  return 0.12 + 0.88 * exp(-0.5 * tau);
}
fn cloud_shadow_ambient(s: f32) -> f32 {
  return 1.0 - 0.3 * (1.0 - s);
}
fn cloud_shadow_at(rel: vec3<f32>) -> f32 {
  if (cshadow.e1.w <= 0.0) {
    return 1.0;
  }
  let uv = cloud_shadow_uv(rel, cshadow.e1.xyz, cshadow.e2.xyz, cshadow.e1.w);
  let edge = cloud_shadow_edge(uv);
  if (edge <= 0.0) {
    return 1.0;
  }
  // Bilinear by hand: the mask is read with textureLoad (no sampler in the frame group).
  let dims = vec2<f32>(textureDimensions(cshadow_tex));
  let p = uv * dims - vec2<f32>(0.5);
  let f = fract(p);
  let i0 = vec2<i32>(floor(p));
  let hi = vec2<i32>(dims) - vec2<i32>(1);
  let t00 = textureLoad(cshadow_tex, clamp(i0, vec2<i32>(0), hi), 0).x;
  let t10 = textureLoad(cshadow_tex, clamp(i0 + vec2<i32>(1, 0), vec2<i32>(0), hi), 0).x;
  let t01 = textureLoad(cshadow_tex, clamp(i0 + vec2<i32>(0, 1), vec2<i32>(0), hi), 0).x;
  let t11 = textureLoad(cshadow_tex, clamp(i0 + vec2<i32>(1, 1), vec2<i32>(0), hi), 0).x;
  let t = mix(mix(t00, t10, f.x), mix(t01, t11, f.x), f.y);
  return mix(1.0, t, edge);
}
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var base_tex: texture_2d<f32>;
@group(2) @binding(1) var base_smp: sampler;
// Phase 64 (ADR-0080): PBR surface materials. `pbr.b.w` is 0 for every plain texture, which then
// takes the original path below byte for byte. The CPU twin of the maths is `engine_render::pbr`.
struct PbrParams { a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, d: vec4<f32>, e: vec4<f32> };
@group(2) @binding(2) var normal_tex: texture_2d<f32>;
@group(2) @binding(3) var orm_tex: texture_2d<f32>;
@group(2) @binding(4) var<uniform> pbr: PbrParams;
@group(2) @binding(5) var pbr_smp: sampler;
// The PBR branch of the lights: set by `main_pbr`, read by the light loops below (private to the
// invocation, false for the original path).
var<private> g_on: bool;
// +1 for a front face, -1 for a back face (glTF `doubleSided`: the normal of a back face is flipped
// so it faces the viewer). Single-sided pipelines cull back faces, so they always see +1.
var<private> g_side: f32 = 1.0;
// The two lobes of a partial metal (v1.43, ADR-0156; CPU twin `engine_render::pbr` `Lobes`): the
// metal's F0 is the base colour, the dielectric's a scalar, each lobe has its multiple-scattering
// factor, and `g_diff` is the diffuse light weighted by one minus the dielectric Fresnel.
var<private> g_alb: vec3<f32>;
var<private> g_f0d: f32;
var<private> g_metal: f32;
var<private> g_ms_d: f32;
var<private> g_ms_m: vec3<f32>;
var<private> g_diff: vec3<f32>;
var<private> g_rough: f32;
var<private> g_coat_k: f32;
var<private> g_coat_rough: f32;
var<private> g_spec: vec3<f32>;
var<private> g_coat: vec3<f32>;
// What the screen-space reflection pass (v1.22) reads of a PBR surface: the shading normal and a
// negative code of (roughness, Fresnel weight) in the G-buffer's fourth channel
// (`engine_render::pack_surface`; negative so every `w > 0.5` consumer ignores it).
var<private> g_ssr_n: vec3<f32>;
var<private> g_ssr_w: f32;
// Instance buckets (Phase 24): `inst_visible` lists the instances to draw (the CPU twin or the
// cull kernel fills it), `draw.params.y` is the bucket's first slot when the draw cannot carry a
// first instance, `draw.mvp` is the camera-relative view-projection.
@group(3) @binding(0) var<storage, read> inst_models: array<mat4x4<f32>>;
@group(3) @binding(1) var<storage, read> inst_visible: array<u32>;
// Wind sway (v1.30, ADR-0143): the maths of the vertex displacement of foliage, embedded verbatim in
// the lit shader (a test compares the two). The CPU twins are `engine_render::wind_weight` and
// `wind_offset`. `ph` is the time angle over one period (the frame uniform carries `1 + ph`, 0 for no
// wind), `amp` the material's sway in metres, `weight` how much of it this vertex takes.
fn wind_weight(y: f32) -> f32 {
  let w = clamp(y * 0.08, 0.0, 1.0);
  return w * w;
}
// Ground cover (v1.31, ADR-0144): a material whose sway is negative moves like grass, flowers and
// ivy: the whole of it from a third of a metre up, not the 12 m of a tree.
fn wind_weight_low(y: f32) -> f32 {
  let w = clamp(y * 3.0, 0.0, 1.0);
  return w * w;
}
fn wind_offset(pos: vec3<f32>, phase: f32, ph: f32, amp: f32, weight: f32) -> vec3<f32> {
  let a = 10.0 * ph + phase + pos.y * 0.35;
  let b = 17.0 * ph + phase * 1.7 + pos.x * 0.5;
  let s = (sin(a) * 0.65 + sin(b) * 0.35 + 0.35) * amp * weight;
  return vec3<f32>(0.8 * s, 0.0, 0.6 * s);
}

// Anti-tiling (v1.37, ADR-0150): hex tiling of a repeating texture and a large-scale variation mask,
// embedded verbatim in the lit shader (a test compares the two). The CPU twins are
// `engine_render::hex_tile`, `hex_offset`, `macro_mask` and `macro_gain`.
//
// `hex_tile`: the plane is cut into triangles of a hexagonal grid; the three corners of the
// triangle holding `uv` each own a random offset into the texture, and the three offset reads are
// blended with weights that fall off with the seventh power of the barycentric coordinate, so
// nearly every point shows one patch and the patches meet in narrow bands. No loop, only integer
// hashing and `+ - * /` and `floor`, so the CPU twin is exact apart from float rounding.
struct HexTile { o0: vec2<f32>, o1: vec2<f32>, o2: vec2<f32>, w: vec3<f32> };
fn at_pcg(v: u32) -> u32 {
  let s = v * 747796405u + 2891336453u;
  let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
  return (w >> 22u) ^ w;
}
// A random offset in [0, 1) squared for a corner of the hex grid.
fn hex_offset(v: vec2<i32>) -> vec2<f32> {
  let h = at_pcg((bitcast<u32>(v.x) * 0x9E3779B1u) ^ at_pcg(bitcast<u32>(v.y) + 0x85EBCA6Bu));
  let g = at_pcg(h + 0x68E31DA4u);
  return vec2<f32>(f32(h >> 8u), f32(g >> 8u)) * (1.0 / 16777216.0);
}
fn hex_tile(uv: vec2<f32>) -> HexTile {
  let st = uv * 3.4641016;
  let sk = vec2<f32>(st.x, 1.15470054 * st.y - 0.57735027 * st.x);
  let base = floor(sk);
  let fr = sk - base;
  let z = 1.0 - fr.x - fr.y;
  let s = select(0.0, 1.0, z <= 0.0);
  let s2 = 2.0 * s - 1.0;
  let w1 = -z * s2;
  let w2 = s - fr.y * s2;
  let w3 = s - fr.x * s2;
  let b = vec2<i32>(base);
  let si = i32(s);
  var t: HexTile;
  t.o0 = hex_offset(b + vec2<i32>(si, si));
  t.o1 = hex_offset(b + vec2<i32>(si, 1 - si));
  t.o2 = hex_offset(b + vec2<i32>(1 - si, si));
  let a1 = w1 * w1;
  let a2 = w2 * w2;
  let a3 = w3 * w3;
  let p1 = a1 * a1 * a1 * w1;
  let p2 = a2 * a2 * a2 * w2;
  let p3 = a3 * a3 * a3 * w3;
  t.w = vec3<f32>(p1, p2, p3) / (p1 + p2 + p3);
  return t;
}
// Large-scale variation: smooth value noise in [0, 1] over `uv` in two octaves (wavelengths of
// about 11 and 4 texture repeats), the same for every material that asks for it.
fn macro_cell(c: vec2<i32>, salt: u32) -> f32 {
  let h = at_pcg((bitcast<u32>(c.x) * 0x9E3779B1u) ^ at_pcg(bitcast<u32>(c.y) + salt));
  return f32(h >> 8u) * (1.0 / 16777216.0);
}
fn macro_noise(p: vec2<f32>, salt: u32) -> f32 {
  let i = floor(p);
  let f = p - i;
  let u = f * f * (3.0 - 2.0 * f);
  let c = vec2<i32>(i);
  let a = macro_cell(c, salt);
  let b = macro_cell(c + vec2<i32>(1, 0), salt);
  let d = macro_cell(c + vec2<i32>(0, 1), salt);
  let e = macro_cell(c + vec2<i32>(1, 1), salt);
  return mix(mix(a, b, u.x), mix(d, e, u.x), u.y);
}
fn macro_mask(uv: vec2<f32>) -> f32 {
  return 0.65 * macro_noise(uv * 0.09, 0x1234u) + 0.35 * macro_noise(uv * 0.25, 0x5678u);
}
// The albedo factor of a mask value for strength `k` (0 to 1): up to 20 percent darker or lighter.
fn macro_gain(m: f32, k: f32) -> f32 {
  return 1.0 + 0.2 * k * (2.0 * m - 1.0);
}
// Close-range surface detail (v1.44, ADR-0157), embedded verbatim in the lit shader after
// anti_tile.wgsl (it uses that file's `macro_noise`). The CPU twins are
// `engine_render::detail_height`, `detail_gain`, `detail_fade` and `detail_slope`.
// Positions are in metres on the surface. No loop: three octaves written out.
fn detail_height(p: vec2<f32>) -> f32 {
  return 0.4 * macro_noise(p * 9.0, 0xD001u) + 0.35 * macro_noise(p * 31.0, 0xD002u) + 0.25 * macro_noise(p * 113.0, 0xD003u);
}
fn detail_gain(p: vec2<f32>) -> f32 {
  let m = 0.5 * macro_noise(p * 2.7, 0xD004u) + 0.3 * macro_noise(p * 13.0, 0xD005u) + 0.2 * macro_noise(p * 61.0, 0xD006u);
  return 0.78 + 0.44 * m;
}
fn detail_fade(distance: f32) -> f32 {
  let x = clamp((distance - 2.0) / 7.0, 0.0, 1.0);
  return 1.0 - x * x * (3.0 - 2.0 * x);
}
// The tangent-space tilt the relief adds: the negative height gradient times 12 mm of relief times `k`.
fn detail_slope(p: vec2<f32>, k: f32) -> vec2<f32> {
  let h = detail_height(p);
  let hx = detail_height(p + vec2<f32>(0.004, 0.0));
  let hy = detail_height(p + vec2<f32>(0.0, 0.004));
  let s = -k * 0.012 / 0.004;
  return vec2<f32>(s * (hx - h), s * (hy - h));
}

// Hex-tiled reads of one map (v1.37, ADR-0150): the corners whose weight is above 5 percent, blended
// and renormalised. Explicit gradients (of the unshifted uv), so the mip level does not depend on
// the offset and the reads may sit in non-uniform control flow.
var<private> g_hex: HexTile;
var<private> g_hex_on: bool = false;
fn hex_read(tex: texture_2d<f32>, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
  var acc = vec4<f32>(0.0);
  var wsum = 0.0;
  if (g_hex.w.x > 0.05) {
    acc = acc + textureSampleGrad(tex, pbr_smp, uv + g_hex.o0, gx, gy) * g_hex.w.x;
    wsum = wsum + g_hex.w.x;
  }
  if (g_hex.w.y > 0.05) {
    acc = acc + textureSampleGrad(tex, pbr_smp, uv + g_hex.o1, gx, gy) * g_hex.w.y;
    wsum = wsum + g_hex.w.y;
  }
  if (g_hex.w.z > 0.05) {
    acc = acc + textureSampleGrad(tex, pbr_smp, uv + g_hex.o2, gx, gy) * g_hex.w.z;
    wsum = wsum + g_hex.w.z;
  }
  return acc / wsum;
}
struct VsIn { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32> };
struct VsMorphIn { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) mpos: vec3<f32>, @location(4) muv: vec2<f32>, @location(5) mnrm: vec4<f32> };
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) nrm: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) rel: vec3<f32> };
@vertex fn vs_main(i: VsIn) -> VsOut {
  var o: VsOut;
  var p = i.pos;
  // Wind (v1.30): a material with sway moves all of its vertices; the phase follows the position.
  if (pbr.d.w != 0.0 && frame.light_color.w > 0.5) {
    p = p + wind_offset(i.pos, i.pos.x * 0.7 + i.pos.z * 0.9, frame.light_color.w - 1.0, abs(pbr.d.w), 1.0);
  }
  o.clip = draw.mvp * vec4<f32>(p, 1.0);
  o.nrm = draw.normal * i.nrm;
  o.uv = i.uv;
  o.rel = (draw.model * vec4<f32>(p, 1.0)).xyz;
  return o;
}
@vertex fn vs_instanced(i: VsIn, @builtin(instance_index) ii: u32) -> VsOut {
  let m = inst_models[inst_visible[u32(draw.params.y) + ii]];
  var p = i.pos;
  // Wind (v1.30): by height above the foot, out of phase between instances (the phase is the
  // instance's own yaw and scale, which is stable as the camera moves).
  if (pbr.d.w != 0.0 && frame.light_color.w > 0.5) {
    p = p + wind_offset(i.pos, m[0].x * 7.0 + m[0].z * 11.0, frame.light_color.w - 1.0, abs(pbr.d.w), select(wind_weight(i.pos.y), wind_weight_low(i.pos.y), pbr.d.w < 0.0));
  }
  let wp = m * vec4<f32>(p, 1.0);
  var o: VsOut;
  o.clip = draw.mvp * wp;
  // Inverse transpose by cofactors (columns b x c, c x a, a x b over the determinant); the
  // fragment shader normalises, so only the sign of the determinant matters.
  let a = m[0].xyz;
  let b = m[1].xyz;
  let c = m[2].xyz;
  let cof = mat3x3<f32>(cross(b, c), cross(c, a), cross(a, b));
  o.nrm = (cof * i.nrm) * select(1.0, -1.0, dot(a, cross(b, c)) < 0.0);
  o.uv = i.uv;
  o.rel = wp.xyz;
  return o;
}
// Blend toward the second position, uv and normal by draw.params.x. A zero second normal
// means no target and the vertex normal is kept.
@vertex fn vs_morph(i: VsMorphIn) -> VsOut {
  var o: VsOut;
  let t = draw.params.x;
  let p = mix(i.pos, i.mpos, t);
  o.clip = draw.mvp * vec4<f32>(p, 1.0);
  let tn = select(i.nrm, i.mnrm.xyz, dot(i.mnrm.xyz, i.mnrm.xyz) > 0.25);
  o.nrm = draw.normal * mix(i.nrm, tn, t);
  o.uv = mix(i.uv, i.muv, t);
  o.rel = (draw.model * vec4<f32>(p, 1.0)).xyz;
  return o;
}
// BRDF input contract (the CPU twin is `light_irradiance` in engine-render): each extra light adds
// `colour * (n.l * attenuation * spot)`, which the caller multiplies by the albedo. Point and
// spot lights: `attenuation = w^2 / max(d^2, 0.01)`, `w = clamp(1 - (d / range)^4, 0, 1)`; a spot
// multiplies by smoothstep(cos_outer, cos_inner, cos_angle). `v` is the unit vector to the viewer.
fn extra_lights(rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
  var sum = vec3<f32>(0.0);
  for (var k = 0u; k < lights.count.x; k = k + 1u) {
    let l = lights.items[k];
    let kind = u32(l.pos_kind.w);
    var to_l = -l.dir_range.xyz;
    var s = 1.0;
    if (kind != 0u) {
      let d = l.pos_kind.xyz - rel;
      let dist = length(d);
      if (dist <= 1.0e-6) {
        continue;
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
    let ndl = max(dot(n, to_l), 0.0);
    sum = sum + l.color.xyz * (ndl * s);
    if (g_on) {
      pbr_accumulate(l.color.xyz * s, n, v, to_l);
    } else if (frame.ambient.w > 0.0 && ndl > 0.0) {
      let h = normalize(v + to_l);
      sum = sum + l.color.xyz * (frame.ambient.w * pow(max(dot(n, h), 0.0), 40.0) * s);
    }
  }
  return sum;
}

// One pool light's term (the same maths as `extra_lights`, returned instead of accumulated).
fn pool_light(l: Light, rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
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
    // Out of range or outside the cone: every term below is a product with `s`, so it adds 0. A
    // cluster's list holds the lights that reach the cluster, not the pixel (v1.37, ADR-0150).
    if (s <= 0.0) {
      return vec3<f32>(0.0);
    }
  }
  let ndl = max(dot(n, to_l), 0.0);
  var sum = l.color.xyz * (ndl * s);
  if (g_on) {
    pbr_accumulate(l.color.xyz * s, n, v, to_l);
  } else if (frame.ambient.w > 0.0 && ndl > 0.0) {
    let h = normalize(v + to_l);
    sum = sum + l.color.xyz * (frame.ambient.w * pow(max(dot(n, h), 0.0), 40.0) * s);
  }
  return sum;
}

// Cluster of a camera-relative point: the CPU twin is `cluster_cell_of` in engine-render.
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

fn at4u(v: vec4<u32>, i: i32) -> u32 {
  return select(select(select(v.x, v.y, i == 1), v.z, i == 2), v.w, i == 3);
}
fn slot_params(s: i32) -> vec4<f32> {
  return select(select(select(ext.slot0, ext.slot1, s == 1), ext.slot2, s == 2), ext.slot3, s == 3);
}

// Fraction of shadowed local light `l` (slot `s`) that reaches `rel` in [0, 1]. A spot light has
// one perspective tile, a point light six cube faces (`point_face` in engine-render picks the
// face the same way). The compare taps are unconditional (no loop or branch around them): four
// hardware 2x2 compare taps on a half-texel grid, a 3x3 footprint.
fn local_visibility(s: i32, l: Light, rel: vec3<f32>, n: vec3<f32>) -> f32 {
  let kind = u32(l.pos_kind.w);
  let sp = slot_params(s);
  let to_p = rel - l.pos_kind.xyz;
  let a = abs(to_p);
  var face = 4u + select(0u, 1u, to_p.z < 0.0);
  if (a.x >= a.y && a.x >= a.z) {
    face = select(0u, 1u, to_p.x < 0.0);
  } else if (a.y >= a.z) {
    face = 2u + select(0u, 1u, to_p.y < 0.0);
  }
  face = select(0u, face, kind == 1u);
  let tile = at4u(ext.slot_tile, s) + face;
  let m = local_vp[tile];
  let w0 = max((m * vec4<f32>(rel, 1.0)).w, 1.0e-3);
  let texel_w = 2.0 * sp.z * w0 / ext.local2.y;
  let to_l = normalize(l.pos_kind.xyz - rel);
  let ndl = max(dot(n, to_l), 0.0);
  let sin_t = sqrt(max(1.0 - ndl * ndl, 0.0));
  let tan_t = min(sin_t / max(ndl, 0.05), 8.0);
  let p = rel + n * (ext.local2.x * texel_w * sin_t);
  let q = m * vec4<f32>(p, 1.0);
  let w = max(q.w, 1.0e-3);
  let ndc = q.xyz / w;
  let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
  // Depth bias in texels converted to NDC depth: d(ndc.z)/d(distance) = f n / (d^2 (f - n)).
  let dzdd = sp.y * sp.x / (w * w * (sp.y - sp.x));
  let z = ndc.z - ext.local.z * texel_w * (1.0 + tan_t) * dzdd;
  let t = ext.local.y;
  let ti = i32(tile);
  var sum = 0.0;
  sum = sum + textureSampleCompareLevel(local_map, shadow_cmp, uv + vec2<f32>(-0.5, -0.5) * t, ti, z);
  sum = sum + textureSampleCompareLevel(local_map, shadow_cmp, uv + vec2<f32>(0.5, -0.5) * t, ti, z);
  sum = sum + textureSampleCompareLevel(local_map, shadow_cmp, uv + vec2<f32>(-0.5, 0.5) * t, ti, z);
  sum = sum + textureSampleCompareLevel(local_map, shadow_cmp, uv + vec2<f32>(0.5, 0.5) * t, ti, z);
  let inside = q.w > 1.0e-3 && uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0 && ndc.z <= 1.0;
  return select(1.0, sum * 0.25, inside);
}

fn slot_term(s: i32, rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
  let li = at4u(ext.slot_light, s);
  let live = li != 0xffffffffu;
  let l = light_pool[select(0u, li, live)];
  let spec0 = g_spec;
  let diff0 = g_diff;
  let coat0 = g_coat;
  let base = pool_light(l, rel, n, v);
  let vis = local_visibility(s, l, rel, n);
  let k = select(0.0, mix(1.0 - ext.local.w, 1.0, vis), live);
  if (g_on) {
    // The light's PBR terms (specular, diffuse, coat) accumulated inside `pool_light`; the shadow
    // takes its share of them as it does of the returned sum (v1.43, ADR-0156).
    g_spec = spec0 + (g_spec - spec0) * k;
    g_diff = diff0 + (g_diff - diff0) * k;
    g_coat = coat0 + (g_coat - coat0) * k;
  }
  return base * k;
}

// Every light of the pool: the directional ones always, the local ones either by looping over
// the pool (mode 1) or through the cluster list of the point (mode 2). Shadowed local lights
// (`cone.z` = 1) are skipped here and evaluated by `slot_lights`.
fn pool_lights(rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
  var sum = vec3<f32>(0.0);
  let nd = ext.mode.z;
  for (var k = 0u; k < nd; k = k + 1u) {
    sum = sum + pool_light(light_pool[k], rel, n, v);
  }
  if (ext.mode.x == 1u) {
    for (var k = nd; k < ext.mode.y; k = k + 1u) {
      let l = light_pool[k];
      if (l.cone.z > 0.5) {
        continue;
      }
      sum = sum + pool_light(l, rel, n, v);
    }
  } else {
    let base = cluster_cell(rel) * (ext.grid.w + 1u);
    let count = min(cluster_data[base], ext.grid.w);
    for (var j = 0u; j < count; j = j + 1u) {
      sum = sum + pool_light(light_pool[cluster_data[base + 1u + j]], rel, n, v);
    }
  }
  // Only the slots that hold a light: a dead slot adds exactly 0 (v1.37, ADR-0150).
  let slots = i32(ext.local.x + 0.5);
  if (slots > 0) {
    sum = sum + slot_term(0, rel, n, v);
  }
  if (slots > 1) {
    sum = sum + slot_term(1, rel, n, v);
  }
  if (slots > 2) {
    sum = sum + slot_term(2, rel, n, v);
  }
  if (slots > 3) {
    sum = sum + slot_term(3, rel, n, v);
  }
  return sum;
}

// Component `i` of a vec4 without a dynamic vector index (WARP crashes compiling one).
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

// One cascade's visibility of the point `rel` (camera-relative, world axes): the point is moved
// along the normal by `normal_bias` texels (scaled by the sine of the angle to the light), the
// compare depth is lowered by `depth_bias` texels times (1 + tan of that angle), and a 3x3 grid
// of hardware 2x2 compare taps (a 4x4 filter) gives the fraction lit.
fn shadow_tap(c: i32, rel: vec3<f32>, n: vec3<f32>, ndl: f32) -> f32 {
  let sin_t = sqrt(max(1.0 - ndl * ndl, 0.0));
  let tan_t = min(sin_t / max(ndl, 0.05), 8.0);
  let texel = at4(shadow.texel, c);
  let p = rel + n * (shadow.bias.x * texel * sin_t);
  var m = shadow.vp[0];
  if (c == 1) {
    m = shadow.vp[1];
  } else if (c == 2) {
    m = shadow.vp[2];
  } else if (c == 3) {
    m = shadow.vp[3];
  }
  let q = m * vec4<f32>(p, 1.0);
  let uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0 || q.z > 1.0) {
    return 1.0;
  }
  let z = q.z - (shadow.bias.y * texel * (1.0 + tan_t)) / at4(shadow.depth_range, c);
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

// Fraction of the sun that reaches `rel` in [0, 1]: the cascade is chosen by the distance along
// the view axis, the last `blend_fraction` of a slice blends into the next cascade, and beyond
// the last split everything is lit.
fn sun_visibility(rel: vec3<f32>, n: vec3<f32>, ndl: f32) -> f32 {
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
  let v1 = shadow_tap(c, rel, n, ndl);
  if (t <= 0.0) {
    return v1;
  }
  return mix(v1, shadow_tap(c2, rel, n, ndl), t);
}

fn shadow_tint(depth: f32) -> vec3<f32> {
  let c = cascade_index(depth);
  if (c == 0) {
    return vec3<f32>(1.0, 0.45, 0.45);
  }
  if (c == 1) {
    return vec3<f32>(0.45, 1.0, 0.45);
  }
  if (c == 2) {
    return vec3<f32>(0.5, 0.6, 1.0);
  }
  return vec3<f32>(1.0, 1.0, 0.45);
}

// Lit sun term scale: the shadowed part keeps `1 - strength` of the sun.
fn sun_scale(vis: f32) -> f32 {
  return mix(1.0 - shadow.params.w, 1.0, vis);
}

// Probe `ix, iy, iz` coefficient `k` (rgb).
fn probe_at(ix: u32, iy: u32, iz: u32, k: u32) -> vec3<f32> {
  let dx = ext.probe_dims.x;
  let dy = ext.probe_dims.y;
  return probes[((iz * dy + iy) * dx + ix) * 4u + k].xyz;
}

// Trilinear L1 ambient of the probe volume at `rel` for normal `n` (engine-render/src/probe.rs).
fn probe_ambient(rel: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
  let dims = vec3<f32>(ext.probe_dims.xyz);
  let g = clamp((rel - ext.probe_origin.xyz) / ext.probe_origin.w, vec3<f32>(0.0), dims - vec3<f32>(1.0));
  let lo = min(floor(g), max(dims - vec3<f32>(2.0), vec3<f32>(0.0)));
  let t = g - lo;
  let i0 = vec3<u32>(lo);
  let i1 = min(i0 + vec3<u32>(1u), ext.probe_dims.xyz - vec3<u32>(1u));
  var sh0 = vec3<f32>(0.0);
  var sh1 = vec3<f32>(0.0);
  var sh2 = vec3<f32>(0.0);
  var sh3 = vec3<f32>(0.0);
  for (var c = 0u; c < 8u; c = c + 1u) {
    let sx = (c & 1u) == 1u;
    let sy = ((c >> 1u) & 1u) == 1u;
    let sz = ((c >> 2u) & 1u) == 1u;
    let w = select(1.0 - t.x, t.x, sx) * select(1.0 - t.y, t.y, sy) * select(1.0 - t.z, t.z, sz);
    let ix = select(i0.x, i1.x, sx);
    let iy = select(i0.y, i1.y, sy);
    let iz = select(i0.z, i1.z, sz);
    sh0 = sh0 + w * probe_at(ix, iy, iz, 0u);
    sh1 = sh1 + w * probe_at(ix, iy, iz, 1u);
    sh2 = sh2 + w * probe_at(ix, iy, iz, 2u);
    sh3 = sh3 + w * probe_at(ix, iy, iz, 3u);
  }
  return max(sh0 + sh1 * n.y + sh2 * n.z + sh3 * n.x, vec3<f32>(0.0)) * ext.probe_params.x;
}

// Additive mode (`ext.mode.w == 2`): the volume's weight is 1 inside the grid and falls
// smoothly to 0 over `probe_params.z` metres outside it (`ProbeVolume::evaluate_added`).
fn probe_fade(rel: vec3<f32>) -> f32 {
  let lo = ext.probe_origin.xyz;
  let hi = lo + (vec3<f32>(ext.probe_dims.xyz) - vec3<f32>(1.0)) * ext.probe_origin.w;
  let out = rel - clamp(rel, lo, hi);
  let t = clamp(1.0 - length(out) / ext.probe_params.z, 0.0, 1.0);
  return t * t * (3.0 - 2.0 * t);
}

// ---- Phase 85: image-based lighting (the CPU twin is `engine_render::ibl`) --------------------
fn ibl_irradiance(n: vec3<f32>) -> vec3<f32> {
  var out = ibl[0].xyz * 0.282095;
  out = out + ibl[1].xyz * (0.488603 * n.y);
  out = out + ibl[2].xyz * (0.488603 * n.z);
  out = out + ibl[3].xyz * (0.488603 * n.x);
  out = out + ibl[4].xyz * (1.092548 * n.x * n.y);
  out = out + ibl[5].xyz * (1.092548 * n.y * n.z);
  out = out + ibl[6].xyz * (0.315392 * (3.0 * n.z * n.z - 1.0));
  out = out + ibl[7].xyz * (1.092548 * n.x * n.z);
  out = out + ibl[8].xyz * (0.546274 * (n.x * n.x - n.y * n.y));
  return max(out, vec3<f32>(0.0)) * ext.probe_params.y;
}
fn ibl_level_res(l: u32) -> i32 {
  if (l < 2u) { return 32; }
  if (l == 2u) { return 16; }
  if (l == 3u) { return 8; }
  return 4;
}
fn ibl_level_offset(l: u32) -> u32 {
  if (l == 0u) { return 0u; }
  if (l == 1u) { return 1024u; }
  if (l == 2u) { return 2048u; }
  if (l == 3u) { return 2304u; }
  return 2368u;
}
fn ibl_texel(l: u32, i0: i32, j0: i32) -> vec3<f32> {
  let n = ibl_level_res(l);
  var i = i0;
  var j = j0;
  if (i < 0) {
    i = -1 - i;
    j = n - 1 - j;
  } else if (i >= n) {
    i = 2 * n - 1 - i;
    j = n - 1 - j;
  }
  if (j < 0) {
    j = -1 - j;
    i = n - 1 - i;
  } else if (j >= n) {
    j = 2 * n - 1 - j;
    i = n - 1 - i;
  }
  i = clamp(i, 0, n - 1);
  j = clamp(j, 0, n - 1);
  return ibl[9u + ibl_level_offset(l) + u32(j * n + i)].xyz;
}
fn ibl_sample(l: u32, d: vec3<f32>) -> vec3<f32> {
  let s = abs(d.x) + abs(d.y) + abs(d.z);
  let x = d.x / s;
  let z = d.z / s;
  var a = x;
  var b = z;
  if (d.y < 0.0) {
    a = (1.0 - abs(z)) * select(-1.0, 1.0, x >= 0.0);
    b = (1.0 - abs(x)) * select(-1.0, 1.0, z >= 0.0);
  }
  let nf = f32(ibl_level_res(l));
  let fx = (a * 0.5 + 0.5) * nf - 0.5;
  let fy = (b * 0.5 + 0.5) * nf - 0.5;
  let x0 = floor(fx);
  let y0 = floor(fy);
  let tx = fx - x0;
  let ty = fy - y0;
  let i = i32(x0);
  let j = i32(y0);
  let top = mix(ibl_texel(l, i, j), ibl_texel(l, i + 1, j), tx);
  let bottom = mix(ibl_texel(l, i, j + 1), ibl_texel(l, i + 1, j + 1), tx);
  return mix(top, bottom, ty);
}
fn ibl_specular(d: vec3<f32>, roughness: f32) -> vec3<f32> {
  let lf = clamp(roughness, 0.0, 1.0) * 4.0;
  let l0 = min(u32(floor(lf)), 3u);
  let t = lf - f32(l0);
  return mix(ibl_sample(l0, d), ibl_sample(l0 + 1u, d), t) * ext.probe_params.y;
}

// The ambient term: the baked probe volume when one is bound, else the image-based environment,
// else the constant of the frame.
fn ambient_at(rel: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
  if (ext.mode.w == 1u) {
    return probe_ambient(rel, n);
  }
  var base = frame.ambient.xyz;
  if (ext.probe_params.y > 0.0) {
    base = ibl_irradiance(n);
  }
  if (ext.mode.w == 2u) {
    let w = probe_fade(rel);
    if (w > 0.0) {
      base = base + probe_ambient(rel, n) * w;
    }
  }
  return base;
}

// ---- Phase 64: PBR (the CPU twin is `engine_render::pbr`) -------------------------------------
fn pbr_pow5(x: f32) -> f32 {
  let x2 = x * x;
  return x2 * x2 * x;
}
fn pbr_ggx(ndh: f32, alpha: f32) -> f32 {
  let a2 = alpha * alpha;
  let d = ndh * ndh * (a2 - 1.0) + 1.0;
  return a2 / (d * d);
}
fn pbr_visibility(ndl: f32, ndv: f32, alpha: f32) -> f32 {
  let a2 = alpha * alpha;
  let gv = ndl * sqrt(ndv * ndv * (1.0 - a2) + a2);
  let gl = ndv * sqrt(ndl * ndl * (1.0 - a2) + a2);
  return 0.5 / max(gv + gl, 1.0e-6);
}
// Adds one light's base-layer and clear-coat specular (`radiance` already carries attenuation and
// visibility; the diffuse part stays in the callers' sums).
fn pbr_accumulate(radiance: vec3<f32>, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>) {
  let ndl = dot(n, l);
  if (ndl <= 0.0) {
    return;
  }
  let ndv = max(dot(n, v), 1.0e-4);
  let h = normalize(v + l);
  let ndh = clamp(dot(n, h), 0.0, 1.0);
  let vdh = clamp(dot(v, h), 0.0, 1.0);
  let r = clamp(g_rough, 0.045, 1.0);
  let alpha = r * r;
  let p5 = pbr_pow5(1.0 - vdh);
  let fres_d = g_f0d + (1.0 - g_f0d) * p5;
  let fres_m = g_alb + (vec3<f32>(1.0) - g_alb) * p5;
  let f = vec3<f32>(fres_d * g_ms_d) * (1.0 - g_metal) + fres_m * g_ms_m * g_metal;
  g_spec = g_spec + radiance * (f * (pbr_ggx(ndh, alpha) * pbr_visibility(ndl, ndv, alpha) * ndl));
  g_diff = g_diff + radiance * (ndl * (1.0 - fres_d));
  if (g_coat_k > 0.0) {
    let rc = clamp(g_coat_rough, 0.045, 1.0);
    let fc = 0.04 + 0.96 * pbr_pow5(1.0 - vdh);
    let k = g_coat_k * fc * pbr_ggx(ndh, rc * rc) * (0.25 / max(vdh * vdh, 1.0e-4)) * ndl;
    g_coat = g_coat + radiance * k;
  }
}
// Directional albedo `A`, `B` of the specular lobe (`engine_render::dfg`, the same fit as the lab).
fn dfg_poly_a(x: f32, y: f32) -> f32 {
  let p0 = (((((0.11165209) * y + (-0.00101844)) * y + (-0.20001242)) * y + (-0.08528244)) * y + (0.00636094)) * y + (0.75801593);
  let p1 = (((((-0.01814501) * y + (-0.50447130)) * y + (0.46708769)) * y + (0.50049162)) * y + (-0.97424513)) * y + (0.13536073);
  let p2 = (((((-1.63364840) * y + (1.31790459)) * y + (1.85525668)) * y + (-1.68460393)) * y + (-0.03087825)) * y + (0.24563244);
  let p3 = (((((1.30670798) * y + (0.36063334)) * y + (-2.32978606)) * y + (-0.14977640)) * y + (1.13180101)) * y + (-0.21815225);
  let p4 = (((((1.91155875) * y + (-1.77841377)) * y + (-1.76715267)) * y + (1.85708177)) * y + (-0.06295714)) * y + (-0.18371326);
  let p5 = (((((-1.66156805) * y + (0.80099130)) * y + (1.97853839)) * y + (-0.88476676)) * y + (-0.44315028)) * y + (0.17754681);
  return (((((p5) * x + p4) * x + p3) * x + p2) * x + p1) * x + p0;
}

fn dfg_poly_b(x: f32, y: f32) -> f32 {
  let p0 = (((((0.05096435) * y + (-0.13586925)) * y + (0.03755658)) * y + (0.16028963)) * y + (-0.18551183)) * y + (0.08216460);
  let p1 = (((((-0.50992000) * y + (0.49575156)) * y + (0.44571954)) * y + (-0.70466447)) * y + (0.39367729)) * y + (-0.15846355);
  let p2 = (((((0.74913186) * y + (-0.02938212)) * y + (-1.28890121)) * y + (0.48453370)) * y + (0.15524940)) * y + (-0.01011257);
  let p3 = (((((0.57710081) * y + (-1.00029922)) * y + (-0.00532527)) * y + (0.80473393)) * y + (-0.48586565)) * y + (0.10514484);
  let p4 = (((((-1.56158292) * y + (0.50630820)) * y + (2.03436542)) * y + (-0.83407652)) * y + (-0.28011811)) * y + (0.05748445);
  let p5 = (((((0.68926466) * y + (0.17664160)) * y + (-1.22584522)) * y + (0.07886302)) * y + (0.40783432)) * y + (-0.07649176);
  return (((((p5) * x + p4) * x + p3) * x + p2) * x + p1) * x + p0;
}
fn pbr_environment(ambient: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
  return ambient * (0.5 + 1.0 * (0.5 + 0.5 * dir.y));
}
// Tangent frame from screen-space derivatives (no tangent attribute): the unit directions of
// increasing u and increasing v in the tangent plane of `ng`, so +Y of a normal map points towards
// decreasing v.
struct Tbn { t: vec3<f32>, b: vec3<f32> };
fn pbr_frame(ng: vec3<f32>, rel: vec3<f32>, uv: vec2<f32>) -> Tbn {
  let dp1 = dpdx(rel);
  let dp2 = dpdy(rel);
  let duv1 = dpdx(uv);
  let duv2 = dpdy(uv);
  // Solve dp = T du + B dv for the two screen derivatives; only the sign of the determinant is
  // needed because the axes are normalised (and flipped with the mirrored uv winding).
  let det = duv1.x * duv2.y - duv1.y * duv2.x;
  let sgn = select(-1.0, 1.0, det >= 0.0);
  var t = (dp1 * duv2.y - dp2 * duv1.y) * sgn;
  var b = (dp2 * duv1.x - dp1 * duv2.x) * sgn;
  t = t - ng * dot(ng, t);
  b = b - ng * dot(ng, b);
  let tl = max(dot(t, t), 1.0e-20);
  let bl = max(dot(b, b), 1.0e-20);
  return Tbn(t * inverseSqrt(tl), b * inverseSqrt(bl));
}
fn pbr_perturb(f: Tbn, ng: vec3<f32>, ts: vec3<f32>) -> vec3<f32> {
  return normalize(f.t * ts.x - f.b * ts.y + ng * ts.z);
}
// Parallax occlusion mapping (v1.23, ADR-0131): the uv the view ray hits the relief at. The height
// map is the alpha of the orm map (1 = high). The CPU twin is `engine_render::parallax_uv`; the
// derivatives of the unshifted uv pick the mip level so the march stays in uniform control flow of
// the filter.
const POM_STEPS: i32 = 16;
const POM_MIN_COS: f32 = 0.12;
fn pom_depth(uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> f32 {
  if (g_hex_on) {
    return 1.0 - hex_read(orm_tex, uv, gx, gy).w;
  }
  return 1.0 - textureSampleGrad(orm_tex, pbr_smp, uv, gx, gy).w;
}
fn pom_uv(uv: vec2<f32>, view_ts: vec3<f32>, depth: f32) -> vec2<f32> {
  let gx = dpdx(uv);
  let gy = dpdy(uv);
  let layer = 1.0 / f32(POM_STEPS);
  let delta = -view_ts.xy / max(view_ts.z, POM_MIN_COS) * depth * layer;
  var cur = uv;
  var cur_d = pom_depth(cur, gx, gy);
  if (cur_d <= 0.0) {
    return uv;
  }
  var ray = 0.0;
  for (var k = 0; k < POM_STEPS; k = k + 1) {
    if (ray >= cur_d) {
      break;
    }
    cur = cur + delta;
    cur_d = pom_depth(cur, gx, gy);
    ray = ray + layer;
  }
  let prev = cur - delta;
  let after = cur_d - ray;
  let before = pom_depth(prev, gx, gy) - (ray - layer);
  let w = after / min(after - before, -1.0e-6);
  return cur + (prev - cur) * clamp(w, 0.0, 1.0);
}
fn main_pbr(i: VsOut) -> vec4<f32> {
  g_on = true;
  let ng = normalize(i.nrm) * g_side;
  var n = ng;
  var uv = i.uv;
  let fr_ts = pbr_frame(ng, i.rel, i.uv);
  // Anti-tiling: `pbr.b.w` is 1 plus the strength.
  let anti = pbr.b.w - 1.0;
  let gx = dpdx(i.uv);
  let gy = dpdy(i.uv);
  g_hex_on = anti > 0.0;
  if (g_hex_on) {
    g_hex = hex_tile(i.uv);
  }
  if (pbr.c.w > 0.0 && pbr.c.y > 0.5) {
    let e = -normalize(i.rel);
    uv = pom_uv(i.uv, vec3<f32>(dot(e, fr_ts.t), dot(e, fr_ts.b), dot(e, ng)), pbr.c.w);
  }
  // Close-range detail (v1.44, ADR-0157): `pbr.e.x` is the strength (0 off), `pbr.e.yz` the metres per
  // uv unit; it fades out between 2 and 9 m from the eye and costs nothing beyond.
  let det = pbr.e.x * detail_fade(length(i.rel));
  let det_p = i.uv * pbr.e.yz;
  if (pbr.c.x > 0.5) {
    var t = vec3<f32>(0.0);
    if (anti > 0.0) {
      t = hex_read(normal_tex, uv, gx, gy).xyz * 2.0 - 1.0;
    } else {
      t = textureSample(normal_tex, pbr_smp, uv).xyz * 2.0 - 1.0;
    }
    var tn = vec3<f32>(t.xy * pbr.b.y, t.z);
    if (det > 0.0) {
      tn = vec3<f32>(tn.xy + detail_slope(det_p, det), tn.z);
    }
    n = pbr_perturb(fr_ts, ng, tn);
  } else if (det > 0.0) {
    n = pbr_perturb(fr_ts, ng, vec3<f32>(detail_slope(det_p, det), 1.0));
  }
  var tex = vec4<f32>(0.0);
  if (anti > 0.0) {
    let b = hex_read(base_tex, uv, gx, gy);
    tex = vec4<f32>(b.rgb * macro_gain(macro_mask(i.uv), anti), b.a) * draw.base_color;
  } else {
    tex = textureSample(base_tex, pbr_smp, uv) * draw.base_color;
  }
  if (det > 0.0) {
    tex = vec4<f32>(tex.rgb * mix(1.0, detail_gain(det_p), min(det, 1.0)), tex.a);
  }
  var rough = pbr.a.x;
  var metal = pbr.a.y;
  var occl = 1.0;
  if (pbr.c.y > 0.5) {
    var o = vec3<f32>(0.0);
    if (anti > 0.0) {
      o = hex_read(orm_tex, uv, gx, gy).xyz;
    } else {
      o = textureSample(orm_tex, pbr_smp, uv).xyz;
    }
    occl = mix(1.0, o.x, pbr.b.z);
    rough = rough * o.y;
    metal = metal * o.z;
  }
  // Alpha test (glTF `MASK`): `pbr.c.z` is the cutoff, 0 for none. After every derivative use (the
  // frame, the three map reads), so the discarded fragment still took part in them, and before the
  // lighting, so a cut-out leaf does not pay for shading it never shows (v1.37, ADR-0150). The CPU
  // twin is `engine_render::alpha_test_passes`.
  if (pbr.c.z > 0.0 && tex.a < pbr.c.z) {
    discard;
  }
  let refl = pbr.b.x;
  g_alb = tex.rgb;
  g_f0d = 0.16 * refl * refl;
  g_metal = metal;
  g_rough = rough;
  g_coat_k = pbr.a.z;
  g_coat_rough = pbr.a.w;
  g_spec = vec3<f32>(0.0);
  g_coat = vec3<f32>(0.0);
  g_diff = vec3<f32>(0.0);
  let v = -normalize(i.rel);
  let ndv = max(dot(n, v), 1.0e-4);
  let dfg_x = 2.0 * sqrt(clamp(ndv, 0.02, 1.0)) - 1.0;
  let dfg_y = 2.0 * clamp(rough, 0.045, 1.0) - 1.0;
  let ab_x = clamp(dfg_poly_a(dfg_x, dfg_y), 0.0, 1.0);
  let ab_y = clamp(dfg_poly_b(dfg_x, dfg_y), 0.0, 1.0);
  let ms_k = 1.0 / max(ab_x + ab_y, 0.05) - 1.0;
  g_ms_d = 1.0 + g_f0d * ms_k;
  g_ms_m = vec3<f32>(1.0) + tex.rgb * ms_k;
  let sun_l = -frame.light_dir.xyz;
  var vis = 1.0;
  let ndl_g = dot(ng, sun_l);
  if (shadow.params.x > 0.5 && ndl_g > 0.0) {
    vis = sun_scale(sun_visibility(i.rel, ng, ndl_g));
  }
  let cs = cloud_shadow_at(i.rel);
  let sun = frame.light_color.xyz * (vis * cs);
  pbr_accumulate(sun, n, v, sun_l);
  var extra = vec3<f32>(0.0);
  if (lights.count.x > 0u) {
    extra = extra_lights(i.rel, n, v);
  } else if (ext.mode.x != 0u) {
    extra = pool_lights(i.rel, n, v);
  }
  let amb = ambient_at(i.rel, n) * cloud_shadow_ambient(cs);
  let r = n * (2.0 * dot(n, v)) - v;
  var env = pbr_environment(amb, r);
  var env_coat = env;
  if (ext.probe_params.y > 0.0) {
    env = ibl_specular(r, rough);
    env_coat = select(env, ibl_specular(r, g_coat_rough), g_coat_k > 0.0);
  }
  let spec_d = (g_f0d * ab_x + ab_y) * g_ms_d;
  let spec_m = (tex.rgb * ab_x + vec3<f32>(ab_y)) * g_ms_m;
  let fr = vec3<f32>(spec_d) * (1.0 - metal) + spec_m * metal;
  let diffuse_amb = amb * occl * max(1.0 - spec_d, 0.0);
  let base = tex.rgb * (1.0 - metal) * (g_diff + diffuse_amb) + g_spec + env * fr * occl;
  g_ssr_n = n;
  let ssr_weight = clamp(dot(fr, vec3<f32>(0.2126, 0.7152, 0.0722)) * occl, 0.0, 1.0);
  g_ssr_w = -(1.0 + (round(clamp(rough, 0.0, 1.0) * 31.0) * 32.0 + round(sqrt(ssr_weight) * 31.0)) / 1024.0);
  let fcv = 0.04 + 0.96 * pbr_pow5(1.0 - clamp(ndv, 0.0, 1.0));
  var color = vec4<f32>(base * (1.0 - g_coat_k * fcv) + g_coat + env_coat * (g_coat_k * fcv * occl), tex.a);
  if (shadow.params.x > 0.5 && shadow.bias.z > 0.5) {
    color = vec4<f32>(color.rgb * shadow_tint(dot(i.rel, shadow.cam_fwd.xyz)), color.a);
  }
  // Phase 86 (ADR-0102): the emissive factor of the material, added before the fog.
  color = vec4<f32>(color.rgb + pbr.d.xyz, color.a);
  if (frame.fog.w > 0.0) {
    let d2 = dot(i.rel, i.rel);
    let k = frame.fog.w * frame.fog.w;
    let f = (d2 * k) / (1.0 + d2 * k);
    color = vec4<f32>(mix(color.rgb, frame.fog.rgb, f), color.a);
  }
  return color;
}

// World-fixed cracked surface (ADR-0178, `engine_render::SurfaceCracks`): crossing families of
// long double ridges. A family is the planes where `dot(anch, k) / PERIOD` (integer `k`, so the
// period holds) bent by a periodic noise is a whole number. `x` is the signed distance from such a
// plane along the surface in ridge half-widths, the height is `lip(x) - groove(x)` and its slope
// tilts the normal. A family fades out when its half-width falls under a few pixels, so nothing
// aliases and far views are unchanged, and where its plane lies flat along the surface.
struct Cracked { alb: vec3<f32>, n: vec3<f32> };
fn cracked(rel: vec3<f32>, n0: vec3<f32>, alb0: vec3<f32>) -> Cracked {
  let px = max(length(dpdx(rel)), length(dpdy(rel)));
  let anch = rel + frame.cracks.xyz;
  var waves = array<vec3<f32>, 6>(
    vec3<f32>(29.0, -17.0, 31.0), vec3<f32>(-23.0, -37.0, 19.0), vec3<f32>(61.0, 83.0, -47.0),
    vec3<f32>(-52.0, 97.0, 41.0), vec3<f32>(211.0, 150.0, -206.0), vec3<f32>(-520.0, 310.0, 620.0));
  // Noise cells of the bend and of the patches (powers of two).
  var cells = array<i32, 6>(64, 64, 128, 128, 512, 1024);
  var alb = alb0;
  var tilt = vec3<f32>(0.0);
  for (var i = 0; i < 6; i = i + 1) {
    let k = waves[i] / PERIOD;
    let c = cells[i];
    let per_m = f32(c) / PERIOD;
    let half_w = 0.035 / length(k);
    let t = k - n0 * dot(k, n0);
    var w = smoothstep(0.7 * px, 2.5 * px, half_w) * frame.cracks.w * smoothstep(0.25, 0.6, length(t) / length(k));
    if (w <= 0.002) {
      continue;
    }
    // Broken up: each ridge comes and goes along its length.
    w = w * smoothstep(0.35, 0.65, vnoise(anch * (0.5 * per_m), c / 2, 431u + u32(i)).x);
    let bend = vnoise(anch * per_m, c, 401u + u32(i));
    let jag = vnoise(anch * (4.0 * per_m), c * 4, 411u + u32(i));
    let phase = dot(anch, k) + 0.9 * bend.x + 0.12 * jag.x;
    var g = k + (0.9 * bend.yzw + 0.48 * jag.yzw) * per_m;
    g = g - n0 * dot(g, n0);
    let gl = max(length(g), 0.5 * length(k));
    let x = (fract(phase + 0.5) - 0.5) / (gl * half_w);
    let q = (abs(x) - 1.0) / 0.7;
    let lip = max(1.0 - q * q, 0.0);
    let groove = max(1.0 - 4.0 * x * x, 0.0);
    let slope = -4.0 * q * lip / 0.7 * sign(x) + 16.0 * x * groove;
    tilt = tilt + (g / gl) * (slope * w * 0.12);
    // Deep blue in the groove, brighter fresh ice on the lips.
    alb = alb * mix(vec3<f32>(1.0), vec3<f32>(0.5, 0.68, 0.9), w * groove * groove);
    alb = alb * (1.0 + 0.08 * w * lip * lip);
  }
  let near = 1.0 - smoothstep(20.0, 400.0, px);
  alb = alb * mix(vec3<f32>(1.0), frame.crack_tint.rgb, near);
  let tl = length(tilt);
  if (tl > 0.8) {
    tilt = tilt * (0.8 / tl);
  }
  var out: Cracked;
  out.alb = alb;
  out.n = normalize(n0 - tilt);
  return out;
}

fn main_lit(i: VsOut) -> vec4<f32> {
  if (pbr.b.w > 0.5) {
    return main_pbr(i);
  }
  var n = normalize(i.nrm) * g_side;
  var albedo = textureSample(base_tex, base_smp, i.uv) * draw.base_color;
  if (frame.cracks.w > 0.0) {
    let c = cracked(i.rel, n, albedo.rgb);
    n = c.n;
    albedo = vec4<f32>(c.alb, albedo.a);
  }
  let ndl = max(dot(n, -frame.light_dir.xyz), 0.0);
  var direct = frame.light_color.xyz * ndl;
  if (shadow.params.x > 0.5 && ndl > 0.0) {
    direct = direct * sun_scale(sun_visibility(i.rel, n, ndl));
  }
  let cs = cloud_shadow_at(i.rel);
  direct = direct * cs;
  var extra = vec3<f32>(0.0);
  if (lights.count.x > 0u) {
    extra = extra_lights(i.rel, n, -normalize(i.rel));
  } else if (ext.mode.x != 0u) {
    extra = pool_lights(i.rel, n, -normalize(i.rel));
  }
  var color = vec4<f32>(albedo.rgb * (ambient_at(i.rel, n) * cloud_shadow_ambient(cs) + direct + extra), albedo.a);
  if (shadow.params.x > 0.5 && shadow.bias.z > 0.5) {
    color = vec4<f32>(color.rgb * shadow_tint(dot(i.rel, shadow.cam_fwd.xyz)), color.a);
  }
  if (frame.ambient.w > 0.0 && ndl > 0.0) {
    // Blinn-Phong highlight (ice worlds): `ambient.w` is the specular strength, `i.rel` the
    // camera-relative position, so the view vector is its negation.
    let v = -normalize(i.rel);
    let h = normalize(v - frame.light_dir.xyz);
    color = vec4<f32>(color.rgb + frame.light_color.xyz * (frame.ambient.w * pow(max(dot(n, h), 0.0), 400.0)), color.a);
  }
  if (frame.fog.w > 0.0) {
    let d2 = dot(i.rel, i.rel);
    let k = frame.fog.w * frame.fog.w;
    let f = (d2 * k) / (1.0 + d2 * k);
    color = vec4<f32>(mix(color.rgb, frame.fog.rgb, f), color.a);
  }
  return color;
}
@fragment fn fs_main(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
  g_side = select(-1.0, 1.0, front);
  return main_lit(i);
}

// HDR scene pass (plan 15-03): a second colour target carries the shading normal (xyz) and a
// material id (w): 0 = already lit (the composite passes it through), 1 = land and 2 = water,
// both unlit albedo in the first target that the atmosphere composite lights. `frame.light_dir.w`
// is 1 when the composite lights surfaces (the physical atmosphere is on).
struct HdrOut { @location(0) color: vec4<f32>, @location(1) gbuf: vec4<f32> };
@fragment fn fs_main_hdr(i: VsOut, @builtin(front_facing) front: bool) -> HdrOut {
  g_side = select(-1.0, 1.0, front);
  var o: HdrOut;
  o.color = main_lit(i);
  o.gbuf = select(vec4<f32>(0.0), vec4<f32>(g_ssr_n, g_ssr_w), g_on);
  return o;
}

// Weighted blended OIT (Phase 27): the lit colour of a transparent fragment goes to the
// accumulation target as (rgb * a, a) * w and its coverage to the revealage target (multiplied
// into 1 by the blend). `engine_render::oit_weight` is the CPU twin of `w`; the view depth is the
// reciprocal of the fragment position's w.
struct OitOut { @location(0) accum: vec4<f32>, @location(1) reveal: f32 };
@fragment fn fs_oit(i: VsOut, @builtin(front_facing) front: bool) -> OitOut {
  g_side = select(-1.0, 1.0, front);
  let c = main_lit(i);
  let zn = (1.0 / i.clip.w) * 0.005;
  let z2 = zn * zn;
  let w = c.a * clamp(0.03 / (1.0e-5 + z2 * z2), 1.0e-2, 3.0e3);
  var o: OitOut;
  o.accum = vec4<f32>(c.rgb * c.a, c.a) * w;
  o.reveal = c.a;
  return o;
}

// Colour layout (plans 14-03 and 14-05): colour A (alpha = selector) and colour B per vertex
// instead of a texture lookup, each with a geomorph target that the draw's morph factor blends
// toward exactly like the positions (so a level change moves neither the surface nor its colour
// in a step). The sRGB bytes are decoded to linear light per vertex and interpolated in linear
// light; the selector is interpolated and thresholded per fragment, so two surfaces that meet at
// a vertex (land and water at a coast) keep their own colour. The uv attributes and the texture
// binding are not used by this entry pair.
//
// Fragment detail (plan 14-05) lives below the resolution of the vertex colour. It is generated
// analytically from a world-fixed coordinate (the draw's origin modulo 2^17 m, carried per
// vertex, plus the local position), so it does not swim and needs no texture asset:
//  - eight octaves of periodic gradient-capable value noise, wavelengths 2 km down to 3 m, each
//    weighted by how many pixels its wavelength spans (fully on above six pixels, off below one
//    and a half), so scales cross-fade with distance and nothing pops or aliases;
//  - the albedo is multiplied by 1 + k n with zero-mean n (the mean colour is the vertex colour),
//    k depending on a cover class read from the colour itself (snow, sand, vegetation, rock) and
//    on the relief character carried per vertex; a hue term shifts red against blue by a small,
//    zero-mean amount;
//  - slope-dependent rock exposure replaces snow (and some vegetation) on steep ground;
//  - sand gets wind ripples (a noise-warped sinusoid);
//  - the same noise's analytic gradient perturbs the normal (bump), so the surface catches light
//    below the mesh resolution;
//  - a soft knee keeps lit snow from clipping to flat white.
// Plan 14-05b makes the detail a function of distance and terrain class: the whole fragment
// detail fades with the metres one pixel covers (full below 2.5 m, gone at 45 m, so from a few
// hundred kilometres the real relief shading of the mesh and the colour of the base map show
// instead of a texture), its amplitude follows the relief character carried per vertex (flat
// basins stay smooth, rugged ground gets contrast and ridged crests), the lattice is sampled at
// positions displaced by a smooth warp field (no visible grid), and the weight of each octave
// drifts across the landscape with `aux.w`, a smooth non-repeating field computed per vertex, so
// the 131 km period of the lattice never shows as a repetition.
// The word `aux.z` (detail strength) is 0 for meshes without detail, which skips all of it.
struct VsColorIn { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) mpos: vec3<f32>, @location(4) muv: vec2<f32>, @location(5) ca: vec4<f32>, @location(6) cb: vec4<f32>, @location(7) base: vec3<f32>, @location(8) mca: vec4<f32>, @location(9) mcb: vec4<f32>, @location(10) aux: vec4<f32>, @location(11) mnrm: vec4<f32>, @location(12) msurf: vec4<f32> };
struct VsColorOut { @builtin(position) clip: vec4<f32>, @location(0) nrm: vec3<f32>, @location(1) rel: vec3<f32>, @location(2) a: vec3<f32>, @location(3) b: vec3<f32>, @location(4) sel: f32, @location(5) anch: vec3<f32>, @location(6) aux: vec4<f32> };
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
  let lo = c / 12.92;
  let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
  return select(hi, lo, c <= vec3<f32>(0.04045));
}
@vertex fn vs_morph_color(i: VsColorIn) -> VsColorOut {
  var o: VsColorOut;
  let t = draw.params.x;
  let p = mix(i.pos, i.mpos, t);
  o.clip = draw.mvp * vec4<f32>(p, 1.0);
  let tn = select(i.nrm, i.mnrm.xyz, dot(i.mnrm.xyz, i.mnrm.xyz) > 0.25);
  o.nrm = draw.normal * mix(i.nrm, tn, t);
  o.rel = (draw.model * vec4<f32>(p, 1.0)).xyz;
  o.a = srgb_to_linear(mix(i.ca.rgb, i.mca.rgb, t));
  o.b = srgb_to_linear(mix(i.cb.rgb, i.mcb.rgb, t));
  // Shoreline field in [0, 1], 0.5 at the shore, water above (quick task 16): a 16-bit signed
  // height above the local water level scaled to a quarter of the vertex spacing, high byte in
  // colour A's alpha and low byte in colour B's alpha, geomorphed like the colours. Old
  // meshes carry 0 or 1 with a zero low byte, which reads as the former binary mask.
  o.sel = mix(i.ca.a + i.cb.a * (1.0 / 255.0), i.mca.a + i.mcb.a * (1.0 / 255.0), t);
  o.anch = i.base + p;
  let ts = select(i.aux.xy, i.msurf.xy, i.msurf.w > 0.5);
  o.aux = vec4<f32>(mix(i.aux.xy, ts, t), i.aux.zw);
  return o;
}

const PERIOD: f32 = 131072.0;
fn pcg(v: u32) -> u32 {
  let s = v * 747796405u + 2891336453u;
  let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
  return (w >> 22u) ^ w;
}
fn lattice(p: vec3<i32>, n: i32, salt: u32) -> f32 {
  let q = ((p % vec3<i32>(n)) + vec3<i32>(n)) % vec3<i32>(n);
  let h = pcg(u32(q.x) + pcg(u32(q.y) + pcg(u32(q.z) + salt)));
  return f32(h >> 8u) * (1.0 / 16777216.0);
}
// Value noise in [0, 1] on a lattice that repeats every `n` cells (n cells span PERIOD metres),
// returned with its analytic gradient per lattice cell: (value, d/dx, d/dy, d/dz).
fn vnoise(x: vec3<f32>, n: i32, salt: u32) -> vec4<f32> {
  let ip = floor(x);
  let f = x - ip;
  let i0 = vec3<i32>(ip);
  let a = lattice(i0, n, salt);
  let b = lattice(i0 + vec3<i32>(1, 0, 0), n, salt);
  let c = lattice(i0 + vec3<i32>(0, 1, 0), n, salt);
  let d = lattice(i0 + vec3<i32>(1, 1, 0), n, salt);
  let e = lattice(i0 + vec3<i32>(0, 0, 1), n, salt);
  let g = lattice(i0 + vec3<i32>(1, 0, 1), n, salt);
  let h = lattice(i0 + vec3<i32>(0, 1, 1), n, salt);
  let k = lattice(i0 + vec3<i32>(1, 1, 1), n, salt);
  let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  let du = 30.0 * f * f * (f - vec3<f32>(1.0)) * (f - vec3<f32>(1.0));
  let k1 = b - a;
  let k2 = c - a;
  let k3 = e - a;
  let k4 = a - b - c + d;
  let k5 = a - c - e + h;
  let k6 = a - b - e + g;
  let k7 = -a + b + c - d + e - g - h + k;
  let v = a + k1 * u.x + k2 * u.y + k3 * u.z + k4 * u.x * u.y + k5 * u.y * u.z + k6 * u.z * u.x + k7 * u.x * u.y * u.z;
  let gr = du * vec3<f32>(
    k1 + k4 * u.y + k6 * u.z + k7 * u.y * u.z,
    k2 + k4 * u.x + k5 * u.z + k7 * u.z * u.x,
    k3 + k5 * u.y + k6 * u.x + k7 * u.x * u.y);
  return vec4<f32>(v, gr);
}
fn octave_cells(k: i32) -> i32 {
  var t = array<i32, 8>(64, 160, 400, 1000, 2500, 6250, 15625, 39062);
  return t[k];
}
fn octave_gain(k: i32) -> f32 {
  var t = array<f32, 8>(1.0, 0.85, 0.7, 0.6, 0.5, 0.42, 0.35, 0.3);
  return t[k];
}

// Wave normal of the sea (plan 15-03): four octaves of the same periodic value noise, 4 to 256
// m, each faded by how many pixels its wavelength spans like the land detail, so distant water
// is the smooth mesh normal (the unresolved slope variance is the Cox-Munk glint width in the
// composite) and near water shows resolved waves. Unrolled (software adapters).
// Fixed rotation (axis (1, 2, 3), 0.9 rad): each octave's lattice is turned by another power of it,
// so the cell grids of the octaves do not line up and no octave's axes show as a regular grid of
// glints or as blocky patches (the value-noise gradient is zero at the lattice points).
const WAVE_ROT = mat3x3<f32>(
  vec3<f32>(0.6486378, 0.6821145, -0.3376223),
  vec3<f32>(-0.5740030, 0.7297214, 0.3715201),
  vec3<f32>(0.4997894, -0.0471858, 0.8648607));
fn wave_octave(anch: vec3<f32>, cells: i32, salt: u32, px: f32, rot: mat3x3<f32>) -> vec3<f32> {
  let wave = PERIOD / f32(cells);
  let w = smoothstep(1.5 * px, 6.0 * px, wave);
  if (w <= 0.002) {
    return vec3<f32>(0.0);
  }
  let r = vnoise((rot * anch) * (f32(cells) / PERIOD), cells, salt);
  return (r.yzw * rot) * (w * 0.075);
}
fn wave_normal(anch: vec3<f32>, n: vec3<f32>, px: f32) -> vec3<f32> {
  let r1 = WAVE_ROT;
  let r2 = WAVE_ROT * r1;
  let r3 = WAVE_ROT * r2;
  var g = wave_octave(anch, 32768, 101u, px, WAVE_ROT);
  g = g + wave_octave(anch, 8192, 103u, px, r1 * r1);
  g = g + wave_octave(anch, 2048, 107u, px, r3);
  g = g + wave_octave(anch, 512, 109u, px, r2 * r2);
  var tg = g - n * dot(g, n);
  let tl = length(tg);
  if (tl > 0.7) {
    tg = tg * (0.7 / tl);
  }
  return normalize(n - tg);
}

struct ColorCore { lit: vec4<f32>, alb: vec3<f32>, n: vec3<f32>, water: f32 };
fn color_core(i: VsColorOut) -> ColorCore {
  // Derivatives first: they need uniform control flow.
  let px = max(length(dpdx(i.rel)), length(dpdy(i.rel)));
  // Shoreline: the field is interpolated across the triangle and thresholded here, so the shore
  // is the iso-line of the field (smooth through each triangle, one pixel wide whatever the
  // scale) and not the lattice of the vertices. `cov` is the water coverage of the pixel.
  let fw = fwidth(i.sel);
  // The class grid of the water field is ~460 m: break its square steps with a world-fixed wiggle
  // of the iso-line (+-150 m, 128 m and 32 m noise), converted to field units by the local
  // gradient; it fades with the pixel size once a pixel is wider than the wiggle.
  let wig_k = (1.0 - smoothstep(30.0, 150.0, px)) * fw / max(px, 1.0e-3);
  let wn = vnoise(i.anch * (1024.0 / PERIOD), 1024, 301u).x - 0.5 + 0.5 * (vnoise(i.anch * (4096.0 / PERIOD), 4096, 307u).x - 0.5);
  let sel = i.sel + wn * 200.0 * wig_k;
  let cov = clamp(0.5 + (sel - 0.5) / max(fw, 1.0e-6), 0.0, 1.0);
  let n0 = normalize(i.nrm);
  var n = n0;
  var alb = i.a * draw.base_color.rgb;
  let alb_w = i.b * draw.base_color.rgb;
  // Distance fade (plan 14-05b): strong within a few kilometres, nothing beyond tens.
  let dfade = 1.0 - smoothstep(2.5, 45.0, px);
  let strength = i.aux.z * dfade;
  let drift = i.aux.w;
  if (strength > 0.0 && cov < 0.999) {
    let rough = i.aux.x;
    let slope = i.aux.y;
    let lum = dot(alb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let mx = max(alb.r, max(alb.g, alb.b));
    let mn = min(alb.r, min(alb.g, alb.b));
    let sat = (mx - mn) / max(mx, 0.0001);
    let snow = smoothstep(0.35, 0.65, lum) * (1.0 - smoothstep(0.08, 0.25, sat));
    let sand = smoothstep(0.08, 0.25, (alb.r - alb.b) / (mx + 0.01)) * smoothstep(0.15, 0.4, lum) * (1.0 - snow);
    let veg = smoothstep(0.0, 0.12, (alb.g - alb.r) / (mx + 0.01)) * (1.0 - snow) * (1.0 - sand);
    let rock = clamp(1.0 - snow - sand - veg, 0.0, 1.0);
    var nl = 0.0;
    var nh = 0.0;
    var nlo = 0.0;
    var grad = vec3<f32>(0.0);
    // Smooth warp field (a 3 km noise, periodic like the lattice): every octave samples the
    // lattice at a position displaced by a share of its own wavelength.
    let wv = vnoise(i.anch * (40.0 / PERIOD), 40, 97u);
    let warp = wv.yzw - vec3<f32>(0.0);
    let ridgy = smoothstep(0.35, 0.8, rough) * rock;
    for (var k = 0; k < 8; k = k + 1) {
      let cells = octave_cells(k);
      let wave = PERIOD / f32(cells);
      let w = smoothstep(1.5 * px, 6.0 * px, wave);
      if (w <= 0.002) {
        continue;
      }
      let pw = i.anch + warp * (0.9 * wave);
      let r = vnoise(pw * (f32(cells) / PERIOD), cells, u32(k) * 2u + 1u);
      // Fine octaves matter most on vegetation (canopy) and rock (grain): tilt the gains.
      let fine = f32(k) / 7.0;
      // The weight of each octave drifts smoothly across the landscape: no single dominant
      // scale, and the pattern differs from place to place.
      let dw = 0.7 + 0.45 * sin(6.2831853 * (drift * 2.3 + f32(k) * 0.37));
      let wa = w * octave_gain(k) * dw * (1.0 + 1.6 * veg * fine + 0.8 * rock * fine);
      // Ridged crests on rugged rock (an erosion-like look), plain value noise elsewhere.
      let a = 2.0 * r.x - 1.0;
      let rid = (0.303 - abs(a)) * 1.43;
      let sv = mix(a, rid, ridgy);
      nl = nl + wa * sv;
      grad = grad + wa * 2.0 * r.yzw;
      if (k == 3) {
        nh = 2.0 * r.x - 1.0;
      }
      if (k == 1) {
        nlo = 2.0 * r.x - 1.0;
      }
    }
    nl = nl / 1.2;
    // Sand ripples: a noise-warped sinusoid, three metre wavelength, across a fixed wind axis.
    let wind = vec3<f32>(0.8, 0.0, 0.6);
    let rw = smoothstep(1.5 * px, 6.0 * px, 3.2);
    let phase = dot(i.anch, wind) / 3.2 + 1.5 * nl;
    let ripple = sin(6.2831853 * phase);
    // Dunes on sand (plan 15-05): two crest systems, each a sinusoid of an integer combination of
    // the lattice axes (so the pattern is periodic with the lattice, no seam where the draw
    // origin wraps), warped by two noises into sinuous crests, with a slip-face asymmetry. The
    // crest direction is the tangential part of the constant wave vector: it follows the
    // ground, and where that vector is parallel to the normal (a pole of the pattern) the
    // amplitude fades out instead of making concentric rings. Amplitude follows the sand cover
    // and a patchy dune-field mask, fades with distance, and the normal tilt is gentle (no
    // contour-line look at grazing light).
    let dwave = PERIOD / 502.0;
    let dfar = 1.0 - smoothstep(3.0, 14.0, px);
    let dw = smoothstep(1.5 * px, 6.0 * px, dwave) * sand * strength * dfar;
    let k1 = vec3<f32>(300.0, -200.0, 350.0);
    let k2 = vec3<f32>(-250.0, 330.0, 280.0);
    let t1 = k1 - n0 * dot(k1, n0);
    let t2 = k2 - n0 * dot(k2, n0);
    let f1 = smoothstep(0.25, 0.6, length(t1) / length(k1));
    let f2 = smoothstep(0.25, 0.6, length(t2) / length(k2));
    let field = smoothstep(-0.5, 0.3, nlo);
    let warp1 = 1.2 * nlo + 3.0 * (wv.x - 0.5);
    let warp2 = 1.0 * nh + 2.4 * (wv.x - 0.5);
    let dph1 = dot(i.anch, k1) / PERIOD + warp1;
    let dph2 = dot(i.anch, k2) / PERIOD + warp2;
    let s1 = sin(6.2831853 * dph1 + 0.7 * sin(6.2831853 * dph1));
    let s2 = sin(6.2831853 * dph2);
    let w1 = 0.75 * f1;
    let w2 = 0.35 * f2;
    let dune = (w1 * s1 + w2 * s2) / max(w1 + w2, 0.35);
    let dgrad = (normalize(t1 + vec3<f32>(1.0e-4)) * (w1 * cos(6.2831853 * dph1)) + normalize(t2 + vec3<f32>(1.0e-4)) * (w2 * cos(6.2831853 * dph2))) * (0.05 * dw * field);
    // Albedo: multiplicative zero-mean variation, amplitude by cover class and relief.
    // Flat ground (basins, plains) stays smooth, rugged ground gets the contrast.
    let amp = strength * (0.18 * snow + 0.18 * sand + 0.38 * veg + 0.38 * rock) * (0.3 + 1.0 * rough);
    alb = alb * clamp(1.0 + amp * nl + 0.07 * sand * strength * rw * ripple + 0.08 * dw * field * dune, 0.45, 1.6);
    let hue = strength * (0.04 + 0.10 * rock + 0.05 * veg) * nh;
    alb = alb * vec3<f32>(1.0 + hue, 1.0, 1.0 - hue);
    // Steep ground sheds snow and thins vegetation: bare rock shows through.
    let rock_col = vec3<f32>(0.34, 0.31, 0.28) * (0.6 + 0.8 * (0.5 + 0.5 * nl)) * vec3<f32>(1.0 + 0.12 * nh, 1.0, 1.0 - 0.12 * nh);
    let steep = smoothstep(0.62, 0.92, slope + 0.12 * nl) * strength;
    alb = mix(alb, rock_col, steep * (0.55 * snow + 0.3 * veg));
    // Bump: the noise gradient tilts the normal; rock is rougher than snow or sand.
    let bump = strength * (0.9 * rock + 0.3 * veg + 0.14 * sand + 0.32 * snow) * (0.3 + 1.1 * rough);
    let rip = vec3<f32>(0.8, 0.0, 0.6) * (0.12 * rw * sand * strength * cos(6.2831853 * phase));
    let g = (grad + rip) * bump * 0.5;
    let gd = g + dgrad;
    var tg = gd - n * dot(gd, n);
    let tl = length(tg);
    if (tl > 0.9) {
      tg = tg * (0.9 / tl);
    }
    n = normalize(n - tg);
  }
  var water = 0.0;
  // Wet ground along the shore on the land side (a band of a few pixels) and a thin pale line
  // of shallow water on the sea side; both fade out with the distance, and neither reaches more
  // than 0.02 of the field from the shore (a jump of the field elsewhere, between meshes of
  // different levels, must not draw a line).
  let near = 1.0 - smoothstep(30.0, 400.0, px);
  // Shore distance in metres (horizontal, positive on the water side): the field gradient per
  // pixel against the metres a pixel covers. Bands are in metres with a share of the pixel
  // footprint so they stay visible from orbit; they fade out with the pixel size beyond 4 km.
  let dm = clamp((sel - 0.5) * px / max(fw, 1.0e-6), -3000.0, 3000.0);
  // `ok` fades the bands where the field is not a shore distance (far from the iso-line); `shore`
  // also fades them beyond 4 km per pixel (orbit views keep the plain colour).
  let ok = 1.0 - smoothstep(0.12, 0.3, abs(sel - 0.5));
  let shore = (1.0 - smoothstep(20.0, 80.0, px)) * ok;
  // The shore tone: wet sand mixed from the land colour, the common ground of both sides.
  let flat_k = 1.0 - smoothstep(0.25, 0.7, i.aux.y);
  // Derived from the local land colour: paler and desaturated, never a fixed hue.
  let alb_l = dot(alb, vec3<f32>(0.2126, 0.7152, 0.0722));
  let shore_c = min(mix(alb, vec3<f32>(alb_l), 0.45) * 1.35 + vec3<f32>(0.03), vec3<f32>(0.8));
  if (sel < 0.5) {
    let d = -dm;
    let wl = 10.0 * (1.0 - smoothstep(2.0, 8.0, px)) + 2.0 * px;
    let beach = (1.0 - smoothstep(0.0, wl * (0.4 + 0.6 * flat_k), d)) * shore * (0.35 + 0.65 * flat_k);
    alb = mix(alb, shore_c, 0.6 * beach);
    let wet = 1.0 - smoothstep(0.0, 3.0 + 1.5 * px, d);
    alb = alb * (1.0 - 0.25 * wet * shore);
  }
  // Colour coverage: blurred over a few pixels so the land to water change is a gradient (the
  // mask `cov`, one pixel wide, still drives the normal and the material id).
  let wb = 3.0 + 1.5 * px;
  let covc = mix(cov, smoothstep(-wb, wb, dm), shore);
  if (covc > 0.0) {
    // Broken surf: world-fixed noise at 256 m and 64 m (faded by the pixel footprint) plus a 16 m
    // one up close, thresholded into patches; wider on gentle slopes.
    var fn_ = 0.0;
    var fwgt = 0.0;
    let fo1 = smoothstep(1.5 * px, 6.0 * px, 256.0);
    fn_ = fn_ + fo1 * vnoise(i.anch * (512.0 / PERIOD), 512, 211u).x;
    fwgt = fwgt + fo1;
    let fo2 = smoothstep(1.5 * px, 6.0 * px, 64.0);
    fn_ = fn_ + fo2 * 0.7 * vnoise(i.anch * (2048.0 / PERIOD), 2048, 223u).x;
    fwgt = fwgt + fo2 * 0.7;
    let fo3 = smoothstep(1.5 * px, 6.0 * px, 16.0);
    fn_ = fn_ + fo3 * 0.5 * vnoise(i.anch * (8192.0 / PERIOD), 8192, 227u).x;
    fwgt = fwgt + fo3 * 0.5;
    let brk = smoothstep(0.38, 0.62, fn_ / max(fwgt, 0.01));
    let wf = (4.0 + 4.0 * px) * (0.7 + 0.8 * flat_k) * (0.6 + 0.8 * brk);
    var foam = 0.0;
    if (dm > -0.5 * wf) {
      foam = (1.0 - smoothstep(0.0, wf, dm + 0.5 * wf)) * (0.25 + 0.75 * brk) * ok;
    }
    // Shallow ramp: turbid shore water to the clear shelf colour over tens of metres to a few
    // pixels, so the water does not start as a flat bright colour at the edge.
    let ramp = smoothstep(0.0, 40.0 * (1.0 - smoothstep(2.0, 8.0, px)) + 2.5 * px, dm);
    let turb = mix(alb_w, vec3<f32>(0.10, 0.32, 0.36) + 0.5 * alb_w, 0.5);
    let wc0 = mix(mix(alb_w, turb, shore), alb_w, ramp);
    let wcol = mix(wc0, vec3<f32>(0.8), 0.75 * foam * mix(0.5, 1.0, near));
    var nw = n0;
    if (frame.light_dir.w > 0.5) {
      nw = wave_normal(i.anch, n0, px);
    }
    alb = mix(alb, wcol, covc);
    n = normalize(mix(n, nw, cov));
    water = select(0.0, 1.0, cov >= 0.5);
  }
  let ndl = max(dot(n, -frame.light_dir.xyz), 0.0);
  var direct = frame.light_color.xyz * ndl;
  if (shadow.params.x > 0.5 && ndl > 0.0 && frame.light_dir.w < 0.5) {
    let ng = n0;
    direct = direct * sun_scale(sun_visibility(i.rel, ng, max(dot(ng, -frame.light_dir.xyz), 0.0)));
  }
  var extra = vec3<f32>(0.0);
  if (lights.count.x > 0u) {
    extra = extra_lights(i.rel, n, -normalize(i.rel));
  } else if (ext.mode.x != 0u) {
    extra = pool_lights(i.rel, n, -normalize(i.rel));
  }
  var lit = alb * (ambient_at(i.rel, n) + direct + extra);
  if (shadow.params.x > 0.5 && shadow.bias.z > 0.5 && frame.light_dir.w < 0.5) {
    lit = lit * shadow_tint(dot(i.rel, shadow.cam_fwd.xyz));
  }
  if (i.aux.z > 0.0) {
    // Soft knee: linear below 0.6, then an exponential approach to 1, so lit snow keeps its
    // shading instead of clipping to flat white.
    let over = max(lit - vec3<f32>(0.6), vec3<f32>(0.0));
    lit = min(lit, vec3<f32>(0.6)) + 0.4 * (vec3<f32>(1.0) - exp(-over / 0.4));
  }
  var color = vec4<f32>(lit, 1.0);
  if (frame.fog.w > 0.0) {
    let d2 = dot(i.rel, i.rel);
    let k = frame.fog.w * frame.fog.w;
    let f = (d2 * k) / (1.0 + d2 * k);
    color = vec4<f32>(mix(color.rgb, frame.fog.rgb, f), color.a);
  }
  var c: ColorCore;
  c.lit = color;
  c.alb = alb;
  c.n = n;
  c.water = water;
  return c;
}
@fragment fn fs_color(i: VsColorOut) -> @location(0) vec4<f32> {
  return color_core(i).lit;
}
@fragment fn fs_color_hdr(i: VsColorOut) -> HdrOut {
  let c = color_core(i);
  var o: HdrOut;
  if (frame.light_dir.w > 0.5) {
    // Deferred: the sky pass lights the albedo, so a shadow can only darken the albedo (an
    // approximation of "sun term only": 20 percent of the light is kept as sky and bounce light).
    var alb = c.alb;
    let ng = normalize(i.nrm);
    let gdl = max(dot(ng, -frame.light_dir.xyz), 0.0);
    if (shadow.params.x > 0.5 && gdl > 0.0) {
      alb = alb * mix(1.0 - 0.8 * shadow.params.w, 1.0, sun_visibility(i.rel, ng, gdl));
    }
    o.color = vec4<f32>(alb, 1.0);
    // Material id and relief character: 1 land, 2 water, plus 0.45 times the vertex roughness.
    o.gbuf = vec4<f32>(c.n, 1.0 + c.water + 0.45 * i.aux.x);
  } else {
    o.color = c.lit;
    o.gbuf = vec4<f32>(0.0);
  }
  return o;
}
