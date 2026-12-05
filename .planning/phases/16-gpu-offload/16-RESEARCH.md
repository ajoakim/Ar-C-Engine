# Phase 16 (gpu-offload), plan 16-04 (G-04) - Research

**Researched:** 2026-12-04
**Domain:** wgpu 30.0.2 compute, indirect/multi-draw, acceleration structures; temporal denoising
**Confidence:** MEDIUM-HIGH (API facts read from the crate sources in the cargo registry; runtime behaviour on the B580 unmeasured)

## Summary

16-04 bundles five tasks of very different size. Task 5 (telemetry) and task 3 (AS build budget) are small and CPU-side. Task 4 (denoiser) is a self-contained post pass. Tasks 1 and 2 are the hard ones. They depend on a premise (pooled buffers plus multi-draw-indirect) that does not exist yet, and one wgpu 30 limit changes the design of task 1. **The safe wgpu 30 API has no GPU-driven TLAS build. TLAS instances are set on the CPU (`Tlas::get_mut_single`).** So a GPU "caster set" cannot feed the TLAS without a readback a few frames late. Caster selection for RT must be computed on the CPU, where the planetary selector already runs (about 900 cells). The GPU cull kernel stays a raster-draw optimisation only.

**Primary recommendation:** Do telemetry first to get before-numbers, then budget and denoiser in parallel. Do caster-aware selection on the CPU in the planetary extension (generic hook, no planet code in core). Treat pooled buffers plus multi-draw as a separate, default-off, benchmark-gated plan. Build the morph-aware BLAS last, from a compute-written position buffer.

## Project Constraints (from CLAUDE.md and the brief)

- Engine core is planet-agnostic. RT lives in `engine-render-wgpu::rt` as generic facilities. Planet-specific caster volumes live in `planetary-*`. [CITED: CLAUDE.md, ADR-0029]
- No synchronous blocking of rendering on generation or loading. Readbacks are async rings. [CITED: CLAUDE.md]
- The CPU function stays the truth for collision. GPU output is rendering-only. [CITED: 16-03-SUMMARY]
- GPU paths are off by default until a benchmark shows a win (ADR-0028 precedent: `--gpu-cull` stayed off).
- Never `cargo bench --benches`. Use the named bench, ignored tests, or `ARC_RT_BENCH=1`. Cargo target dir `C:/development/gate-target`.
- Never name the reference game of `local-research/` in code, commits, docs or planning files.
- `unsafe_code = "deny"` in `engine-render-wgpu`, with a single allow in `rt/optin.rs`. Do not add `unsafe`.
- Visual features: render PNGs offscreen and view them before asking the user to look (memory feedback).

## Architectural Responsibility Map

| Capability | Primary | Secondary | Rationale |
|---|---|---|---|
| Per-pass GPU ms | `engine-render-wgpu` (`gpu_timing`, `post`) | `engine-render` `BackendTimings` plain data; planetary telemetry CSV | Timestamp rings are wgpu. CSV columns are app-level. |
| AS build budget, stale-BLAS fallback | `engine-render-wgpu::rt::scene` | none | Generic over meshes. No planet knowledge. |
| Caster set selection | planetary extension (CPU selector) | generic `FramePacket` flag or list (core, plain data) | Light-volume sweep over cells is planet geometry. The backend only gets a draw list. |
| Pooled buffers and multi-draw | `engine-render-wgpu` | `engine-render` mesh handle (sub-allocation) | Buffer ownership is backend. The handle semantics are core. |
| Morph-aware BLAS | `engine-render-wgpu::rt` plus a compute kernel | none | Needs the same morph formula as the vertex shader. |
| Temporal denoiser | `engine-render-wgpu::post` | SDK settings (`RayTracingSettings`) | General post pass over the visibility textures. |

## Exists vs. needs

