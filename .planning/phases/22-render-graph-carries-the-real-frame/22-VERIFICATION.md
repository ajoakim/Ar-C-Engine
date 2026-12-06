---
phase: 22-render-graph-carries-the-real-frame
status: passed_with_gap
verified: 2026-12-06
---
# Phase 22 verification

| Criterion | Evidence | Result |
|-----------|----------|--------|
| 1. HDR post, atmosphere, bloom, composite, GPU cull and the RT passes are scheduled only through declared graph passes | `frame_graph.rs` declares 13 passes; `WgpuBackend::render` dispatches `compiled.pass_names()`. Audit of `begin_render_pass`/`begin_compute_pass`: scene (SCENE arm), culler (CULL), as-build (AS_BUILD), post passes (methods called from their arms), denoise, rt-trace, overlay (OVERLAY), timestamp stamps. Only exception: `run_cull_kernel`, the test and benchmark API, by design | pass |
| 2. Image goldens for the reference views unchanged after each migration | Baselines captured in 22-01 on the untouched tree and extended (gpu cull view, RT denoise toggle view, desert `gpu_cull`) before touching `src`; rechecked after 22-03, after the 22-04 split and on the final tree: `frame_baseline` (11 views, raytracing feature), `frame_baseline_planet` (12 views), `desert_golden`, `rocky_golden`, `image_diff` (incl. `overlay_corner` with egui-overlay), `gpu_cull` (both), ignored `post_gpu`, `atmosphere_gpu`, `rt_gpu`, `denoise_gpu`. FNV hashes bit-identical; PNGs viewed (desert orbit before/after, clouds, glare, RT denoise) | pass |
| 3. Transient textures are pooled; a history resource survives across frames for the denoiser | Resources carry size, format and lifetime class; `transient_slots` planner and tests; realised for the glare pyramid sharing bloom chain textures; denoiser history and distance are graph `History` pairs driven by `history_parity` | partial: pooling is realised only for glare/bloom (see gap) |
| 4. Disabling a pass by flag removes it and any pass that only fed it, no validation errors | Graph unit tests (disabled pass, feeder culled, side effects, no roots); `every_flag_combination_keeps_recording_order_without_errors` compiles all 512 flag combinations; GPU views with bloom, clouds, exposure, glare, RT and denoise off or on render without wgpu validation errors | pass |
| 5. Overlay shows GPU time per graph pass name | `DiagnosticsSnapshot.pass_ms`, `debug-ui` rows, test `overlay_pass_times` asserts scene, sky, composite; viewed PNG `C:/development/gate-target/phase22/overlay04/overlay_pass_times.png` (rows cull, scene, clouds, sky, exposure, bloom, composite); `frame_baseline` asserts as-build, rt-trace, denoise are timed by name | pass |

## Requirements
GRAPH-01, GRAPH-03, GRAPH-04, GRAPH-05, GRAPH-06 satisfied. GRAPH-02 partial.

## Gap
GRAPH-02 asks for pooled, reused transient textures across passes. The planner and descriptions exist and are used for glare/bloom sharing only. The scene, g-buffer, `hdr-b` and bloom level 0 are bound as dummy textures in bind groups of passes that do not declare them or are read after later rewrites, so aliasing them needs a binding rewrite and was not done to protect the goldens. A later plan should add explicit dummy bindings, then let the planner alias them (and release the RT/denoise textures when ray tracing is off).

## Deviations
- Goldens are exact hashes of the hardware adapter output on this machine (WARP crashes on the planetary pipeline), not per-channel tolerances.
- `post` was one interim graph pass at the end of 22-03 and was split in 22-04.
- Graph binding semantics (versioning by declaration order) were added to the core in 22-03 and refined in 22-04; the compiled order equals the previous recording order for all flag combinations.
- 22-04 and 22-05 share a commit for the glare/bloom sharing because the frame graph and post chain changes are intertwined.

## Limitations
- Overlay pass is not GPU-timed (egui owns its render pass); `atmosphere-luts` is timed only on frames that rebuild.
- RT image checks need an adapter with ray query; elsewhere they print SKIP.
