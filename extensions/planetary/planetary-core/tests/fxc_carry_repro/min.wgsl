// Minimal repro of the FXC unsigned-wrap fold (GPB-05). For x = 0xffffff35: a = 0xffffff36 and
// a + 0x7F4A7C15 wraps, so `lo < a` is true. FXC compiles it to a constant 0.
@group(0) @binding(0) var<storage, read> xs: array<u32>;
@group(0) @binding(1) var<storage, read_write> out: array<u32>;

@compute @workgroup_size(64)
fn carry_lt(@builtin(global_invocation_id) gid: vec3<u32>) {
    let a = xs[gid.x] + 1u;
    let lo = a + 0x7F4A7C15u;
    out[gid.x] = select(0u, 1u, lo < a);
}

@compute @workgroup_size(64)
fn carry_gt(@builtin(global_invocation_id) gid: vec3<u32>) {
    let a = xs[gid.x] + 1u;
    out[gid.x] = select(0u, 1u, a > ~0x7F4A7C15u);
}
