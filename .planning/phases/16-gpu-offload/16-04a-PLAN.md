---
phase: 16-gpu-offload
plan: 04a
type: execute
wave: 1
depends_on: []
files_modified:
  - crates/engine-render/src/backend.rs
  - crates/engine-render-wgpu/src/{backend.rs,post.rs,rt/scene.rs}
  - extensions/planetary/planetary-app/src/telemetry.rs
  - extensions/planetary/planetary-app/tests/{telemetry.rs,orbit_review.rs}
autonomous: true
requirements: [G-04]

must_haves:
  truths:
    - "A baseline of the RT review set (defined below) exists from unmodified master: PNGs in target/rt-baseline/{raster,rt,rt-cull}/ and a per-pose table in 16-04a-SUMMARY.md (rt_ms, sky_ms, glare_ms, blas_count, blas_built, instances, triangles_total, drawn cells, GPU bytes), so 16-04b..e compare against numbers taken before any 16-04 change."
    - "GpuPassTimings carries glare_ms, rt_ms, as_build_ms (one bracket around the BLAS and TLAS build) and denoise_ms; each reads 0 when its pass did not run."
    - "The perf CSV gains gpu_glare_ms, gpu_rt_ms, gpu_as_build_ms, gpu_denoise_ms appended after the last existing column; every existing column keeps its position and meaning (gpu_total_ms still sums only the six original passes)."
    - "Telemetry changes no pixel: raster renders of the RT review set are byte-identical to the master baseline, RT renders are identical or within the master-vs-master noise floor recorded in Task 1."
  artifacts:
    - path: "crates/engine-render/src/backend.rs"
      provides: "GpuPassTimings with glare_ms, rt_ms, as_build_ms, denoise_ms"
      contains: "as_build_ms"
    - path: "extensions/planetary/planetary-app/src/telemetry.rs"
      provides: "four appended CSV columns"
      contains: "gpu_as_build_ms"
    - path: ".planning/phases/16-gpu-offload/16-04a-SUMMARY.md"
      provides: "the RT review set definition, run commands and the baseline table"
  key_links:
    - from: "crates/engine-render-wgpu/src/backend.rs"
      to: "RtScene::prepare"
      via: "empty compute passes with timestamp_writes before and after the call (scene ring slots 4 and 5, tag bit 2)"
      pattern: "as-build"
    - from: "crates/engine-render-wgpu/src/backend.rs (fn timings)"
      to: "PostChain::poll_timings"
      via: "glare_ms, rt_ms, denoise_ms copied into GpuPassTimings"
      pattern: "rt_ms"
---

<objective>
Telemetry and baseline for the G-04 work (user decision 2026-12-04: telemetry first). Capture before-numbers and images of the RT review set from unmodified master, then add per-pass GPU ms for the RT trace, glare, the acceleration structure build (one bracket around BLAS plus TLAS) and the denoise pass to `GpuPassTimings` and the perf CSV (appended columns only), and prove the telemetry changes no pixel.

Purpose: 16-04b..e are judged by before/after numbers; without this plan the AS build sits in no timed span and `rt_ms`/`glare_ms` never reach the CSV.
Output: the baseline directory and table, the timing fields and columns, a narrowed `RtScene::prepare` signature (seam for 16-04d).
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/phases/16-gpu-offload/16-RESEARCH.md
@.planning/phases/16-gpu-offload/16-01-SUMMARY.md
@.planning/phases/17-ray-tracing-spike/17-01-SUMMARY.md
@docs/architecture/adr/0029-experimental-ray-tracing.md

Rules: cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/; no `unsafe` (the only allow stays in `rt/optin.rs`); no new wall-clock (`Instant`) use in `tests/orbit_review.rs` (two `sdk_only` tests already fail on master because of it: `no_wall_clock_in_planetary_crates`, `wall_clock_only_in_telemetry_module`; skip them by name in gates).

