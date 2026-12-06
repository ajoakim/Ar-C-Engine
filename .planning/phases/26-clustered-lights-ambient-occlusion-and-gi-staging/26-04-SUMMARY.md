# 26-04 Summary: ambient occlusion

- `engine-render/src/ao.rs`: `AoSettings`, `AoFrame`, `gtao_pixel`, `bilateral_pixel`, `DepthImage`; `engine-render-wgpu/src/ao.rs` + `shaders/ao.wgsl`: passes `ao-depth`, `ao`, `ao-denoise`, `ao-apply`; test hook `WgpuBackend::run_ao`; SDK `SceneState::ao`.
- Evidence: GPU raw and denoised AO equal the CPU reference on a synthetic scene on hardware and on WARP (mean 0.00000, p99 0.0000); reviewed pictures `ao_off`/`ao_on` show contact darkening at the prop feet and in the crease between the props, nothing on open ground (luma ratio 1.000) and no halo at the depth edges; AO off is bit-identical to the default.
- WARP: the 7x7 denoise loop crashed the compiler; the taps are written out by the host.
- Deviation: AO multiplies the finished lit colour (composite after the contact shadows), not only the ambient term.
