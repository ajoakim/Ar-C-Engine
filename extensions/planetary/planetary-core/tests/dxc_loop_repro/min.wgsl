// Minimal repro: DXC 1.8.2505 (the dxcompiler.dll of an Obsidian install) dies with
// STATUS_ILLEGAL_INSTRUCTION while wgpu 30.0.2 creates this render pipeline on DX12. The fault is
// a `ud2` after a call (an internal assertion or unreachable) inside dxcompiler.dll at RVA
// 0x144f8c0. Any loop in a vertex or fragment shader triggers it; the same pipeline without the
// loop, the same shader under FXC, and loops in compute shaders are fine. Found by reducing the
// `lit_color_morph` pipeline (lit_textured.wgsl, `color_core`) with a line-level delta debugger.
// Not tried with an official DXC build (see harness.rs.txt to do so).
@vertex fn vs_min(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(vi) * 0.5 - 0.5, 0.0, 0.5, 1.0);
}
@fragment fn fs_min(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    var acc = 0.0;
    for (var k = 0; k < 8; k = k + 1) { acc = acc + f32(k); }
    return vec4<f32>(acc, 0.0, 0.0, 1.0);
}
