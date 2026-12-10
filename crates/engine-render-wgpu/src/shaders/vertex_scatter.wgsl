// Copies a kept word stream (typed u32 so packed data is bit exact) into an interleaved vertex buffer (Phase 32, ADR-0047).
// params: count, comps, dst_stride, dst_offset, src_stride, src_offset (words).
@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= params[0]) {
        return;
    }
    let comps = params[1];
    let d = params[3] + i * params[2];
    let s = params[5] + i * params[4];
    for (var c = 0u; c < 4u; c = c + 1u) {
        if (c < comps) {
            dst[d + c] = src[s + c];
        }
    }
}
