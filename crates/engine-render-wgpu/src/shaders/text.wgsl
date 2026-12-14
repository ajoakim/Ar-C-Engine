// Text pass (ADR-0096): bitmap glyph quads over the finished target. A quad is an integer-aligned
// rectangle of framebuffer pixels; the fragment reads the glyph coverage texel under its centre
// with textureLoad and discards where it is 0, so a pixel is the quad colour or untouched, with
// no filtering and no blending (the CPU reference is `engine_render::rasterize_rgba8`).

struct Globals {
    size: vec2<f32>,
    pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
}

@vertex
fn vs_text(
    @location(0) p: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(p.x / g.size.x * 2.0 - 1.0, 1.0 - p.y / g.size.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    o.col = col;
    return o;
}

@fragment
fn fs_text(in: VOut) -> @location(0) vec4<f32> {
    let t = vec2<i32>(floor(in.uv));
    if textureLoad(atlas, t, 0).r < 0.5 {
        discard;
    }
    return in.col;
}
