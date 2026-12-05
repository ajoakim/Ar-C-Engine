---
phase: 16-gpu-offload
plan: 04d
type: execute
wave: 2
depends_on: [16-04a]
files_modified:
  - crates/engine-render/src/{scene.rs,graph.rs,backend.rs}
  - crates/engine-render/tests/null_backend.rs
  - crates/engine-render-wgpu/src/backend.rs
  - crates/engine-render-wgpu/tests/{atmosphere_gpu.rs,gpu_lit.rs,gpu_smoke.rs,image_diff.rs,post_gpu.rs,rt_gpu.rs}
  - extensions/planetary/planetary-core/src/lod/{caster.rs,mod.rs}
  - extensions/planetary/planetary-terrain/src/system.rs
  - extensions/planetary/planetary-app/src/lib.rs
  - extensions/planetary/planetary-app/examples/planetary_flight.rs
  - extensions/planetary/planetary-app/tests/{orbit_review.rs,atmosphere_ring.rs,terrain_relief.rs}
  - docs/architecture/adr/0029-experimental-ray-tracing.md
autonomous: true
requirements: [G-04]

must_haves:
  truths:
    - "An app can mark a render item as RT-only (`RenderItem::with_rt_only()`); such items reach the TLAS but are never rasterised. Core and SDK carry only this generic list; no light, horizon or planet math enters engine-render (ADR-0029 addendum)."
    - "With `--rt ... --rt-casters` (`ARC_ORBIT_RT_CASTERS=1`) the planetary app keeps frustum culling on: raster draws equal the culled set and out-of-view cells inside the light-swept view volume are submitted RT-only. Default stays as today (RT turns frustum culling off) until the numbers justify switching."
    - "The caster test never drops a cell whose shadow can fall into the view frustum within the reach (brute-force test on seeded frusta, sun and moon directions), with the false-keep rate reported."
    - "On the RT review set, `--rt-casters` renders within the stated tolerance of the 16-04a RT baseline (frustum culling off), shadows from off-screen ridges present (viewed), with fewer raster draws and TLAS instances than the baseline; numbers reported per pose."
    - "With RT off, raster output is byte-identical (goldens unchanged); a packet without RT-only items is the same packet as before."
  artifacts:
    - path: "crates/engine-render/src/backend.rs"
      provides: "FramePacket::rt_only_draws"
      contains: "rt_only_draws"
    - path: "extensions/planetary/planetary-core/src/lod/caster.rs"
      provides: "caster_frustum: frustum planes relaxed along the light directions, brute-force tests"
      exports: ["caster_frustum", "caster_reach_m"]
    - path: "docs/architecture/adr/0029-experimental-ray-tracing.md"
      provides: "addendum: no GPU-driven TLAS in wgpu 30, CPU caster selection, generic RT-only draw list"
      contains: "Addendum"
  key_links:
    - from: "planetary-terrain system.rs item loop"
      to: "scene.items (RenderItem::with_rt_only)"
      via: "cells failing the strict raster frustum or horizon test but passing the caster frustum are pushed RT-only instead of culled"
      pattern: "with_rt_only"
    - from: "engine-render graph.rs build_frame_packet"
      to: "FramePacket::rt_only_draws"
      via: "RenderScene::rt_only draws converted like pass draws"
      pattern: "rt_only_draws"
    - from: "engine-render-wgpu backend.rs (RT prepare call site)"
      to: "RtScene::prepare(draws)"
      via: "pass draws chained with packet.rt_only_draws, same casts filter"
      pattern: "rt_only_draws"
---

<objective>
Caster-aware selection on the CPU (16-04 task 1; user decision 2026-12-04: NOT a GPU kernel set; a generic RT-only draw list in the packet; the planetary extension owns the light-volume sweep; ADR-0029 addendum). Today ray tracing turns frustum culling off (900 cells instead of 250 to 700) so off-screen ridges can cast shadows. Replace that with: raster draws stay frustum culled, cells whose shadows can reach the view go to the acceleration structure only.

Purpose: wgpu 30's safe API has no GPU-driven TLAS build (TLAS instances are CPU data, research), so a GPU caster set would arrive frames late; the CPU selector already runs.
Output: generic RT-only list (engine-render, engine-render-wgpu), the caster frustum in planetary-core, the terrain partition, flags, numbers, ADR addendum.
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/phases/16-gpu-offload/16-RESEARCH.md
@.planning/phases/16-gpu-offload/16-04a-SUMMARY.md
@docs/architecture/adr/0029-experimental-ray-tracing.md
@docs/architecture/adr/0028-gpu-compute-framework.md