## RT review set (defined here, referenced by 16-04b..e)

"rt18" in 17-01 is the name of a scratchpad folder, not 18 poses. The review set is the eight views of the 17-01 sheets plus one orbit control, all from `extensions/planetary/planetary-app/tests/orbit_review.rs`:

```
RT_SET=rt_himalaya_lowsun,rt_alps_lowsun,rt_andes_lowsun,rt_fjord_8km,rt_terminator_himalaya,rt_coast_norway_150m,coast_bahamas,bahamas_oblique,orbit_disc_africa
```

- Terrain shadow poses: `rt_himalaya_lowsun` (9 km), `rt_alps_lowsun` (20 km), `rt_andes_lowsun` (20 km), `rt_fjord_8km`.
- Mixed: `rt_terminator_himalaya` (900 km), `rt_coast_norway_150m` (reflections), `coast_bahamas` (300 m), `bahamas_oblique` (400 km); `orbit_disc_africa` (9000 km) is the orbit control (17-01 measured "orbit disc 9000 km").
- Acne crops (16-04c, 16-04e): `rt_fjord_8km` and `rt_himalaya_lowsun` (blotchy shadows in 17-01). Mid-morph reference for 16-04e: `rt_fjord_8km` (record `morph_mean` for it from the replay CSV or the app's morph report; if its cells are not mid-morph, pick the RT-set pose with the highest share of cells with 0.2 < morph < 0.8 and record the choice).
- Moving reference (16-04c ghosting): `flight.path` replay (repo root, untracked) with `--rt all`.

Fixed run configuration (all numbers and images): 1920x1080 (`ARC_ORBIT_SIZE=1920x1080`, also for the square disc pose, as 17-01 measured), `ARC_ORBIT_RT=all`, timings are the minimum over 15 frames (the harness loop), dataset pack `C:/development/Ar-c_engine/target/earth/gebco-l6s` given as an absolute path (`target/earth/` and `flight.path` are untracked and do not exist in a separate worktree), Arc B580 Vulkan. GPU measurements (pose timings, replays) run with no other GPU-heavy 16-04 work active on the machine: 16-02 saw 10 to 30 percent run-to-run variance from other GPU clients. Pose render command (bash; ARC_ORBIT_DIR must be absolute because cargo runs tests in the package directory):

```
mkdir -p C:/development/Ar-c_engine/target/rt-baseline/rt
CARGO_TARGET_DIR=C:/development/gate-target ARC_ORBIT_DIR=C:/development/Ar-c_engine/target/rt-baseline/rt \
ARC_ORBIT_SIZE=1920x1080 ARC_ORBIT_RT=all ARC_ORBIT_ONLY=$RT_SET ARC_ORBIT_PACK=C:/development/Ar-c_engine/target/earth/gebco-l6s \
cargo test --release -p planetary-app --features raytracing --test orbit_review orbit_review -- --ignored --nocapture --exact
```
Variants: `raster/` (ARC_ORBIT_RT unset), `rt-cull/` (ARC_ORBIT_RT=all plus `ARC_ORBIT_RT_CULL=1`: RT with frustum culling on, the case 16-04d fixes).

<interfaces>
From crates/engine-render/src/backend.rs (today):
```rust
pub struct GpuPassTimings { pub scene_ms: f64, pub sky_ms: f64, pub bloom_ms: f64, pub composite_ms: f64, pub clouds_ms: f64, pub cull_ms: f64 }
impl GpuPassTimings { pub fn total_ms(&self) -> f64 /* sum of the six */ }
pub struct BackendTimings { ..., pub gpu: Option<GpuPassTimings> }
```
Only one `GpuPassTimings { .. }` literal exists: engine-render-wgpu/src/backend.rs around line 1302 (fn timings).

From crates/engine-render-wgpu/src/post.rs: `const TS_COUNT: u32 = 12;` stamps sky 0/1, bloom 2/3 (tag 1), composite 4/5, clouds 6/7 (tag 2), glare 8/9 (tag 4), rt 10/11 (tag 8). `PostTimings { sky_ms, bloom_ms, composite_ms, clouds_ms, glare_ms, rt_ms }`, `poll_timings()` decodes by tag; tag assembled near line 1317.

From crates/engine-render-wgpu/src/backend.rs: `scene_ts = TsRing::new(&device, &queue, "scene", 4)` (scene 0/1, cull 2/3, tag bit 1 = cull); `scene_slot = self.scene_ts.as_mut().and_then(TsRing::begin_frame)`; `t.finish(i, u32::from(cull_active), &mut encoder)`; the RT build is `rt.scene.prepare(&self.device, &mut encoder, packet, &self.buffers)` inside the post block (around line 1063).

From crates/engine-render-wgpu/src/rt/scene.rs:
```rust
pub(crate) fn prepare(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, packet: &FramePacket, buffers: &HashMap<BufferId, wgpu::Buffer>) -> bool
// collects: packet.passes.iter().flat_map(|p| p.draws.iter()).filter(|d| casts(d.mesh.layout) && d.mesh.vertex_count >= 3)
```

From extensions/planetary/planetary-app/src/telemetry.rs: `csv_header()` is one literal string ending `...,ds_resident_bytes,ds_missing_lookups`; `csv_row` writes `gpu_cull_ms` from `b.gpu.map_or(0.0, |g| g.cull_ms)`; `csv_columns()` counts; `tests/telemetry.rs` checks the header.
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Baseline from unmodified master</name>
  <files>target/rt-baseline/ (untracked, not committed), .planning/phases/16-gpu-offload/16-04a-SUMMARY.md (draft table)</files>
  <action>Before editing any source, confirm `git status` shows no source edits under crates/ or extensions/ and record `git rev-parse HEAD`. Render the RT review set three times with the commands in the context: `raster/`, `rt/`, `rt-cull/`. From the harness output record per pose: the `rt {RtStats}` line (blas_count, blas_built, instances, tlas_capacity, triangles_total, record_ms), the post timings (minimum over 15 frames: sky_ms, clouds_ms, rt_ms, bloom_ms; glare_ms as printed), GPU allocated bytes and "drawn cells". Save the raw stdout of each run as target/rt-baseline/{raster,rt,rt-cull}.log. Render rt/ a second time into target/rt-baseline/rt-repeat/ and `cmp` it with rt/: if master itself is not byte-reproducible with RT on, record the per-pose master-vs-master difference (a scratchpad Python/Pillow script: mean abs diff and count of pixels over 2/255) as the noise floor that later plans compare against. Then record the replay baseline (windowed, autonomous): `CARGO_TARGET_DIR=C:/development/gate-target cargo run --release -p planetary-app --features raytracing --example planetary_flight -- --dataset C:/development/Ar-c_engine/target/earth/gebco-l6s --replay-path C:/development/Ar-c_engine/flight.path --replay-step 0.016667 --present-mode fifo --rt all --perf-log target/rt-baseline/replay_rt_master.csv` (check `--help` for the exact value syntax of `--rt` and `--perf-log` first; do not use `immediate`, 16-01 found it invalid as a benchmark). View at least the rt/ images of `rt_fjord_8km`, `rt_himalaya_lowsun` and `rt_coast_norway_150m` (Read the PNGs) and note the acne and the dashed shoreline line they show; these are the "before" crops. Pick and record the mid-morph pose per the context rule.</action>
  <verify><automated>ls C:/development/Ar-c_engine/target/rt-baseline/rt/*.png | wc -l   # expect 9, same for raster/ and rt-cull/</automated></verify>
  <done>27 PNGs and three logs exist from the recorded master commit, the replay CSV exists, the draft table lists every pose with the fields above, the mid-morph pose is named.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: AS build bracket, glare/rt/denoise into GpuPassTimings, CSV columns</name>
  <files>crates/engine-render/src/backend.rs, crates/engine-render-wgpu/src/backend.rs, crates/engine-render-wgpu/src/post.rs, crates/engine-render-wgpu/src/rt/scene.rs, extensions/planetary/planetary-app/src/telemetry.rs, extensions/planetary/planetary-app/tests/telemetry.rs</files>
  <behavior>
    - Header test: `csv_header()` starts with the exact master header (copy the current literal into the test as the expected prefix) and ends with `,gpu_glare_ms,gpu_rt_ms,gpu_as_build_ms,gpu_denoise_ms`; `csv_columns()` equals the field count of `csv_row` for a default sample.
    - `GpuPassTimings::total_ms()` of a value with only the new fields set is 0 (column meaning of gpu_total_ms unchanged).
    - A `FrameSample` whose backend timings have `gpu: None` writes 0.000 in the four new columns.
  </behavior>
  <action>(a) engine-render: add `glare_ms`, `rt_ms`, `as_build_ms`, `denoise_ms` (f64, doc: "0 when the pass did not run") to `GpuPassTimings`; leave `total_ms()` summing only the six original fields and say so in its doc comment (keeps `gpu_total_ms`). (b) post.rs: `TS_COUNT` 12 to 14, stamps 12/13 for a denoise pass with tag bit 16, `PostTimings::denoise_ms` decoded like the others (`if r.tag & 16 != 0 { ms(12, 13) } else { 0.0 }`); nothing records stamps 12/13 yet, so it reads 0 until 16-04c adds the pass (same convention as `cull_ms`). (c) Bracket, one span for BLAS plus TLAS per the user decision (the research's separate BLAS/TLAS columns would need the single `build_acceleration_structures` call split; not done): scene ring size 4 to 6; immediately before `rt.scene.prepare(..)` record an empty compute pass labelled `as-build-begin` with `timestamp_writes: Some(ComputePassTimestampWrites { query_set, beginning_of_pass_write_index: Some(4), end_of_pass_write_index: None })`, and after it an empty pass `as-build-end` writing index 5 at end of pass; only when the scene ring and slot exist and ray tracing is wanted. Pass tag bit 2 in `t.finish(i, u32::from(cull_active) | (u32::from(as_timed) << 1), ..)` and decode `as_build_ms = ticks_ms(.., 4, 5, ..)` when `r.tag & 2 != 0` in `fn timings`. Use empty passes, not `CommandEncoder::write_timestamp` (needs TIMESTAMP_QUERY_INSIDE_ENCODERS, unverified; research A2). Check how `TsRing::finish` resolves the set so slots 4/5 are resolved even when cull (2/3) did not run; if unwritten slots break the resolve, write the unused pairs the way the cull path already handles them. (d) `fn timings`: copy `glare_ms`, `rt_ms`, `denoise_ms` from the polled `PostTimings` into `GpuPassTimings`. (e) Seam for 16-04d: change `RtScene::prepare` to take `draws: &[&DrawCommand]` instead of `packet: &FramePacket`; move the existing collection (`packet.passes...flat_map(draws)` plus the `casts`/vertex_count filter) to the call site in backend.rs unchanged, so behaviour and instance order are identical. (f) telemetry.rs: append the four column names after `ds_missing_lookups` and the four values (`{:.3}`, from `b.gpu`, 0 when `None`) at the end of `csv_row`; never reorder existing columns.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app --test telemetry && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing && CARGO_TARGET_DIR=C:/development/gate-target cargo clippy --workspace --all-targets --features planetary-app/raytracing -- -D warnings</automated></verify>
  <done>Header prefix test passes, column count matches, RT GPU tests (incl. "off equals raster") pass with the bracket, clippy clean with and without raytracing.</done>
</task>

<task type="auto">
  <name>Task 3: Re-run, prove pixel identity, fill the table</name>
  <files>extensions/planetary/planetary-app/tests/orbit_review.rs, .planning/phases/16-gpu-offload/16-04a-SUMMARY.md</files>
  <action>In the existing `want_rt` 15-frame minimum loop of orbit_review.rs also take `rt.backend_mut().timings().gpu` each frame and keep the minimum of `as_build_ms`, `glare_ms`, `rt_ms`, `denoise_ms`; print them on the existing `rt ...` line (no `Instant`). `TsRing::collect` keeps the newest readback, so calling `timings()` after `post_timings()` in the same iteration is safe (the latter waits, the former polls). Also add `ARC_ORBIT_FRAMES=<n>` (documented in the header list): a minimum number of held frames replacing the pose's `frames` in the existing hold loop, so 16-04b can hold poses until a capped BLAS queue has drained (this file belongs to 16-04d in wave 2, so the override is added here). Re-render the RT review set into target/rt-baseline/after-04a/{raster,rt} with the Task 1 commands and compare every PNG with the master baseline byte for byte (`cmp`); any difference beyond the master-vs-master noise floor of Task 1 (zero for raster, which must be byte-identical) is a bug in this plan (telemetry must not change pixels), fix it before continuing. Re-run the replay into target/rt-baseline/replay_rt_04a.csv and check the four new columns are non-zero where expected (gpu_rt_ms and gpu_as_build_ms > 0 with --rt; gpu_denoise_ms 0). Write 16-04a-SUMMARY.md: master commit, machine, the RT_SET string and run commands (copied from this plan), the per-pose table (master numbers plus the new as_build_ms column from the after-04a run), replay means/p99 of the new columns, the mid-morph pose choice, the viewed "before" observations, and the statement that later plans compare against target/rt-baseline/ (untracked; regenerate from the recorded commit if lost).</action>
  <verify><automated>for f in C:/development/Ar-c_engine/target/rt-baseline/raster/*.png; do cmp "$f" "C:/development/Ar-c_engine/target/rt-baseline/after-04a/raster/$(basename $f)" || exit 1; done; echo raster identical</automated></verify>
  <done>Raster PNGs identical; RT PNGs identical or within the recorded master noise floor; SUMMARY holds the definition, commands and table that 16-04b..e cite.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries
| Boundary | Description |
|----------|-------------|
| GPU timestamp readback to CPU | values decoded from a mapped buffer |
| CLI path args to the CSV writer | existing `--perf-log` path handling |

## STRIDE Threat Register
| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-16-04a-01 | T | timestamp decode (`ticks_ms`) | mitigate | reuse `ticks_ms`/`TsRing` unchanged; stamps outside the set size cannot be written because the set size is raised with the indices (6 scene, 14 post) |
| T-16-04a-02 | R | CSV column meaning drift | mitigate | header prefix test pins every existing column; `total_ms` unchanged |
| T-16-04a-03 | E | unsafe surface | accept | no `unsafe` added; `rt/optin.rs` untouched |
</threat_model>

<verification>
Gates (bash, `export CARGO_TARGET_DIR=C:/development/gate-target`): `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo clippy --workspace --all-targets --features planetary-app/raytracing -- -D warnings`; `cargo test -p engine-render -p engine-sdk`; `cargo test -p engine-render-wgpu` and `--features raytracing`; `cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module`; `cargo test -p xtask --locked`; `cargo deny check`; `cargo run --locked -p xtask -- check-deps`; `cargo run --locked -p xtask -- check-canary`. Raster golden tests unchanged (they run in `cargo test -p engine-render-wgpu`).
</verification>

<success_criteria>
Baseline captured from master before any edit; four GPU ms fields and CSV columns appended; images after the change byte-identical to the baseline; RT review set and commands recorded for the following plans.
</success_criteria>

<output>
After completion, create `.planning/phases/16-gpu-offload/16-04a-SUMMARY.md`
</output>
