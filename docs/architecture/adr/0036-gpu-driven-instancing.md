# ADR-0036: GPU-driven instancing, indirect culling and depth-pyramid occlusion

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: DRAW-01..05 / Phase 24
- Related: ADR-0001 (reverse-Z), ADR-0028 (GPU culling), ADR-0034 (render graph), ADR-0035 (compute framework, capabilities, profiler)

## Context

Every drawn item cost one draw call, one uniform slot (at most 1024 per frame) and one CPU encode step. The conventional scene needs tens of thousands of copies of one mesh, which the per-item path cannot carry, and Phase 23 had declared indirect first instance, multi-draw and subgroup capabilities with no user.

## Decision

1. **Input.** `engine_render::InstanceBatch` (mesh, material, local bounding sphere, world-space transforms) lives in `SceneState::instances`; `extract_instances` produces camera-relative f32 models (positions subtracted in f64, like `extract`). The new input travels through a defaulted trait method `RenderBackend::set_instances`, so `FramePacket`, `PassPacket` and every existing golden are untouched. `ShaderId::LitInstanced` (layout `PosNormalUv`) reuses the lit fragment code of `lit_textured.wgsl`; only the vertex entry `vs_instanced` is new (model matrix from a storage buffer through a visible-index buffer, normal by cofactors). Maximum 256 buckets per frame.
2. **One draw per bucket.** All buckets share one model buffer and one visible-index buffer (each bucket owns the same range of both). CPU path (default): the CPU twin `cull_instances` (six view planes from `view_proj`, distance limit, scaled bounding sphere) writes the visible list and the bucket issues one direct `draw_indexed` with an instance range. GPU path (`InstanceSettings::gpu_cull`, needs `GpuCapabilities::instance_cull`): kernel `instance_cull.wgsl` on the Phase 23 `Kernel` does the same arithmetic per instance, appends to the bucket's visible list with an atomic and counts in the indirect arguments; one `draw_indexed_indirect` per bucket. Indirect first instance is optional: without it the slot base travels in the bucket's draw uniform (`params.y`). Flag off, or no compute: the CPU path.
3. **Frame graph.** `instance-cull`, `instance-draw`, `depth-pyramid`, `occlusion-cull` and `instance-draw-late` are ordinary graph passes (ADR-0034) enabled only with buckets; each has its own GPU timestamp pair, listed in the snapshot and the overlay by name (`gpu_report`).
4. **Depth pyramid and occlusion (off by default, `InstanceSettings::occlusion`, needs the GPU cull).** R32Float mips of the reverse-Z depth, each texel the minimum of its 2x2 block (the farthest of the nearest surfaces). Two phases, each frame: phase 1 draws the instances that were visible last frame (persistent per-instance state); the pyramid is built from the depth of the scene plus phase 1; phase 2 tests the instances phase 1 did not draw (frustum, then the pyramid with the sphere's bounding box, level chosen so 2x2 texels cover it) and draws the newly visible ones; the state becomes this frame's result. The picture is exact: nothing is dropped that is visible, a hidden instance is at worst drawn for one more frame.
5. **Multi-draw.** `WgpuBackend::set_multi_draw(true)` issues runs of identical buckets (same pipeline, mesh, texture, colour) with one `multi_draw_indexed_indirect`, only with indirect first instance and multi-draw capabilities. Default off. See the benchmark below.

## Multi-draw benchmark (DRAW-03)

`tests/draw_modes_bench.rs` (ignored, release): 100k two-triangle instances in K buckets of one mesh, 1280x720, Intel Arc B580 (Vulkan), median of about 200 frames:

| K | per-bucket gpu / cpu encode ms | multi-draw gpu / cpu encode ms |
|---|---|---|
| 8 | 0.0436 / 0.0031 | 0.0438 / 0.0016 |
| 32 | 0.0435 / 0.0122 | 0.0433 / 0.0016 |
| 128 | 0.0428 / 0.0163 | 0.0454 / 0.0017 |
| 256 | 0.0475 / 0.0286 | 0.0512 / 0.0022 |

(K = 1 reads 0.137 ms for both: the first measurement of the run, GPU clock ramp.) GPU time is equal within noise; CPU encode time falls by up to 0.026 ms. That is under 0.2 percent of a 60 Hz frame and applies only to runs of identical buckets, so the rule "enable by default only when it saves at least 0.1 ms per frame or 10 percent of GPU time" is not met: multi-draw stays available but unused by default.

## Consequences and limits

- Instances are uploaded every frame (64 bytes each, camera-relative, so a moving camera changes them all): 100k instances are 6.4 MB per frame. A static scatter with an origin-relative buffer is future work.
- Culling is by bounding sphere only (no per-instance LOD, no screen-size cull); the visible-count telemetry is read back a few frames late.
- The occlusion test treats a box that touches the camera plane as visible, uses one pyramid level (4 samples) and a 0.1 percent depth margin; thin occluders that cover under one pyramid texel are not used. Phase 1 reuses last frame's visibility, so a fast camera cut draws more in phase 2, never less correctly.
- The instanced pipeline needs storage buffers in the vertex stage and is created on the first frame that has buckets. An error the backend returns from `create_pipeline` makes the runtime ignore the buckets with a warning; a wgpu validation failure instead arrives through the uncaptured-error slot and fails the next submit. Neither path was tested on an adapter without vertex-stage storage buffers.
- Draw order inside a bucket is not stable on the GPU path (atomics); the depth test makes it invisible except for exactly coincident surfaces.
- Instancing draws lit textured meshes in the scene pass target; no shadows, no material variants per instance, no per-instance colour yet.