Rules: cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/; no `unsafe`; engine core planet-agnostic (no light-direction, horizon or planet math in engine-render or engine-sdk; research anti-pattern); no new wall-clock use in `tests/orbit_review.rs`. File ownership in wave 2: 16-04b owns `rt/scene.rs` (so this plan adds the RT-only draws at the `prepare` call site in backend.rs, the seam 16-04a created), 16-04c owns `engine-render/src/post.rs`, `engine-sdk/src/runtime.rs` and the denoiser files. Fix every `FramePacket { .. }` literal by adding `..Default::default()` (not a new field line), so parallel plans' new tests keep compiling; find them all with `cargo check --workspace --all-targets --features planetary-app/raytracing`.

<interfaces>
crates/engine-render/src/scene.rs:
```rust
pub struct RenderItem { pub mesh: MeshHandle, pub position: WorldPos, pub rotation: Quat, pub scale: Vec3, pub material: MaterialId, pub morph: f32 }
impl RenderItem { pub fn new(mesh, position) -> Self; pub fn with_material(..); pub fn with_morph(self, morph: f32) -> Self }
pub struct DrawItem { pub mesh, pub model: Mat4, pub normal: Mat3, pub material: Material, pub morph: f32 }
#[derive(Default)] pub struct RenderScene { pub frame_index, pub view_proj: Mat4, pub light, pub fog, pub draws: Vec<DrawItem> }
pub fn extract(frames, camera, aspect, items: &[RenderItem], frame_index, materials, light) -> Result<RenderScene, _>  // literal at line ~123
```
crates/engine-render/src/graph.rs `build_frame_packet(&self, scene: &RenderScene, pipelines, clear_color) -> Result<FramePacket, _>` converts `scene.draws` to `DrawCommand` per pass (literal `FramePacket { frame_index, light, fog, passes }` at line ~259; `RenderScene { .. }` literals in its tests at ~372 and ~518).
crates/engine-render/src/backend.rs: `#[derive(Default)] pub struct FramePacket { pub frame_index: u64, pub light, pub fog, pub passes: Vec<PassPacket> }`.
crates/engine-render-wgpu/src/backend.rs after 16-04a: the RT block collects `packet.passes.iter().flat_map(|p| p.draws.iter()).filter(casts && vertex_count >= 3)` into `Vec<&DrawCommand>` and calls `rt.scene.prepare(&self.device, &mut encoder, &draws, &self.buffers)` between the `as-build-begin/end` stamps.
extensions/planetary/planetary-core/src/lod/model.rs: `pub struct View { pub eye: DVec3, pub proj_scale: f64, pub frustum: Option<[[f64; 4]; 6]> }` (inward normals, inside when `a x + b y + c z + d >= 0`), `View::with_frustum(planes)`.
extensions/planetary/planetary-terrain/src/system.rs item loop (~line 1511): `horizon_visible(radius, view.eye, &fp, h.range, occluder) && (eye_in_cone(view.eye, &fp) || frustum_visible(view, &cell_bound(radius, &fp, h.range)))`; culled leaves `continue`; pushed items `scene.items.push(RenderItem::new(mesh, position).with_material(..).with_morph(..))`; `MAX_DRAWS_PER_FRAME` budget.
extensions/planetary/planetary-app/src/lib.rs ~1257: when `frustum_culling` the selection view is `view.with_frustum(cam.frustum_planes(aspect, near))`; `AppSettings::frustum_culling` (default true), `AppSettings::ray_tracing`.
planetary_flight.rs:718 and orbit_review.rs:321 set `frustum_culling = false` when RT is on (orbit_review unless `ARC_ORBIT_RT_CULL=1`).
</interfaces>

