struct Draw { mvp: mat4x4<f32> };
@group(1) @binding(0) var<uniform> draw: Draw;
struct VsIn { @location(0) pos: vec3<f32>, @location(1) color: vec3<f32> };
struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) color: vec3<f32> };
@vertex fn vs_main(i: VsIn) -> VsOut { var o: VsOut; o.clip = draw.mvp * vec4<f32>(i.pos, 1.0); o.color = i.color; return o; }
@fragment fn fs_main(i: VsOut) -> @location(0) vec4<f32> { return vec4<f32>(i.color, 1.0); }
struct HdrOut { @location(0) color: vec4<f32>, @location(1) gbuf: vec4<f32> };
@fragment fn fs_main_hdr(i: VsOut) -> HdrOut { var o: HdrOut; o.color = vec4<f32>(i.color, 1.0); o.gbuf = vec4<f32>(0.0); return o; }
