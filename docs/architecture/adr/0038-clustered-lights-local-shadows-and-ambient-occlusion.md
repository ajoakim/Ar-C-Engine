# ADR-0038: Clustered lights, local light shadows and ambient occlusion

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: CLUS-01..CLUS-04, AO-01..AO-03 / Phase 26
- Related: ADR-0035 (compute framework), ADR-0037 (lights and shadows), ADR-0034 (render graph)

## Context

Phase 25 lights the scene with at most 16 lights looped in the fragment shader and shadows only the sun. The conventional scene needs hundreds of small lights, shadows from a few local lights, and believable ambient in creases. `engine-render` stays free of GPU types and of planet knowledge.

## Decision

1. **Hand-off.** One new defaulted, one-shot backend method, `RenderBackend::set_lighting(&LightingFrame)`; `NullBackend` records it. `LightingFrame` holds `cluster`, `local_shadows`, `ao`, `probes`, each `Option`; `None` everywhere is today's frame (every golden is bit-identical, tested).
2. **Light pool and modes.** Past 16 lights, or with clustering or local shadows on, the lights go to a storage pool (directional first, 1024 at most, `MAX_POOL_LIGHTS`). The lit shader has three modes in `ext.mode.x`: 0 the old uniform loop, 1 loop over the pool (the CLUS-03 fallback), 2 per-cluster lists.
3. **Clusters (CLUS-01/02).** A 16 x 9 x 24 view grid with exponential depth slices (the last slice is open-ended). The `cluster-cull` compute pass (Phase 23 `Kernel`, timed as its own pass) tests every pool light's bounding sphere against every cell and writes per-cell lists of at most 128 lights (`MAX_PER_CLUSTER`; the GPU count is unclamped so overflow is detectable, readers clamp). `engine_render::assign_lights` is the CPU twin; parity: the GPU list contains every light the CPU lists at a 1 percent smaller radius and nothing it lists at a 1 percent larger one (3456 of 3456 cells at 1000 lights on hardware and on WARP). Measured on the Arc B580 at 960 x 540 with 1000 lights: `cluster-cull` 0.33 ms, `scene` 0.17 ms; clustered, loop and the CPU twin agree (worst 2.3 of 255 against the twin, 0 against the loop).
4. **Fallback (CLUS-03).** Without compute (or `ARC_GPU_CAPS=none`, or `disable_cluster_compute`) the frame uses mode 1: same picture (difference 0 of 255 on hardware and WARP), slower.
5. **Local shadows (CLUS-04).** A depth array atlas whose layers are tiles: a spot light takes one tile, a point light six cube faces; at most 24 tiles and 4 shadowed lights, chosen by importance (intensity over distance squared, `build_local_shadow_frame`). The `local-shadows` graph pass draws every caster into each tile. The shader reads four unrolled slots with unconditional `textureSampleCompareLevel` taps (select chains, no dynamic vec4 indexing, no loops around compares: WARP's shader compiler crashed on those in Phase 25). The linear depth bias is converted to NDC.
6. **Ambient occlusion (AO-01..03).** Ground-truth AO as four graph passes after the contact shadows: `ao-depth` (reverse-Z depth to view distance), `ao` (GTAO: 4 slices x 6 steps per side, a 4 x 4 Bayer rotation), `ao-denoise` (a depth-aware box of radius 0..3, 49 taps written out by the host because WARP rejects the nested loop around the loads), `ao-apply` (a multiply blend onto the lit colour, in the HDR scene target or the backbuffer). `engine_render::{gtao_pixel, bilateral_pixel}` are the CPU reference; the GPU passes run on a synthetic distance image through `WgpuBackend::run_ao` and agree with the reference (mean 0.00000, p99 0.0000 on hardware and WARP). Settings: radius, intensity, denoise radius, depth sigma.

## Consequences and limits

- AO multiplies the finished lit colour (direct light included) instead of only the ambient term, and sees only what the depth buffer holds (no off-screen casters). The roadmap wording "consumed by the lit pass" is therefore met by a composite after the lit passes: the engine has no depth pre-pass, and adding one would cost a second geometry pass for every scene. Instanced draws are in the depth buffer and are occluded and occlude like other draws.
- Clusters cap at 128 lights per cell; more are dropped from that cell (nearest-first is not guaranteed). Spot lights are bounded by a sphere, not the cone. At most 4 local lights cast shadows.
- Flags: `basic_scene --lights <n> --cluster --local-shadows --ao --probes`; tests write PNGs to `ARC_LIGHT_PNG_DIR`. GPU tests skip on software and paravirtual adapters; the WARP-safe parity tests run everywhere.
- A pre-existing WARP failure was found while testing: creating the colour-morph (`PosNormalUvMorphColor`) lit pipeline crashes WARP's compiler (STATUS_ILLEGAL_INSTRUCTION), also at the commit before this phase. Tests that go through `Runtime` therefore skip on software adapters.
