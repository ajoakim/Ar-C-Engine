---
phase: 16-gpu-offload
plan: 04e
type: execute
wave: 3
depends_on: [16-04b, 16-04c, 16-04d]
files_modified:
  - crates/engine-render/src/post.rs
  - crates/engine-render-wgpu/src/backend.rs
  - crates/engine-render-wgpu/src/rt/{mod.rs,scene.rs,morph.rs,gpu_tests.rs}
  - crates/engine-render-wgpu/src/shaders/rt_morph.wgsl
  - docs/architecture/adr/0029-experimental-ray-tracing.md
  - docs/limitations.md
autonomous: true
requirements: [G-04]

must_haves:
  truths:
    - "On the B580 a buffer with STORAGE | BLAS_INPUT written by a compute pass feeds a BLAS build in the same encoder and a ray query hits the written geometry (research assumption A1 settled by a GPU test, or the copy fallback is used and recorded)."
    - "With `morph_blas` in the RT mode list, morph-layout meshes are traced against positions geomorphed at the draw's blend, written per mesh by a compute kernel into a position buffer (STORAGE | BLAS_INPUT, Float32x3, stride 12); no pooled buffers. Without the token the BLAS path is unchanged (default off)."
    - "Kernel output equals the CPU formula `mix(position, morph_position, morph)` (the vertex shader's) within 1e-4 m."
    - "BLASes are rebuilt only when a mesh's blend moved more than a threshold since its last build, inside the 16-04b per-frame cap; the old BLAS stays in use until the rebuild lands."
    - "Shadow acne on the fjord and Himalaya crops is reduced versus the 16-04a baseline and versus 16-04c alone (viewed; metric: share of shadowed pixels that differ between blend-0 and morph-aware BLAS on the mid-morph pose); rebuild cost reported."
    - "Raster output with RT off is byte-identical; extra buffer usage is added only on ray-tracing devices."
  artifacts:
    - path: "crates/engine-render-wgpu/src/rt/morph.rs"
      provides: "morph position kernel wrapper, CPU twin, per-mesh position buffers"
    - path: "crates/engine-render-wgpu/src/shaders/rt_morph.wgsl"
      provides: "geomorph positions for BLAS input"
    - path: "crates/engine-render-wgpu/src/rt/gpu_tests.rs"
      provides: "same-encoder STORAGE|BLAS_INPUT test, kernel parity test, morph rebuild test"
  key_links:
    - from: "rt/scene.rs prepare"
      to: "rt/morph.rs"
      via: "for morph-layout keys whose blend changed: dispatch the kernel, then build the BLAS from the position buffer (first_vertex 0, stride 12)"
      pattern: "morph"
    - from: "backend.rs create_buffer"
      to: "wgpu::BufferUsages::STORAGE"
      via: "added to vertex buffers only inside the existing `self.rt.is_some()` branch"
      pattern: "BLAS_INPUT"
---

<objective>
Morph-aware BLAS (16-04 task 2; user decision 2026-12-04: 16-04e, last; per-mesh position buffer STORAGE | BLAS_INPUT, no pooling). Trace against the same geomorphed surface the raster draws instead of the blend-0 mesh, rebuilding BLASes when the blend moves, within the 16-04b budget.

Purpose: ADR-0029 "BLAS and raster disagree on geomorph": surfaces mid-morph sit centimetres to metres off the traced mesh, giving blotchy self-shadowing and flickering edges.
Output: kernel, CPU twin, rebuild policy, GPU tests, viewed and measured comparison, ADR-0029 and limitations updated for the whole of 16-04.
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/phases/16-gpu-offload/16-RESEARCH.md
@.planning/phases/16-gpu-offload/16-04a-SUMMARY.md
@.planning/phases/16-gpu-offload/16-04b-SUMMARY.md
@.planning/phases/16-gpu-offload/16-04c-SUMMARY.md
@.planning/phases/16-gpu-offload/16-04d-SUMMARY.md
@docs/architecture/adr/0029-experimental-ray-tracing.md
@crates/engine-render-wgpu/src/rt/scene.rs

Rules: cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/; no `unsafe`; the CPU height function stays the truth for collision (this kernel output is for tracing only, never read back for gameplay); render PNGs and view them before reporting visual results. 16-04f (pooled buffers, multi-draw-indirect) is deferred: do not pool buffers here.