Caster frustum math (record in caster.rs docs): a caster at p shadows receivers q = p - s*L for s in [0, reach], L the unit direction toward the light. For a frustum plane (n, d), q inside means n.q + d >= 0, so n.p + d >= s (n.L) >= min(0, reach (n.L)). The relaxed plane `d' = d + reach * max(0, -(n.L))` therefore keeps every caster whose shadow segment can enter the frustum (conservative; loose at the corners). For sun and moon both, add both terms (still a superset of each). Casters skip the eye-horizon test (a ridge beyond the horizon can shadow visible slopes with the sun behind it).
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Generic RT-only draw list (core, backend)</name>
  <files>crates/engine-render/src/{scene.rs,graph.rs,backend.rs}, crates/engine-render-wgpu/src/backend.rs, crates/engine-render/tests/null_backend.rs, crates/engine-render-wgpu/tests/{atmosphere_gpu.rs,gpu_lit.rs,gpu_smoke.rs,image_diff.rs,post_gpu.rs,rt_gpu.rs}, extensions/planetary/planetary-app/tests/{atmosphere_ring.rs,terrain_relief.rs}</files>
  <behavior>
    - extract: items flagged RT-only land in `RenderScene::rt_only` with the same camera-relative model matrix as a normal draw would get; unflagged items in `draws` unchanged and in the same order.
    - build_frame_packet: `rt_only_draws` holds one `DrawCommand` per RT-only item (pipeline from its layout, mvp computed the same way); passes' draws unchanged; a scene without RT-only items gives a packet equal to the pre-plan packet plus an empty list.
    - GPU test in rt_gpu.rs (hardware, skip on software): a plate submitted only as an RT-only draw over a sphere drawn normally: the shadow appears with RT shadows on, the plate itself is absent from the image (pixels where it would be rasterised show the sphere/background), and with RT off the image equals the image of the sphere alone.
  </behavior>
  <action>Add `rt_only: bool` to `RenderItem` (default false in `new`) and `with_rt_only(self) -> Self`; `RenderScene::rt_only: Vec<DrawItem>` filled by `extract`; `FramePacket::rt_only_draws: Vec<DrawCommand>` filled by `build_frame_packet`. Packet validation (wherever `submit` validates pipelines and buffers of draws) must cover `rt_only_draws` too. In engine-render-wgpu backend.rs chain `packet.rt_only_draws` after the pass draws in the RT collection (same `casts`/vertex-count filter); the raster loop is untouched, so RT-only draws are never rasterised and with RT off they are ignored. Fix all `FramePacket` and `RenderScene` literals with `..Default::default()`. The null backend records the packet as is.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render -p engine-sdk && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing --test rt_gpu</automated></verify>
  <done>RT-only list flows item to TLAS, never to raster; goldens unchanged; all literal sites compile.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Caster frustum and terrain partition (planetary)</name>
  <files>extensions/planetary/planetary-core/src/lod/{caster.rs,mod.rs}, extensions/planetary/planetary-terrain/src/system.rs</files>
  <behavior>
    - Brute force (seeded, 200 frusta from random eyes 50 m to 2000 km above a 6.371e6 m sphere, random sun and moon directions, reach 1 to 300 km): for random receivers q inside the strict frustum and s in [0, reach], the caster p = q + s*L passes `caster_frustum` in every case (zero misses); report the false-keep fraction of random points in a box around the frustum.
    - Sphere-bound version: a cell bound (centre, radius) whose swept capsule intersects the frustum is kept.
    - `caster_reach_m(relief_m, sun_elevation_rad)` = relief / tan(max(elevation, 2 degrees)) clamped to [2 km, 300 km]; monotone in both arguments.
    - No light (sun and moon below the horizon of the whole view, empty light list) returns the strict planes.
  </behavior>
  <action>planetary-core `lod/caster.rs`: `pub fn caster_frustum(planes: &[[f64; 4]; 6], to_lights: &[DVec3], reach_m: f64) -> [[f64; 4]; 6]` per the math in the context, and `pub fn caster_reach_m(relief_m: f64, elevation_rad: f64) -> f64`; re-export from `lod/mod.rs`. planetary-terrain system.rs: add `TerrainSystem::set_raster_frustum(Option<[[f64; 4]; 6]>)`. When it is set, the selection view's frustum is the caster frustum (set by the app), and in the item loop a leaf that fails the strict raster test (horizon or strict frustum) but passes `frustum_visible` against the caster planes (the selection view `last_view` already carries them; build the strict test as `frustum_visible(&View { frustum: Some(strict), ..*view }, &bound)` with `frustum_visible`/`cell_bound` from `planetary-core/src/lod/cull.rs`) is pushed with `.with_rt_only()` instead of being culled (count it in a new report field `rt_only_items`); leaves passing the strict test are pushed exactly as today. Keep `MAX_DRAWS_PER_FRAME` for raster items; cap RT-only items separately at the same value and log once when the cap is hit. When `set_raster_frustum(None)` (default) nothing changes.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-core lod::caster && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-terrain</automated></verify>
  <done>Zero misses in the brute-force test, false-keep fraction printed; terrain unchanged with no raster frustum set.</done>
</task>

