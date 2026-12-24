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
