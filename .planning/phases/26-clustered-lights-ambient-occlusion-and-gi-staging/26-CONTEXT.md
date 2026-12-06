# Phase 26: Clustered lights, ambient occlusion and GI staging - Context

**Gathered:** 2026-12-06
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 26, REQUIREMENTS CLUS-01..04, AO-01..03, GI-01, GI-02, Phase 23 (compute framework, ADR-0035), Phase 25 (light model and shadows, ADR-0037). No user prompts. Baselines confirmed green before any edit: `engine-render`, `engine-render-wgpu`, `engine-sdk`, `conventional-3d` suites pass (312 tests, 0 failures) with default caps and with `ARC_GPU_CAPS=none`, including the `frame_baseline` hashes, instancing parity and the Phase 25 shadow tests.

<domain>
## Phase Boundary

Many lights are affordable and ambient light is believable. Compute clustered light culling with a CPU twin and a loop fallback; a bounded set of shadowed local lights from a shadow atlas; a GTAO pass (depth-based, denoised) as graph passes; a GI stage ADR and probe-volume ambient (stage one) behind a flag. The engine core stays planet-independent, `engine-render` stays GPU-type-free, no ECS. Everything is off by default or additive: with no extra lights, no flags and no probe volume, every existing golden is bit-identical.
</domain>

<decisions>
## Implementation Decisions

