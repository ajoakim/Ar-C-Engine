# ADR-0080: PBR surfaces in the engine's lit path

- Status: accepted
- Date: 2026-12-13
- Requirement/Phase: LOOK-01..03 / v1.12 Phase 64
- Related: ADR-0060 (material model), ADR-0062 (the lab's PBR pass), ADR-0074 and ADR-0078 (physics demo render path), ADR-0007 and `cargo xtask check-deps` rule R4

## Context

The physics demo's window drew every surface with Lambert shading and one colour texture, while the material lab (`conventional-3d`) shades spheres with a GGX model, normal maps and scanned materials. The goal was the lab's quality for a pool table. Extension families may not depend on each other (R4), so `physics-demo` cannot call the lab. The lab is also a compute ray tracer of a sphere grid (sheets, labels, relief marching), not a scene renderer, so promoting it would carry a lot that a table does not need and still would not give planes, boxes, shadows or lights.

## Decision

Move the shading, not the lab: the engine's own lit path (`lit_textured.wgsl`) learns PBR, so every app that uses `engine-sdk` gets it, and nothing is promoted between extension families.

- `engine_render::PbrMaterialDesc` (base colour map, optional tangent-space normal map, optional occlusion-roughness-metallic map in the glTF packing, factors for roughness, metallic, clear coat, coat roughness, reflectance, normal strength and occlusion strength) goes through the new `RenderBackend::create_pbr_material` (SDK: `Resources::create_pbr_material`) and returns a `TextureId` that is used as `Material::base_color_texture`. No `DrawCommand` or `Material` field was added, so no existing draw site changed.
- The texture bind group (group 2) gained a normal map, an ORM map, a 48-byte factor uniform and an anisotropic sampler. Plain textures bind 1x1 defaults and `pbr.b.w = 0`, and take the original branch of `main_lit` unchanged (test `a_plain_texture_keeps_the_original_shading`, and every golden of the other crates).
- The PBR branch (`main_pbr`): GGX distribution, height-correlated Smith visibility, Schlick Fresnel, a second GGX lobe for the clear coat (Kelemen visibility, `F0` 0.04, the base layer is attenuated by `1 - coat * F`), diffuse with `1 - metallic`, a hemispheric environment reflection of the frame ambient with a roughness-limited Fresnel, baked occlusion. The sun, every extra light and every pool light contribute specular and coat through one private accumulator (`g_spec`, `g_coat`), so cascaded sun shadows, local shadows and clusters work unchanged. The tangent frame comes from screen-space derivatives of position and uv (no tangent attribute), +Y of the map towards decreasing `v`.
- Maps get a CPU-built mip chain (box filter; colour in linear light, normals as vectors and renormalised) and are sampled trilinearly with 8x anisotropy.
- CPU is truth: `engine_render::pbr` (`pbr_light`, `pbr_shade`, `environment`) is the reference, written with `+ - * /` and `sqrt` only. `crates/engine-render-wgpu/tests/pbr_gpu.rs` draws a quad with a sun and a point light for a rough dielectric, a glossy coated ball and a metal with normal and occlusion maps, and compares seven pixels with the reference after sRGB encoding (bound 3 of 255; measured worst 0.7 on the hardware adapter and 0.6 on WARP).

## Alternatives Considered

1. Depend on `conventional-3d` from `physics-demo`: forbidden (R4); the canary would also trip.
2. Promote the lab renderer into a shared crate: a large move of a sheet-oriented compute renderer that still lacks scene geometry, lights and shadows.
3. Extend `DrawCommand`/`Material` with the PBR fields: 45 construction sites for no gain; the material id doubling as the texture id keeps the draw packet unchanged. `Material`'s existing roughness, metallic and map fields stay unused by the lit path (they are the lab's), which is the honest cost of this choice.
4. A second pipeline for PBR: duplicates the 900-line lit shader or needs shader composition the repo does not have; a uniform branch costs nothing for the plain draws.

## Consequences

- Any scene can have glossy, normal-mapped materials with the engine's shadows and lights.
- The lab's CPU renderer and this shader are two implementations of similar maths with different conventions (the lab has IBL cubes, parallax, AO maps per sheet; the lit path has a hemispheric environment). They are not compared with each other.
- The lit path does not yet use `Material::roughness` and friends; a PBR surface needs `create_pbr_material`.

## Limits

No specular antialiasing (roughness is not widened by normal variance, so a distant normal-mapped surface can sparkle), no clear-coat normal map, no anisotropy, no sheen (felt has no velvet rim), no image-based reflections (the environment is one colour with a sky-ground ramp), lights are points (a lamp reflection is a dot, not its shape), instanced and OIT draws use the plain path unless they bind a PBR texture (the shader is shared, the instanced path was not tested with one). Textures made with `create_pbr_material` are never evicted except by `destroy_texture`.

## Evidence

`engine-render/src/pbr.rs` unit tests (Lambert limit, metal tint, lobe width, coat), `pbr_tex.rs` tests (mips, uniform layout), `tests/pbr_gpu.rs` (parity on hardware and WARP, plain texture unchanged, destroy and invalid descriptions) and the pool pictures of ADR-0081.
