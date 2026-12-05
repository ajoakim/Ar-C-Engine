// Geomorphed positions for BLAS input (ADR-0029, 16-04e): dst[i] = mix(pos, morph_pos, t), the
// vertex shader's `mix(i.pos, i.mpos, t)`. The mesh vertex buffer is read as raw words: position
// at word 0, morph_position at word 8 (byte 32) of both morph layouts.
struct P {
    count: u32,
    stride_words: u32,
    t: f32,
    pad: u32,
}
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= p.count) {
        return;
    }
    let b = i * p.stride_words;
    for (var k = 0u; k < 3u; k++) {
        let a = bitcast<f32>(src[b + k]);
        let m = bitcast<f32>(src[b + 8u + k]);
        dst[i * 3u + k] = mix(a, m, p.t);
    }
}