- **One new backend hand-off**: `RenderBackend::set_lighting(&LightingFrame)` (defaulted no-op, `NullBackend` records), one-shot like `set_lights`/`set_shadows`. `LightingFrame` (engine-render) carries `cluster: Option<ClusterFrame>`, `local_shadows: Option<LocalShadowFrame>`, `ao: Option<AoFrame>`, `probes: Option<ProbeVolume>`. `None` everywhere = today's frame exactly.
- **Light pool**: `extract_lights` limit rises from 16 to `MAX_POOL_LIGHTS` = 1024 (`SceneState::lights`). Up to 16 lights with clustering off take the old uniform path unchanged (bit-identical). More than 16, or clustering on, use a storage-buffer pool (frame bind group binding 5); the shader mode is `ext.mode.x` (0 uniform loop, 1 pool loop = the CLUS-03 fallback, 2 clustered). Directional extras are stable-partitioned to the front of the pool and always looped; clustering indexes point and spot lights only.
- **Clusters**: screen tiles x exponential depth slices, default 16 x 9 x 24 (max 32 x 18 x 48), depth range `[near, max_distance]` with the last slice open-ended, at most 64 lights per cluster (excess counted and dropped, documented). A cluster is the view-space AABB of its frustum slice; a light is its bounding sphere (a spot uses the full range sphere), tested conservatively with a tiny epsilon. The pure function `assign_lights` in `engine-render/src/cluster.rs` is the CPU twin and the oracle; the `cluster-cull` graph pass runs the same maths in a compute kernel on the Phase 23 `Kernel`/`KernelCache`/`BufferPool` framework (one invocation per cluster, ascending light order, so lists are deterministic). The fragment finds its cluster from the camera-relative position (tile from the projected x/y, slice from the depth along the view axis), not from the frame buffer position, so GPU and CPU agree by construction. Without compute capability (or flag off) mode is the pool loop.
- **Parity tolerance**: the GPU lists must equal the CPU lists except for lights whose sphere/AABB distance is within 1e-3 of the radius (the conservative epsilon band); shaded-pixel parity between clustered, loop and the `light_irradiance` CPU twin is at most 2/255.
- **Shadowed local lights (CLUS-04)**: `LocalShadowSettings` (enabled, `max_lights` 1..=4, tile resolution 256..=2048, depth bias, strength). Selection by importance (`intensity * range^2 / (1 + dist^2)`-style score, pure function `select_shadowed_lights`) picks at most N point or spot lights; a spot uses one perspective tile, a point light six cube-face tiles (at most 24 tiles). The atlas is one `Depth32Float` 2D array texture (tiles = layers), rendered with the Phase 25 depth-only caster pipelines inside the `local-shadows` graph pass. Shadowed lights are removed from the cluster lists and loops and evaluated by four unrolled slots with unconditional hardware-compare taps (WARP-safe), so there is no texture compare inside a dynamic loop. Sun cascades are unchanged.
- **GTAO (AO-01..03)**: graph passes `ao-depth` (depth to linear view distance, `R32Float`), `ao` (GTAO horizon integral, 4 directions x `steps` per side, per-pixel interleaved rotation from a 4x4 ordered pattern, `R16Float`), `ao-denoise` (depth-aware 5x5 bilateral, radius setting) and `ao-apply` (multiply blend onto the lit colour, sky untouched, `intensity`). Runs after `contact-shadows`, before the sky. Deviation recorded in the ADR: the lit pass cannot consume AO (the depth it needs does not exist until the lit pass has run and there is no depth pre-pass), so AO is applied to the lit colour by a multiply composite instead of to the ambient term only; AO-01 is therefore delivered as "a graph pass producing an occlusion texture consumed by a composite pass after the lit pass". `engine-render/src/ao.rs` holds the CPU reference (`gtao_pixel`, `bilateral_pixel`), the shader is line for line the same maths; the parity test feeds a synthetic linear depth image through the real passes on a hardware adapter and on the software adapter (when present) and compares with the reference.
- **GI (GI-01, GI-02)**: ADR-0039 stages GI as 1 baked/CPU-computed irradiance probes (this phase), 2 dynamic irradiance probes (compute relight), 3 voxel/SDF cone tracing, 4 screen-space (SSGI/SSR), 5 hardware RT (the existing opt-in spike), with what each needs and which are out of v1.4 (2 to 5). Stage one: `ProbeVolume` (grid of L1 spherical-harmonics irradiance probes in a world-space box, CPU-baked by `bake_probe_volume` from a sky function, the sun and a list of occluder boxes; the conventional scene passes its item bounds), uploaded to a storage buffer, trilinearly interpolated in the lit shader and replacing `frame.ambient.xyz`. `SceneState::probes: Option<ProbeVolume>`; `None` or a disabled volume uses the old constant ambient (the fallback).
- **Planetary extension**: no change except that the generic pieces work there (lights/AO flags are per scene state). No planet type enters `engine-render`.
- **Tests**: GPU tests skip on `capabilities().software` or adapter names containing "paravirtual"; the AO parity test additionally runs on software adapters when the adapter can run the shader (WARP check is done locally). Images use relationships or the existing per-machine pattern; no hard-coded cross-machine hashes.
- New ADRs 0038 (clusters, local shadows, AO) and 0039 (GI stages); `docs/sdk-usage.md` for every new flag and env var; `docs/limitations.md`. No new dependencies.

### Claude's Discretion
Uniform layouts, shader layout, test-scene geometry, default numeric values, the exact importance score.
</decisions>

<code_context>
## Existing Code Insights
`crates/engine-render` (light.rs, shadow.rs, backend trait, null.rs), `crates/engine-render-wgpu` (backend.rs `render`, `prepare_lighting`, frame_graph.rs, pipeline.rs frame layout, shadow.rs, compute.rs `Kernel`/`GpuCuller`, shaders/lit_textured.wgsl), `crates/engine-sdk` (SceneState, runtime.rs hand-off), `extensions/conventional-3d` (`basic_scene`, procedural meshes, `gpu_shadows.rs` test pattern). Cargo target dir C:/development/gate-target; no push by agents; never name the reference game of local-research/.
</code_context>

<specifics>
## Specific Ideas
Render and VIEW: a 1000-light scene (clustered vs loop), AO off/on on a prop scene with a crease and a depth edge, probe ambient vs constant ambient, a shadowed point light.
</specifics>

<deferred>
## Deferred Ideas
Dynamic probes, voxel/SDF GI, SSGI, spot-cone-tight cluster bounds, per-tile light culling for the shadow atlas, AO applied to ambient only (needs a depth pre-pass), temporal AO accumulation (Phase 27).
</deferred>
