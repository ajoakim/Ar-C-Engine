// Decodes quantised tile payloads (engine_render::tile_payload, ADR-0044) into f32 samples.
// One invocation per row; workgroup y is the tile of the batch. The CPU twin is
// `decode_tile_payload`: integer decoding is exact, the final `base + q * scale` may differ by
// the fused multiply-add (two ulps, `tile_decode_tolerance`). Storage loops only: nothing here
// is a texture compare or a dynamic vector index.
struct Desc {
    word_offset: u32, // first u32 of this tile's data section in `words`
    nodes: u32,
    mode: u32, // 0 absolute u16, 1 row start + i8 steps
    out_offset: u32, // first f32 of the tile in `out`
    base: f32,
    scale: f32,
    pad0: u32,
    pad1: u32,
}

@group(0) @binding(0) var<storage, read> descs: array<Desc>;
@group(0) @binding(1) var<storage, read> words: array<u32>;
@group(0) @binding(2) var<storage, read_write> out: array<f32>;

fn byte_at(off: u32, i: u32) -> u32 {
    return (words[off + (i >> 2u)] >> ((i & 3u) * 8u)) & 0xffu;
}

fn u16_at(off: u32, idx: u32) -> u32 {
    let w = words[off + (idx >> 1u)];
    return select(w & 0xffffu, w >> 16u, (idx & 1u) == 1u);
}

@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let d = descs[wg.y];
    let row = wg.x * 64u + lid.x;
    let n = d.nodes;
    if row >= n {
        return;
    }
    let o = d.out_offset + row * n;
    if d.mode == 0u {
        for (var i = 0u; i < n; i = i + 1u) {
            out[o + i] = d.base + f32(u16_at(d.word_offset, row * n + i)) * d.scale;
        }
    } else {
        let steps = (n * 2u + 3u) / 4u * 4u; // byte offset of the step section
        var q = u16_at(d.word_offset, row);
        out[o] = d.base + f32(q) * d.scale;
        for (var i = 1u; i < n; i = i + 1u) {
            let b = byte_at(d.word_offset, steps + row * (n - 1u) + i - 1u);
            let step = (b ^ 0x80u) - 0x80u; // sign-extended i8 as wrapping u32
            q = (q + step) & 0xffffu;
            out[o + i] = d.base + f32(q) * d.scale;
        }
    }
}
