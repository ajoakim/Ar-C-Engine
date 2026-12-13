# 64-01 summary

Done (LOOK-01..03, ADR-0080).

- `engine_render::pbr` (reference `pbr_light`, `pbr_shade`, `environment`, descriptor types) and `RenderBackend::create_pbr_material` (null backend allocates a plain texture id); `Resources::create_pbr_material` in the SDK; re-exports in `engine_sdk`.
- `engine-render-wgpu`: `pbr_tex.rs` (mip chains: colour averaged in linear light, normals as vectors; 1x1 defaults; 48-byte factor uniform), the texture layout has a normal map, an ORM map, the uniform and an 8x anisotropic trilinear sampler at bindings 2 to 5 (defaults for plain textures), `create_pbr_material`, extras destroyed with the texture.
- `lit_textured.wgsl`: `main_pbr` behind `pbr.b.w`, specular and coat accumulated by `extra_lights` and `pool_light` through private variables, derivative tangent frame.
- Found by the parity test: the Schueler cotangent-frame formula gave a mirrored tangent for a top-down uv (GPU 85 vs CPU 93 on the normal-mapped case); replaced by solving `dp = T du + B dv` directly with the determinant sign. Bound 3 of 255; measured 0.55 to 0.69 on the hardware adapter and 0.5 to 0.6 on WARP (`ARC_SOFTWARE=1`).
- Regression: `cargo test -p engine-render -p engine-render-wgpu -p engine-sdk` all green (hardware-gated tests that print SKIP unchanged).
- Disk: the build directory had filled the drive (116 GB); the incremental cache was deleted and later runs use `CARGO_INCREMENTAL=0`.
