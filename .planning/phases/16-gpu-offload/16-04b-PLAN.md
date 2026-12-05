---
phase: 16-gpu-offload
plan: 04b
type: execute
wave: 2
depends_on: [16-04a]
files_modified:
  - crates/engine-render-wgpu/src/rt/scene.rs
  - crates/engine-render-wgpu/src/rt/gpu_tests.rs
autonomous: true
requirements: [G-04]

must_haves:
  truths:
    - "No frame builds more BLASes than the per-frame cap; a burst of 100 new meshes with cap N is built over ceil(100/N) frames, nearest first."
    - "A mesh whose BLAS is not built yet is left out of the TLAS (no instance points at an unbuilt BLAS), and the TLAS stale-slot clearing invariant (`prev_instances`) holds when instances are skipped."
    - "RtStats reports blas_deferred; the harness prints it with the existing rt line."
    - "With the default cap the settled RT review set images equal the 16-04a baseline (identical or within its recorded noise floor); during a streaming burst the AS build bracket (gpu_as_build_ms) stays under the stated budget."
    - "Raster output with RT off is byte-identical (the cap lives only in the RT scene)."
  artifacts:
    - path: "crates/engine-render-wgpu/src/rt/scene.rs"
      provides: "per-frame BLAS build cap, nearest-first queue, blas_deferred stat, scheduler unit tests"
      contains: "blas_deferred"
  key_links:
    - from: "RtScene::prepare"
      to: "schedule_builds"
      via: "pure function choosing this frame's builds from the pending set"
      pattern: "schedule_builds"
---

<objective>
AS build budget (16-04 task 3; user decision 2026-12-04: 16-04b, parallel with c and d). Cap the BLAS builds per frame like the upload byte cap, build nearest first, keep unbuilt meshes out of the TLAS until their BLAS exists, report deferred builds, and measure the build ms with the 16-04a bracket.

Purpose: ADR-0029 measured about 0.13 ms per BLAS; a streaming burst of tens of cells costs milliseconds of GPU time in one frame.
Output: capped scheduler in `rt::scene`, tests, numbers against the 16-04a baseline.
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/phases/16-gpu-offload/16-RESEARCH.md
@.planning/phases/16-gpu-offload/16-04a-SUMMARY.md
@docs/architecture/adr/0029-experimental-ray-tracing.md
@crates/engine-render-wgpu/src/rt/scene.rs

Rules: cargo target dir C:/development/gate-target; never `cargo bench --benches` (the build bench is `ARC_RT_BENCH=1 cargo test -p engine-render-wgpu --features raytracing --lib rt:: -- --nocapture`); no push; never name the reference game of local-research/; no `unsafe`. The RT review set, its commands and the baseline directory target/rt-baseline/ are defined in 16-04a-PLAN.md / 16-04a-SUMMARY.md. File ownership in wave 2: this plan touches only `rt/scene.rs` and `rt/gpu_tests.rs` (16-04c and 16-04d run in parallel on other files; the cap configuration therefore stays inside `rt/scene.rs`, no new settings field). Any `FramePacket { .. }` literal you write in tests must end with `..Default::default()` (16-04d adds a field in parallel).

<interfaces>
After 16-04a, in crates/engine-render-wgpu/src/rt/scene.rs:
```rust
pub struct RtStats { pub blas_count: usize, pub blas_built: usize, pub triangles_built: u64, pub instances: u32, pub tlas_capacity: u32, pub record_ms: f64, pub triangles_total: u64 }
struct BlasEntry { blas: wgpu::Blas, size: wgpu::BlasTriangleGeometrySizeDescriptor, stride: u64, built: bool }
type BlasKey = (BufferId, Option<BufferId>, u32, u32); // vb, ib, first_index, count
#[derive(Default)] pub(crate) struct RtScene { blas: HashMap<BlasKey, BlasEntry>, tlas: Option<wgpu::Tlas>, tlas_capacity: u32, prev_instances: usize, stats: RtStats }
pub(crate) fn prepare(&mut self, device, encoder, draws: &[&DrawCommand], buffers: &HashMap<BufferId, wgpu::Buffer>) -> bool
```
Step 2 of `prepare` today pushes every unbuilt key into `build_keys` (unbounded). Step 3 sets TLAS instances; instances whose BLAS is unbuilt and not in this frame's build list are already skipped. `DrawCommand::model` is the camera-relative model matrix (its translation length is the distance to the camera).
</interfaces>
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Pure scheduler with the cap, nearest first</name>
  <files>crates/engine-render-wgpu/src/rt/scene.rs</files>
  <behavior>
    - 100 pending keys, cap 8: frame k builds exactly min(8, remaining); all built after 13 frames; no frame exceeds 8.
    - Order: keys sorted by distance ascending (ties broken by key order, deterministic); a key that reappears closer moves ahead.
    - cap 0 means unlimited (every pending key this frame), matching today.
    - Duplicate keys in one frame's draw list are scheduled once.
  </behavior>
  <action>Add `fn schedule_builds(pending: &mut Vec<(BlasKey, f32)>, cap: usize) -> (Vec<BlasKey>, usize)` (the build list and the deferred count) in scene.rs, a pure function over keys and distances (distance = `model.w_axis.truncate().length()` of the nearest draw using the key). Add `const DEFAULT_BLAS_BUILDS_PER_FRAME: usize` and read an override from env `ARC_RT_BLAS_PER_FRAME` once when the scene is created (replace `#[derive(Default)]` on `RtScene` by an explicit `Default` impl that reads it; parse failure keeps the default with a `tracing::warn!`). Choose the default from the 16-04a numbers: the largest N whose worst streaming frame keeps gpu_as_build_ms near 1 ms (ADR-0029: about 0.13 ms per cell BLAS, so start at 8 and adjust from measurement); write the choice and the reason in a one-line comment. Unit tests in the `#[cfg(test)]` module of scene.rs (no GPU).</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --lib rt::scene</automated></verify>
  <done>Scheduler tests pass; cap and override documented in code.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Wire the cap into prepare, stats, GPU settle test</name>
  <files>crates/engine-render-wgpu/src/rt/scene.rs, crates/engine-render-wgpu/src/rt/gpu_tests.rs</files>
  <behavior>
    - GPU test at the `RtScene` level (raw device from `rt_device()` in rt/gpu_tests.rs, skipped on software adapters like the existing tests; no backend accessor): 64 small meshes in buffers created with BLAS_INPUT, draws passed to `prepare` every frame; with cap 8 frame 1 reports blas_built 8 and blas_deferred 56 and instances only for built BLASes; after 8 frames blas_deferred is 0 and a row of ray queries against the TLAS (the existing `trace_row` helper pattern) returns the same hits as an uncapped `RtScene` given the same draws.
    - TLAS slots beyond this frame's instance count are cleared (instances never reference a dropped or unbuilt BLAS).
  </behavior>
  <action>In `prepare` step 2, collect unbuilt keys with their distances and call `schedule_builds` with the cap; only the returned keys are built this frame. Step 3 keeps skipping instances whose BLAS is unbuilt (now including the deferred ones) and keeps clearing slots up to `prev_instances` (research pitfall 8). Add `blas_deferred: usize` to `RtStats` (orbit_review prints `RtStats` with `{:?}`, so no harness edit). Add the GPU test to `rt/gpu_tests.rs` following its existing `rt_device()` skip pattern; set the cap through a test-only setter on `RtScene` rather than the env var (tests run in parallel).</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing --lib rt:: && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu</automated></verify>
  <done>Capped and uncapped settled images identical in the GPU test; stats correct; default build unchanged.</done>