<task type="auto">
  <name>Task 3: Flags, measurement on the RT set, ADR-0029 addendum</name>
  <files>extensions/planetary/planetary-app/src/lib.rs, extensions/planetary/planetary-app/examples/planetary_flight.rs, extensions/planetary/planetary-app/tests/orbit_review.rs, docs/architecture/adr/0029-experimental-ray-tracing.md</files>
  <action>`AppSettings::rt_casters: bool` (default false). When `ray_tracing.is_some() && rt_casters && frustum_culling`: build the strict planes as today, the light directions from the app's current sun (and moon when moon shadows are traced and the moon is up), reach from `caster_reach_m(planet height range, sun elevation at the sub-camera point minus the view's horizon angle)`, pass `view.with_frustum(caster_frustum(..))` to selection and `set_raster_frustum(Some(strict))` to the terrain; otherwise `set_raster_frustum(None)`. planetary_flight.rs: `--rt-casters` sets it and keeps frustum culling on with `--rt`; orbit_review.rs: `ARC_ORBIT_RT_CASTERS=1` does the same (document it in the header list; `ARC_ORBIT_RT_CULL=1` keeps its meaning). Render the RT review set with `ARC_ORBIT_RT=all ARC_ORBIT_RT_CASTERS=1` into target/rt-baseline/after-04d/rt-casters/; compare with target/rt-baseline/rt/ (culling off) and rt-cull/ (culling on, no casters) using a scratchpad Python/Pillow script: per pose mean absolute difference and the share of pixels over 8/255; tolerance: at least 99.5 percent of pixels within 8/255 of rt/, and every region over that viewed and explained (LOD budget differences are acceptable if explained, missing shadows are not). View the terrain poses side by side and confirm off-screen ridge shadows exist in rt-casters and are missing in rt-cull. Table per pose: drawn raster cells, rt_only items, TLAS instances, blas_count, triangles_total, gpu_rt_ms, gpu_as_build_ms, against both baselines. Run all GPU measurements of this task with no other 16-04 GPU work active on the machine (16-04b and 16-04c run in the same wave; serialise the GPU runs). Run the flight.path replay (absolute paths as in 16-04a) with `--rt all --rt-casters` and compare frame time and the prep_* CPU columns with replay_rt_04a.csv (the CPU cost of the sweep). Then write the ADR-0029 addendum (dated): the safe wgpu 30 API has no GPU-driven TLAS build (instances are set on the CPU via `Tlas` indexing; `build_acceleration_structures_unsafe_tlas` is mentioned in docs but absent in 30.0.2), so caster selection is CPU-side in the planetary extension; the generic `RenderItem::with_rt_only` / `FramePacket::rt_only_draws` contract; the GPU cull kernel stays a raster optimisation only; measured numbers; whether `rt_casters` should become the RT default (recommendation only, the default stays off in this plan).</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module && grep -q "Addendum" C:/development/Ar-c_engine/docs/architecture/adr/0029-experimental-ray-tracing.md</automated></verify>
  <done>Flag works end to end; per-pose table and viewed comparison recorded; tolerance met or deviations explained; ADR addendum written.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries
| Boundary | Description |
|----------|-------------|
| app items to backend | RT-only draws reference buffers and pipelines like normal draws |
| CLI/env flags | `--rt-casters`, `ARC_ORBIT_RT_CASTERS` |

## STRIDE Threat Register
| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-16-04d-01 | T | RT-only draws with destroyed buffers | mitigate | the same packet validation as pass draws; BLAS lookup already requires the buffers to exist |
| T-16-04d-02 | D | unbounded RT-only items | mitigate | separate cap equal to `MAX_DRAWS_PER_FRAME`, logged once |
| T-16-04d-03 | E | planet logic leaking into core | mitigate | only a bool and a list in core; check-deps and check-canary gates; caster math in planetary-core |
</threat_model>

<verification>
Gates as in 16-04a (`export CARGO_TARGET_DIR=C:/development/gate-target`): fmt check; clippy with and without `--features planetary-app/raytracing`; `cargo test -p engine-render -p engine-sdk -p planetary-core -p planetary-terrain`; `cargo test -p engine-render-wgpu` and `--features raytracing`; `cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module`; `cargo test -p xtask --locked`; `cargo deny check`; check-deps; check-canary. Raster goldens unchanged.
</verification>

<success_criteria>
RT with frustum culling on and caster selection matches the culling-off RT baseline within tolerance with fewer raster draws and instances; brute-force caster test has zero misses; core stays planet-agnostic; addendum recorded; default unchanged.
</success_criteria>

<output>
After completion, create `.planning/phases/16-gpu-offload/16-04d-SUMMARY.md`
</output>
