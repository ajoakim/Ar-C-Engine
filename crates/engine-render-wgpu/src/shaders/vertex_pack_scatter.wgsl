// Writes the rgb bytes of a kept packed-RGBA8 tile into a Unorm8x4 vertex attribute (Phase 33,
// ADR-0048). CPU twin: engine_render::pack_scatter_cpu. Integer arithmetic only.
// params: cells, tile, src_offset, dst_stride, dst_offset (words).
@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let cells = params[0];
    let n1 = cells + 1u;
    let v = gid.x;
    if (v >= n1 * n1) {
        return;
    }
    let tile = params[1];
    let i = v % n1;
    let j = v / n1;
    let tx = (2u * i * (tile - 1u) + cells) / (2u * cells);
    let ty = (2u * j * (tile - 1u) + cells) / (2u * cells);
    let s = src[params[2] + ty * tile + tx];
    let d = params[4] + v * params[3];
    dst[d] = (dst[d] & 0xFF000000u) | (s & 0x00FFFFFFu);
}
