// Generic tile array sampling (Phase 31, ADR-0046): bilinear sample of an Rgba8Unorm tile array
// layer in compute, with texel centres at (i + 0.5) / size and clamping at the border. Same
// arithmetic order as `engine_render::TileArray::sample`. Results are in 0..255 units.
// An application's own kernel can paste `tile_array_sample` and `tile_array_texel` and bind its
// array at any binding; this module wraps them for tests and tools.

@group(0) @binding(0) var tiles: texture_2d_array<f32>;
@group(0) @binding(1) var<storage, read> queries: array<vec4<f32>>;   // x layer, y u, z v
@group(0) @binding(2) var<storage, read_write> results: array<vec4<f32>>;

fn tile_array_texel(layer: i32, x: i32, y: i32) -> vec4<f32> {
    let s = i32(textureDimensions(tiles).x);
    return textureLoad(tiles, vec2<i32>(clamp(x, 0, s - 1), clamp(y, 0, s - 1)), layer, 0) * 255.0;
}

fn tile_array_sample(layer: i32, u: f32, v: f32) -> vec4<f32> {
    let s = f32(textureDimensions(tiles).x);
    let fx = u * s - 0.5;
    let fy = v * s - 0.5;
    let x0f = floor(fx);
    let y0f = floor(fy);
    let tx = fx - x0f;
    let ty = fy - y0f;
    let x0 = i32(x0f);
    let y0 = i32(y0f);
    let t00 = tile_array_texel(layer, x0, y0);
    let t10 = tile_array_texel(layer, x0 + 1, y0);
    let t01 = tile_array_texel(layer, x0, y0 + 1);
    let t11 = tile_array_texel(layer, x0 + 1, y0 + 1);
    let a = t00 + (t10 - t00) * tx;
    let b = t01 + (t11 - t01) * tx;
    return a + (b - a) * ty;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= arrayLength(&queries)) {
        return;
    }
    let q = queries[i];
    results[i] = tile_array_sample(i32(q.x), q.y, q.z);
}