<interfaces>
Morph vertex layouts (crates/engine-render/src/backend.rs): `PosNormalUvMorph` stride 60, offsets [0, 12, 24, 32, 44, 52] (position at 0, morph_position at 32); `PosNormalUvMorphColor` stride 96, position at 0, morph_position at 32. Vertex shader (lit_textured.wgsl lines 22-23 and 102): `let t = draw.params.x; let p = mix(i.pos, i.mpos, t);` with `t` = `DrawCommand::morph`.
crates/engine-render-wgpu/src/backend.rs create_buffer: `BufferUsage::Vertex => VERTEX`, `Index => INDEX`; `let usage = if self.rt.is_some() { usage | BLAS_INPUT } else { usage };`; `forget_buffer(id)` drops BLASes of a destroyed buffer.
rt/scene.rs after 16-04b: `BlasKey = (vb, ib, first_index, count)`; `BlasEntry { blas, size, stride, built }`; `schedule_builds(pending, cap)` nearest first; `RtStats { .., blas_deferred }`; `prepare(device, encoder, draws: &[&DrawCommand], buffers)`.
wgpu 30 facts (research): `ALLOW_UPDATE` is unimplemented (builds as normal), so every morph change is a full BLAS rebuild; `BlasTriangleGeometry.first_vertex` counts vertices, `vertex_stride` must be a multiple of `acceleration_structure_stride_alignment`; a compute-written buffer used as BLAS input in the same encoder gets a usage transition from wgpu-core (verified in source, not on hardware).
`RayTracingSettings::from_mode` (engine-render post.rs) parses the mode list; 16-04c added the `denoise` token there.
</interfaces>
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Settle A1 on the device, kernel and CPU twin</name>
  <files>crates/engine-render-wgpu/src/rt/{mod.rs,morph.rs,gpu_tests.rs}, crates/engine-render-wgpu/src/shaders/rt_morph.wgsl, crates/engine-render/src/post.rs</files>
  <behavior>
    - GPU test first (hardware ray-query adapter, skip on software): a compute pass writes a quad's 4 positions (Float32x3, stride 12) into a buffer created STORAGE | BLAS_INPUT; in the same encoder a BLAS is built from it and a TLAS instance set; a ray-query compute pass shooting at the written quad reports a hit at the expected distance (1e-4), and misses where the unwritten (zero) geometry would have been. If this fails, the same test with a `copy_buffer_to_buffer` into a BLAS_INPUT-only buffer must pass and the copy path becomes the design (record it).
    - Parity: for seeded `PosNormalUvMorph` and `PosNormalUvMorphColor` meshes (positions up to 5 km from the mesh origin) and blends {0, 0.37, 1}, kernel output equals the CPU twin `mix(p, mp, t)` in f32 within 1e-4 m.
    - `from_mode("all")` has `morph_blas == false`; `from_mode("all,morph_blas")` sets it.
  </behavior>
  <action>Write the device test before the kernel. rt_morph.wgsl: one invocation per vertex, reads the mesh vertex buffer as `array<u32>` (stride words = layout stride / 4, position at word 0, morph_position at word 8), `bitcast<f32>`, writes `mix(pos, mpos, t)` to `array<f32>` at 3 floats per vertex; uniforms: vertex count, stride words, t; clamp the index to the vertex count. rt/morph.rs: pipeline, per-call bind group, CPU twin `morph_positions(bytes, layout, t) -> Vec<[f32; 3]>`, and `fn dispatch(encoder, src: &Buffer, dst: &Buffer, layout, vertex_count, t)`. `RayTracingSettings::morph_blas: bool` (default false, token `morph_blas`, not in `all`).</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing --lib rt:: -- --nocapture && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render</automated></verify>
  <done>A1 settled on the B580 (direct or copy path, recorded); parity within 1e-4 m; token parsed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Morph-aware BLAS with rebuild policy inside the budget</name>
  <files>crates/engine-render-wgpu/src/rt/scene.rs, crates/engine-render-wgpu/src/backend.rs, crates/engine-render-wgpu/src/rt/gpu_tests.rs</files>
  <behavior>
    - A morph-layout mesh drawn at blend 0.6 with `morph_blas` on is traced at the blend-0.6 surface: a ray aimed at the mid-morph height hits within 1e-3 m of the CPU-formula surface (and misses the blend-0 surface by the expected offset).
    - Blend changes below the threshold (default 0.05) do not rebuild; above it, the mesh is queued and rebuilt through `schedule_builds` with new builds and rebuilds sharing the cap; the old BLAS stays in the TLAS until the rebuild is recorded.
    - Destroying the vertex buffer drops its position buffer and BLASes (`forget_buffer`).
    - Without the token, keys, builds and images are unchanged (existing RT tests and the 16-04b tests pass as they are).
  </behavior>
  <action>backend.rs: inside the existing `self.rt.is_some()` branch, vertex buffers also get `STORAGE` (index buffers unchanged); nothing changes on raster devices. scene.rs: per vertex buffer of a morph layout (`PosNormalUvMorph`, `PosNormalUvMorphColor`) keep an optional position buffer (`STORAGE | BLAS_INPUT`, 12 bytes per vertex) and the blend it was last written at. When `morph_blas` is on (pass the flag into `prepare` from the backend's post settings): a key whose layout is a morph layout builds from the position buffer (`vertex_stride` 12, `first_vertex` 0, Float32x3), and is queued for a rebuild when `|draw.morph - built_morph| > threshold`; pieces sharing one vertex buffer (different index ranges of the shared index buffers) share the position buffer and are rebuilt together; the kernel dispatch is recorded just before the BLAS build of that frame, inside the 16-04a AS bracket so gpu_as_build_ms includes it. Rebuilds go through `schedule_builds` with their distance; count them in a new `RtStats::blas_rebuilt`. Without the flag keep the current key/stride path untouched.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu</automated></verify>
  <done>Morph-aware hits match the formula; rebuilds thresholded and capped; default path and goldens unchanged.</done>
</task>

<task type="auto">
  <name>Task 3: Measure, view, update ADR-0029 and limitations for 16-04</name>
  <files>docs/architecture/adr/0029-experimental-ray-tracing.md, docs/limitations.md, .planning/phases/16-gpu-offload/16-04e-SUMMARY.md</files>
  <action>Render the RT review set with `ARC_ORBIT_RT=all,morph_blas` and `ARC_ORBIT_RT=all,denoise,morph_blas` (plus `ARC_ORBIT_RT_CASTERS=1` for a third run if 16-04d recommended it) into target/rt-baseline/after-04e/. On the mid-morph pose named in 16-04a-SUMMARY and on `rt_himalaya_lowsun`: compute the share of shadowed pixels (sun visibility below one half, read from a debug render or inferred from the lit image as 17-01 did) that differ between baseline (blend-0) and morph-aware, crop the acne regions, view them (Read the PNGs) and state what is fixed and what remains. Report per pose blas_rebuilt per frame, gpu_as_build_ms (minimum of 15 and, from the flight.path replay with `--rt all,morph_blas`, mean/p99/max) and GPU memory (gpu allocated bytes; position buffers add 12 bytes per vertex). Update ADR-0029: Consequences lines for geomorph (16-04e), noise (16-04c), AS budget (16-04b) and caster selection (16-04d addendum already there) with measured numbers, and the Recommendation (which flags could become RT defaults; 16-04f pooled buffers and multi-draw remain deferred). Update docs/limitations.md the same way (concise).</action>
  <verify><automated>grep -q "morph_blas" C:/development/Ar-c_engine/docs/architecture/adr/0029-experimental-ray-tracing.md && test -f C:/development/Ar-c_engine/.planning/phases/16-gpu-offload/16-04e-SUMMARY.md</automated></verify>
  <done>Viewed before/after crops, metric, rebuild cost and memory recorded; ADR-0029 and limitations reflect 16-04a..e.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries
| Boundary | Description |
|----------|-------------|
| compute kernel indexing of vertex buffers | stride and count from the CPU, buffer contents from mesh uploads |
| experimental wgpu RT API | possible UB reachable from safe code (ADR-0029) |

## STRIDE Threat Register
| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-16-04e-01 | T | rt_morph.wgsl reads/writes | mitigate | invocation index clamped to vertex count; dst sized 12 * vertex_count; src size checked against stride * count on the CPU before dispatch |
| T-16-04e-02 | D | rebuild storm when many blends change | mitigate | threshold plus the 16-04b cap; stale BLAS kept |
| T-16-04e-03 | E | experimental API surface | accept | no new RT API beyond BLAS build from a buffer (already used); A1 tested on the device first; `unsafe` unchanged |
</threat_model>

<verification>
Gates as in 16-04a (`export CARGO_TARGET_DIR=C:/development/gate-target`): fmt check; clippy with and without `--features planetary-app/raytracing`; `cargo test -p engine-render -p engine-sdk`; `cargo test -p engine-render-wgpu` and `--features raytracing`; `cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module`; `cargo test -p xtask --locked`; `cargo deny check`; check-deps; check-canary. Raster goldens unchanged.
</verification>

<success_criteria>
Same-encoder BLAS input settled on the device; morph-aware BLAS matches the raster surface within tolerance, off by default, rebuilt within budget; acne reduction viewed and measured; ADR-0029 updated for all of 16-04.
</success_criteria>

<output>
After completion, create `.planning/phases/16-gpu-offload/16-04e-SUMMARY.md`
</output>