| Task | Exists today | Missing |
|---|---|---|
| 1 Caster-aware culling | `GpuCuller` (`compute.rs`, `cull.wgsl`): one visibility word and 5-u32 indexed indirect args per item, with CPU twin `engine_render::cull_visible`. RT path sets `frustum_culling = false` (planetary_flight.rs:720, orbit_review.rs:322). `RtScene::prepare` builds instances from `packet` draws on the CPU. | A caster volume test. A way for the app to hand the backend extra draws that are RT-only (not rasterised). Nothing GPU-side can feed the TLAS (see API facts). |
| 2 BLAS from drawn buffers | Buffers get `BLAS_INPUT` when the device is an RT device (backend.rs:1146). BLAS keyed `(vb, ib, first_index, count)`, built once from blend-0 positions, stride from the layout. | Pooled buffers (none exist). Morph evaluation. Rebuild policy. A `STORAGE` usage on the mesh buffers is not added today. |
| 3 AS build budget | `RtStats` (`blas_built`, `triangles_built`, `record_ms`). Builds are unbounded per frame. `built` flag per entry. Measured about 0.13 ms per 2048-triangle BLAS. | A cap (count or triangles per frame), skipping instances whose BLAS is not built (already done: instances of unbuilt BLASes are skipped, but only those not in this frame's build list), and a GPU ms for the build. |
| 4 Denoiser | `rt.wgsl` plus `RtTrace` write two textures (`VIS_FORMAT`, `REFL_FORMAT`). Interleaved gradient noise rotation. `fs_sky` reads them. | History textures, reprojection, blue noise, neighbourhood clamp, a filter pass. Camera delta plumbing. |
| 5 Per-pass ms | `TsRing` (3 slots, non-blocking). Post ring has 12 stamps (sky, bloom, composite, clouds, glare, rt). `PostTimings` has `glare_ms` and `rt_ms`. Scene ring has 4 (scene, cull). `GpuPassTimings` lacks glare and rt. | CSV columns for `glare_ms`, `rt_ms`. Timestamps for BLAS build, TLAS build, denoise. The BLAS build runs between the scene pass and the post ring slot. It sits in no timed span. |

Task 5 is "started" per the plan. The working tree shows no telemetry change in git status, so assume nothing is done. Check `git log` and `git diff` before planning.

## wgpu 30.0.2 API facts

All read from `C:/Users/Arpa/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/wgpu-30.0.2` and `wgpu-types-30.0.2`, `wgpu-core-30.0.2`.

- `RenderPass::multi_draw_indexed_indirect(&Buffer, offset, count)`: draws `count` tightly packed `DrawIndexedIndirectArgs` (index_count, instance_count, first_index, base_vertex, first_instance; 20 bytes). Docs require `DownlevelFlags::INDIRECT_EXECUTION`. It does **not** need `MULTI_DRAW_INDIRECT_COUNT`. [VERIFIED: render_pass.rs:381]
- `multi_draw_indexed_indirect_count(indirect, off, count_buf, count_off, max_count)` needs `Features::MULTI_DRAW_INDIRECT_COUNT`, which is native-only. `compute.rs` maps the capability field `multi_draw_indirect` to this feature, so it means the count variant. Name the plain variant separately in `GpuCapabilities`. [VERIFIED: features.rs:887, compute.rs:31]
- `INDIRECT_FIRST_INSTANCE` is required for a nonzero `first_instance` in indirect args. It is a web and native feature. Needed if per-draw data is indexed by `instance_index`. [VERIFIED: features.rs:1684]
- The vulkan hal reads `multi_draw_indirect` from the physical-device core feature. Plain multi-draw is broadly available on Vulkan and DX12. [VERIFIED: wgpu-hal vulkan adapter.rs:311]. Emulation on other backends: [ASSUMED] not checked.
- **Draw state is shared across a multi-draw.** One pipeline, one bind group set, one vertex and index buffer. Today every draw sets a dynamic uniform offset (`set_bind_group(1, .., &[offset])`) and its own vertex buffer. Multi-draw therefore needs (a) pooled vertex and index buffers, and (b) per-draw data (model matrix, morph, colour) read from a storage buffer indexed by `instance_index` or a base-instance. That is a shader and bind-group change in `lit_textured.wgsl` and the pipeline layouts. That is the real cost, and the risk to byte-identical raster output.
- `BufferUsages::BLAS_INPUT = 1 << 10`: "input for a BLAS build". The build checks it on vertex, index and transform buffers (`check_usage(BLAS_INPUT)`). [VERIFIED: buffer.rs:95, wgpu-core command/ray_tracing.rs:722,769,856]. Combining it with `STORAGE | VERTEX | INDEX` is allowed by wgpu-core's usage scheme. [ASSUMED] not run on the B580 (16-03 already used `STORAGE | VERTEX`).
- A compute-written buffer feeding a BLAS build in the same encoder: wgpu-core computes a pending usage transition and emits a barrier (`pending.into_hal`) before the build. [VERIFIED by source] Behaviour on hardware: [ASSUMED], so test it.
- `BlasTriangleGeometry`: `first_vertex` is a vertex count (a factor of the stride). `vertex_stride` must be at least the format minimum and a multiple of `acceleration_structure_stride_alignment`. The build size must be less than or equal to the creation size. Same flags, same index format. A BLAS may be built and referenced by the TLAS in the same call. [VERIFIED: blas.rs:112-130, command_encoder.rs:358-380]. A separate tightly packed `Float32x3` position buffer (stride 12) is allowed. The current code uses the layout stride with the position at offset 0.
- `AccelerationStructureFlags::ALLOW_UPDATE`: "currently unimplemented and will build as normal". [VERIFIED: wgpu-types ray_tracing.rs:131] So there is no refit saving in wgpu 30. A morph change means a full rebuild of that BLAS. `PreferUpdate` is likewise only a hint. [VERIFIED: ray_tracing.rs:71]
- **No GPU-driven TLAS build in the safe API.** The doc comments mention `build_acceleration_structures_unsafe_tlas`, but no such method exists in the 30.0.2 `src/api`. `Tlas` carries `instances: Vec<Option<TlasInstance>>`, set on the CPU. [VERIFIED: grep of the crate; tlas.rs:23-28]. Consequence: the TLAS instance list (and the caster set) is CPU data. The hal-level escape hatch (`as_hal`) would need `unsafe`, which is forbidden outside `rt/optin.rs`.
- Ray query is used from compute and fragment only. `hit_vertex_return` is off on the B580. A hit gives t, instance, primitive index and barycentrics. [CITED: ADR-0029]
- `Tlas` instances: `TlasInstance::new(&blas, [f32;12], custom_data, mask)`. `custom_data` is free to carry a per-instance id for later material lookup. Not needed for 16-04.
- Timestamps: pass-boundary `timestamp_writes` need only `TIMESTAMP_QUERY`. `build_acceleration_structures` is a command-encoder command, not a pass, so it cannot take `timestamp_writes`. Use `CommandEncoder::write_timestamp`, which needs `TIMESTAMP_QUERY_INSIDE_ENCODERS`. [ASSUMED] not checked in this session. Check the feature and the B580 report first. Fallback: time the build with a CPU `record_ms` plus a delta of the pass-boundary stamps around the whole prepare, which includes TLAS build only if you bracket it with an empty compute pass carrying `timestamp_writes`. An empty compute pass with a begin and an end stamp placed before and after the build is the portable way.

## Standard Stack

No new dependencies. wgpu 30.0.2, bytemuck, glam, pollster, as already pinned. Blue noise: generate in code (void-and-cluster at startup, 64x64 R8, or an R2/Roberts low-discrepancy sequence per pixel) so there is no asset and no new crate. [ASSUMED] choice. Both are small. A tileable precomputed texture generated once on the CPU is simplest. Do not add `image` or a noise crate.

## Architecture

```
FramePacket(draws) --CPU select--> view set --> raster scene pass (per-draw loop, or multi-draw when pooled+flag)
                  \--CPU caster select (planetary, light-volume sweep)--> RT-only draws (generic list)
RtScene::prepare(budget):
   draws+casters -> BLAS lookup -> missing? -> build queue (capped N or tris/frame, nearest first)
                  -> stale-BLAS fallback (keep old, or skip instance) -> TLAS instances (CPU) -> build
   [optional] morph kernel (compute) writes pos buffer (STORAGE|BLAS_INPUT) -> BLAS rebuild when blend delta > eps
Post: rt trace (vis/refl textures) -> temporal accumulate (history, reprojection, clamp) -> spatial filter -> fs_sky
Timestamps: scene, cull, [blas+tlas bracket], rt trace, denoise, glare -> TsRing -> BackendTimings -> CSV
```

Where files go: `crates/engine-render-wgpu/src/rt/scene.rs` (budget, morph BLAS), a new `rt/denoise.rs` plus `shaders/rt_denoise.wgsl`, `post.rs` (TS slots, pass wiring), `compute.rs` (capability name), `extensions/planetary/planetary-app/src/telemetry.rs` (columns appended at the end only), `planetary-terrain` or `planetary-app` for caster selection.

### Anti-patterns
- Do not drive the TLAS from a GPU readback. It is frames late, so shadows would lag casters.
- Do not rebuild all BLASes every frame for morph. Measured 0.13 ms per BLAS, so 1300 BLASes would cost about 170 ms. Rebuild only cells whose blend changed past a threshold, inside the budget.
- Do not add a culling variant that writes into the raster indirect buffer from RT logic.
- Do not put light-direction or horizon math from the planet into `engine-render`.

## Don't hand-roll

| Problem | Use | Why |
|---|---|---|
| GPU timing | existing `TsRing` | non-blocking, tested, 3-slot |
| Async GPU-to-CPU | existing `AsyncReadback` | already handles map callbacks and slots |
| CPU twin for any new kernel | the `engine_render::cull_visible` pattern | parity tests exist for the kernel |
| Pixel diff of renders | `tests/image_diff.rs`, existing goldens | already in the crate |
| Cell bounds for the caster test | the existing `CullBound` cone (axis, half-angle, radii) | do not invent a second bound type |

## Common Pitfalls

1. **Byte-identical raster with RT off.** Any change to the scene shader or bind layouts (multi-draw) changes the raster path. Gate multi-draw behind a separate pipeline variant selected only when the flag is on, and keep the default code path textually identical.
2. **`capabilities().multi_draw_indirect` names the wrong feature** (count variant). Do not gate plain multi-draw on it.
3. **BLAS vertex format and stride after pooling.** Pooled sub-allocations need `first_vertex` and `first_index` offsets. `BlasKey` already includes first_index and count, but not first_vertex. Add it, or two sub-meshes in one buffer will collide.
4. **Stale BLAS used for a destroyed buffer.** `forget_buffer` exists. With pooling, freeing a range must also drop the BLAS (key by range, not only by buffer).
5. **Morph mismatch makes acne.** BLAS from blend-0 versus raster at blend b. Reproduce the vertex shader formula exactly (`mix(position, morph_position, morph)`) in the kernel. Add a test that compares kernel output with the CPU formula.
6. **Temporal ghosting at planet scale.** f32 world positions lose precision. Reproject using camera-relative positions: current view-space position plus the f64 camera delta (computed on the CPU, uploaded as f32) to the previous camera frame. Never reproject from planet-centred f32. Reject history on depth and normal mismatch and on camera jumps (teleports, scene resets, resize).
7. **Denoiser and sun/moon penumbra.** Clamp the history to the current neighbourhood min/max, or the moving sun leaves trails. The sun moves slowly, so cap the blend factor on a sun direction change.
8. **TLAS capacity and instance clearing.** Existing code clears stale slots up to `prev_instances`. A budget that skips instances must keep that invariant.
9. **Timestamp stamps count.** `TS_COUNT = 12` in `post.rs` is a fixed layout. Adding slots needs a new tag bit and a matching change in `poll_timings`. Keep existing column meaning.
10. **Machine noise.** The 16-02 summary measured 10 to 30 percent run-to-run variance. Use the minimum over 15 frames as `orbit_review` does, and fifo replay with `--replay-step 0.016667`. Do not use `immediate`.
11. **`sdk_only` known failures.** Two `planetary-app` tests fail on master because of `Instant` in `tests/orbit_review.rs`. Do not add wall-clock use there. Mark them as known before the gates.

## Risks

| Risk | Level | Mitigation |
|---|---|---|
| Multi-draw needs per-draw storage data and pooled buffers: a large refactor of the scene shader and the backend | High | Own plan, default off, benchmark gate. If no win, record a negative result like 16-02. |
| GPU caster set cannot reach the TLAS (API) | High (design) | CPU caster selection. Document in an ADR addendum. |
| Experimental wgpu RT API can break or hit UB on upgrades | Medium | Keep all RT in `rt::`. Do not add new RT API surface beyond what is verified. |
| `write_timestamp` outside passes may be unsupported | Medium | Bracket with empty compute passes. Check the feature first. |
| Morph BLAS rebuild cost over budget | Medium | Threshold plus per-frame cap. Fall back to a conservative bias. |
| rt18 numbers vary with other GPU clients | Low | Minimum of 15 frames. State the machine. |
| Visual regression is hard to judge from numbers | Medium | Render, view PNGs, and diff before and after (project feedback rule). |

## Acceptance per task (measurable)

Baseline set: the "rt18" poses are the 18 review renders of 17-01. The orbit_review names are not labelled rt18 in the test file. Confirm the exact list with the user or by listing `ARC_ORBIT_ONLY` names used in the 17-01 scratchpad (Himalaya 9 km, Alps 20 km, Andes 20 km, fjord 8 km, terminator 900 km, Norway 150 m, Bahamas 300 m and 400 km, plus more). Capture the baseline from master before any edit. Run: `ARC_ORBIT_RT=all ARC_ORBIT_ONLY=<pose> cargo test --release -p planetary-app --features raytracing --test orbit_review -- --nocapture` with `CARGO_TARGET_DIR=C:/development/gate-target` (check the exact env var and test name in the file header).

| Task | Acceptance |
|---|---|
| 5 | CSV gains `glare_ms`, `rt_ms`, `blas_build_ms`, `tlas_build_ms`, `denoise_ms` appended after existing columns. Existing columns unchanged (diff of header prefix). With RT off the new RT columns read 0 and the raster CSV prefix is unchanged. A test asserts the header and row field counts match. |
| 3 | With a cap of N BLAS per frame, a burst of 100 new cells spreads over `ceil(100/N)` frames (unit test on the scheduler with fake sizes). `RtStats` reports `blas_deferred`. No frame builds more than the cap. Pose frames after settling are pixel-identical to the uncapped build (settled frames only). Measured ms per build reported. Default cap must not change the settled image. |
| 1 | RT on with `frustum_culling = true` renders within a stated image tolerance of today's RT with culling off (diff on rt18 poses, shadows from off-screen ridges still present), with fewer drawn and traced cells. Report cells and instances before and after (900 versus 250 to 700, plus casters). A unit test checks the caster test against a brute-force reference on seeded cells: never drops a cell the brute-force volume keeps, bounded false-keeps. Raster output with RT off is byte-identical. |
| 2 | Shadow acne (blotchy patches) reduced in the Fjord and Himalaya crops, viewed. Metric: fraction of shadowed pixels differing between blend-0 BLAS and morph-aware BLAS on a mid-morph pose, plus a kernel-versus-CPU-formula parity test (tolerance 1e-4 m). Rebuild cost within the task 3 budget. GPU buffer usage `BLAS_INPUT | STORAGE` verified on the device in a GPU test. |
| 4 | Variance of the visibility texture on a static camera drops (report per-pixel temporal std over 30 frames before and after). Viewed renders show no blotchy acne, the dashed shoreline is gone, no ghost trail on a moving sun or camera (run a short replay). Denoise pass ms reported (budget stated, e.g. under 0.5 ms at 1080p, to be confirmed by measurement). With RT off the pass does not run and output is byte-identical. |
| All | `cargo fmt --check`, `cargo clippy --workspace -- -D warnings` and with `--features raytracing`, tests of engine-render, engine-render-wgpu (default and `--features raytracing`), engine-sdk, planetary-app, `cargo test -p xtask --locked`, `cargo deny check`, check-deps, check-canary (the gate list of 17-01). Golden raster tests unchanged. Only the two known `sdk_only` failures allowed. |

## Suggested split (5 plans)

1. **16-04a Telemetry baseline (task 5).** Add timestamp slots and CSV columns. Capture rt18 before-numbers and images from master. No behaviour change. Verifiable alone: CSV prefix test, `post_timings` test, viewed numbers.
2. **16-04b AS build budget (task 3).** Depends on 16a for the measured ms. Scheduler in `rt::scene`, stale handling, tests with fake sizes. Independent of everything else.
3. **16-04c Temporal denoiser (task 4).** Depends on 16a (denoise_ms). Independent of 16b and 16d. Includes blue noise, history, reprojection, filter, viewed renders.
4. **16-04d Caster-aware selection (task 1, CPU).** Depends on 16a for baseline. Generic "RT-only draws" in the packet (core data), planetary caster volume in the extension. GPU kernel extension is explicitly dropped unless a measurement shows the CPU selector is a cost. Document the TLAS API limit in an ADR-0029 addendum.
5. **16-04e Morph-aware BLAS (task 2) with an optional pooled-buffer and multi-draw spike.** Depends on 16b (budget) and 16d (cell set). Split off the pooling and multi-draw as 16-04f (default off, benchmark-gated, may end negative like 16-02) so the BLAS work does not wait for it. Task 2 does not need pooling: it can write a per-mesh position buffer (`STORAGE | BLAS_INPUT`) from a compute pass.

Order: a, then b, c and d in parallel, then e, then f if the user still wants it.

## Environment Availability

| Dependency | Needed | Available | Note |
|---|---|---|---|
| Intel Arc B580, Vulkan ray query | all RT acceptance | yes (ADR-0029 probe) | DX12 also reports ray query, pipelines not |
| Timestamp queries | task 5 | yes (B580) | `TIMESTAMP_QUERY_INSIDE_ENCODERS` unverified |
| cargo target dir `C:/development/gate-target` | all gates | per brief | not re-checked |
| wgpu sources in cargo registry | API facts | yes (30.0.1 and 30.0.2) | read-only reference |

## Validation Architecture

| Property | Value |
|---|---|
| Framework | cargo test, with GPU tests that skip on software adapters (WARP, lavapipe) |
| RT tests | `cargo test -p engine-render-wgpu --features raytracing` (`rt_gpu.rs`, `rt/gpu_tests.rs`) |
| Build bench | `ARC_RT_BENCH=1 cargo test -p engine-render-wgpu --features raytracing --lib rt:: -- --nocapture` |
| Pose renders | `extensions/planetary/planetary-app/tests/orbit_review.rs` with `ARC_ORBIT_*` env |
| Forbidden | `cargo bench --benches` |

Wave 0 gaps: a golden or numeric baseline file for rt18 numbers (not committed today), a CSV header-count test, a caster brute-force reference test, a morph kernel parity test.

## Security Domain

No network, auth or user-data surface. Relevant: the `unsafe` boundary (do not widen `rt/optin.rs`), input validation of CLI flags and CSV writes (existing patterns), bounds checks on shader indexing of storage buffers (clamp instance and item ids). ASVS categories V2 to V4 and V6 do not apply.

## Assumptions Log

| # | Claim | Risk if wrong |
|---|---|---|
| A1 | `BLAS_INPUT | STORAGE` plus compute-written barrier works on the B580 | Task 2 needs a copy pass instead |
| A2 | `write_timestamp` between commands needs `TIMESTAMP_QUERY_INSIDE_ENCODERS`, unchecked | Use empty bracketing compute passes |
| A3 | Plain multi-draw is emulated or native on all target backends | Fallback stays the CPU loop (already planned) |
| A4 | Blue noise generated in code is good enough | Swap in a precomputed table |
| A5 | The rt18 pose list equals the 17-01 review poses | Wrong baseline. Confirm with the user |
| A6 | Task 5 is not yet implemented in the working tree | Duplicate work. Check git first |

## Open Questions

1. Which exact poses are "rt18"? The summary mentions sheets from 17-01 but the pose table in `orbit_review.rs` has no `rt18` tag.
2. Is the user willing to see the TLAS limit settle task 1 as CPU-selected (the plan text says "kernel emits two sets")? Recommend yes, with the ADR note.
3. Is pooling and multi-draw still wanted given 16-02 (net loss) and the 16-01 profile (selection and uniforms, not culling, dominate CPU)? It is the largest cost in the phase and the least certain to pay.

## Sources

- wgpu 30.0.2, wgpu-types 30.0.2, wgpu-core 30.0.2 and wgpu-hal 30.0.2 source in the cargo registry (HIGH): `render_pass.rs`, `command_encoder.rs`, `blas.rs`, `tlas.rs`, `buffer.rs`, `features.rs`, `ray_tracing.rs`, `command/ray_tracing.rs`.
- Repo (HIGH): `16-04-PLAN.md`, `16-01..03` summaries, ADR-0028, ADR-0029, `17-01-SUMMARY.md`, `engine-render-wgpu/src/{compute,gpu_timing,post,backend,rt/scene}.rs`, `orbit_review.rs`, `telemetry.rs`.
- Not read in full: `.planning/research/gpu-offload-profile.md` (its findings are as quoted in 16-01), `rt.wgsl`, `trace.rs`, the planetary selector. Check these before planning 16c and 16d.

**Research date:** 2026-12-04. **Valid until:** until wgpu is upgraded off 30.x.