</task>

<task type="auto">
  <name>Task 3: Measure against the 16-04a baseline</name>
  <files>.planning/phases/16-gpu-offload/16-04b-SUMMARY.md</files>
  <action>Render the RT review set with the 16-04a command into target/rt-baseline/after-04b/rt/ and compare each PNG with target/rt-baseline/rt/ (identical or within the 16-04a noise floor). The comparison is valid only for poses whose printed `blas_deferred` is 0 at capture: 17-01 measured 1100 to 1400 BLASes on the terrain poses and the hold is about 60 to 100 frames, so a cap of 8 will not drain; re-run unsettled poses with `ARC_ORBIT_FRAMES=<n>` (added by 16-04a) large enough for `blas_count / cap` plus margin and report n. Record per pose blas_deferred at the end (expect 0). Run the `flight.path` replay with `--rt all` (16-04a command, output replay_rt_04b.csv) and report gpu_as_build_ms mean, p99 and max against replay_rt_04a.csv, plus the frame-time p99, and the same with `ARC_RT_BLAS_PER_FRAME=0` (uncapped) for A/B. Run all measurements of this task with no other 16-04 GPU work active on the machine (16-04c and 16-04d run in the same wave; serialise the GPU runs). Run the build bench (`ARC_RT_BENCH=1 ... --lib rt::`) once and quote the ms per BLAS. Summary states the default cap, the measured budget and any pose that needed more frames.</action>
  <verify><automated>test -f C:/development/Ar-c_engine/.planning/phases/16-gpu-offload/16-04b-SUMMARY.md && grep -q "gpu_as_build_ms" C:/development/Ar-c_engine/.planning/phases/16-gpu-offload/16-04b-SUMMARY.md</automated></verify>
  <done>Settled images match the baseline; capped vs uncapped burst numbers recorded; default cap justified by measurement.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries
| Boundary | Description |
|----------|-------------|
| env var to backend | `ARC_RT_BLAS_PER_FRAME` parsed at scene creation |

## STRIDE Threat Register
| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-16-04b-01 | T | env parse | mitigate | parse as usize, invalid text keeps the default with a warning |
| T-16-04b-02 | D | unbounded GPU work per frame | mitigate | the cap itself; 0 (unlimited) only by explicit opt-in |
| T-16-04b-03 | T | TLAS referencing an unbuilt BLAS (wgpu validation error or UB in the experimental API) | mitigate | instances of unbuilt keys skipped; GPU test asserts it |
</threat_model>

<verification>
Gates as in 16-04a (`export CARGO_TARGET_DIR=C:/development/gate-target`): fmt check; clippy with and without `--features planetary-app/raytracing`; `cargo test -p engine-render-wgpu` and `--features raytracing`; `cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module`; `cargo test -p xtask --locked`; `cargo deny check`; check-deps; check-canary. Raster goldens unchanged.
</verification>

<success_criteria>
BLAS builds capped per frame and nearest first; deferred meshes never in the TLAS; settled images equal to the baseline; burst cost measured and below the uncapped case.
</success_criteria>

<output>
After completion, create `.planning/phases/16-gpu-offload/16-04b-SUMMARY.md`
</output>
