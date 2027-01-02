---
gsd_state_version: 1.0
milestone: v1.46
milestone_name: Solar system and seamless scale change
status: executing
last_updated: "2027-01-01T00:00:00.000Z"
last_activity: 2027-01-01
progress:
  total_phases: 5
  completed_phases: 1
  total_plans: 1
  completed_plans: 1
  percent: 20
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-12-12; v1.16 opened 2026-12-14)

**Core value:** The engine core stays general-purpose and independent of any specialized capability (planetary, physics, scripting).
**Current focus:** v1.46 in progress; next is the system map view and impostor planets

## Current Position

Phase: 208 (complete)
Plan: -
Status: v1.46 phase 208 done (star system data, solver, clock; ADR-0186); Milestone v1.44 Close-up quality control, plaster detail, plants, stones and a loading screen shipped and tagged locally 2026-12-27 (phases 199 to 206, ADR-0157); Milestone v1.43 The lit shader's lobes shipped and tagged locally 2026-12-27 (phases 196 to 198, ADR-0156); Milestone v1.42 Reference sheets: metallic x roughness matrix and procedural materials shipped and tagged locally 2026-12-27 (phases 193 to 195, ADR-0155); Milestone v1.41 Start-up, first frame, grass levels and shadow level of detail shipped and tagged locally 2026-12-26 (phases 190 to 192, ADR-0154); Milestone v1.40 Frame time, staggered cascades and the Zwerchhaus shipped and tagged locally 2026-12-26 (phases 187 to 189, ADR-0153); Milestone v1.39 Bay windows, hips, bulging walls and bounce light shipped and tagged locally 2026-12-25 (phases 184 to 186, ADR-0152); Milestone v1.38 Building relief and contact light shipped and tagged locally 2026-12-24 (phases 181 to 183, ADR-0151); Milestone v1.37 Frame budget and anti-tiling shipped and tagged locally 2026-12-24 (phases 178 to 180, ADR-0150); Milestone v1.36 Frame profiler and culling shipped and tagged locally 2026-12-23 (phases 175 to 177, ADR-0149); Milestone v1.35 Village water, snow and ground shipped and tagged locally 2026-12-23 (phases 172 to 174, ADR-0148); Milestone v1.34 Village streets and ground shipped and tagged locally 2026-12-23 (phases 169 to 171, ADR-0147); Milestone v1.33 Village architecture and waterside shipped and tagged locally 2026-12-23 (phases 166 to 168, ADR-0146); Milestone v1.32 Village photorealism, eighth pass shipped and tagged locally 2026-12-21 (phases 162 to 165, ADR-0145); Milestone v1.31 Village photorealism, seventh pass shipped and tagged locally 2026-12-20 (phases 157 to 161, ADR-0144); Milestone v1.28 Village photorealism, fourth pass shipped and tagged locally 2026-12-19 (phases 145 to 148, ADR-0141); Milestone v1.27 Village photorealism, third pass shipped and tagged locally 2026-12-19 (phases 141 to 144, ADR-0140); Milestone v1.26 Village photorealism, second pass shipped and tagged locally 2026-12-19 (phases 137 to 140, ADR-0138 and ADR-0139); Milestone v1.25 Village weathering and vegetation shipped and tagged locally 2026-12-18 (phases 133 to 136, ADR-0136 and ADR-0137); Milestone v1.24 Village lived-in detail shipped and tagged locally 2026-12-17 (phases 128 to 132, ADR-0135); Milestone v1.23 Village photorealism gaps shipped and tagged locally 2026-12-17 (phases 123 to 127, ADR-0131 to ADR-0134); Milestone v1.22 Commercial-engine capability gaps shipped and tagged locally 2026-12-17 (phases 119 to 122, ADR-0127 to ADR-0130); Milestone v1.21 Village sky, depth and form shipped and tagged locally 2026-12-16 (phases 114 to 118, ADR-0122 to ADR-0126); Milestone v1.20 Village form and light shipped and tagged locally 2026-12-15 (phases 107 to 111, ADR-0116 to ADR-0119); Milestone v1.19 Photoreal materials shipped and tagged locally 2026-12-15 (phases 103 to 106, ADR-0114 and ADR-0115); Milestone v1.18 Village overhaul shipped and tagged locally 2026-12-15 (phases 97 to 102, ADR-0111 to 0113); Milestone v1.17 German village demonstration shipped and tagged locally 2026-12-14 (phases 90 to 96, ADR-0105 to 0110), next milestone not chosen; Milestone v1.16 Demonstration foundations shipped and tagged locally 2026-12-14 (phases 83 to 89: scatter and foliage, mesh LOD, IBL, glTF PBR materials, water, content pipeline, gate; ADR-0099 to 0104); Milestone v1.15 shipped and tagged locally 2026-12-13 (phases 77 to 82, debt paydown and in-scene text, ADR-0094 to 0098), next milestone not chosen; Milestone v1.14 shipped and tagged locally 2026-12-13 (phases 71 to 76, scripting and material simulation, ADR-0087 to 0093), next milestone not chosen; Milestone v1.13 shipped and tagged locally 2026-12-13 (phases 68 to 70, force control and shot prediction, ADR-0084 to 0086), next milestone not chosen; Milestone v1.12 shipped and tagged locally (phases 64 to 67, ADR-0080 to 0083); earlier: phases 58 to 63 complete (world, collision, solver, materials, ball dynamics, pool table and live window; ADR-0073 to 0078); Milestone v1.11 shipped and tagged; next milestone not chosen
Last activity: 2027-01-01 - phase 208 complete

## Performance Metrics

**Velocity:**

- Total plans completed: 87
- Average duration: -
- Total execution time: -

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| 1 | 4 | - | - |
| 2 | 6 | - | - |
| 3 | 6 | - | - |
| 4 | 8 | - | - |
| 5 | 10 | - | - |
| 6 | 6 | - | - |
| 7 | 10 | - | - |
| 07.1 | 27 | - | - |
| 8 | 12/12 | - | - |
| 10 | 3/3 | - | - |

## Accumulated Context

### Roadmap Evolution

- Phase 07.1 inserted after Phase 7: Hex-Grid Planet Topology & Descent Performance (user flight found detail not streaming in, descent crash/stutter, no telemetry; H3-inspired hex topology chosen) (URGENT)

### Decisions

- 72: Host bindings (ADR-0089). Commands buffered and committed after an Ok call; `SceneTrace` of physical commands and hashes replays without the script; `physics-core` gained `remove`, `set_grip`, `impact` with no effect on hashes while unused.
- 73: Scripted pool (ADR-0090). Rules owned by the script through `PlaySession` external-rules mode; snapshot read, commands queued and applied after an Ok call; the session stays an ordinary `Replay`. Shot end found by shot count. Window tests on the software adapter must read the frame back now and then.
- 74: Materials (ADR-0091). One `surfaces.ron` gives pair table, density and look; `SurfaceState` (wetness, wear, heat, char) advanced after each step from zones and lost mechanical energy; `Surface::grip` and `Surface::look` read it; known limit: default 60 Hz step hops a ball released a few mm above the floor.
- 75: Fracture and script access (ADR-0092). Breakable surfaces replace a body by momentum-conserving shards when `World::impact` passes the threshold; scripts read and set state and read `fractures()`; `SceneTrace.surfaces` makes the replay advance the same states without the script.
- 76: Gates and docs (ADR-0093). Five pictures with 21 negative controls (CPU ray traced, the PBR sheet with a libm bound), a docs test against the source, CI steps for the gate and the window test; the offscreen adapter needs a periodic readback in window tests; temp files one directory per call.
- 71: Script layer (ADR-0087, ADR-0088). Rhai in a raw engine, no libm maths, per-call operation budget, host trait with commit and rollback, `this` state, polled hot reload; host crates live under `apps/` (rule R7). v1.14 scope (2026-12-13): scripting then material simulation, phases 71-76.
- 70: Prediction in the window (ADR-0086). Slab polylines simplified to 0.6 mm, 14 mm wide, per-leg heights; ghost ring, markers; `F`, `X`, `--predict`. v1.13 closed with 12 of 12 requirements, tech debt accepted; pictures by looking.

- 69: Shot prediction (ADR-0085). `predict::Predictor` plays the shot on a clone with the real strike and step; `World::set_contact_log` (observation only) because collisions are over inside one step; touch points from the straight lines at the start of the step; slices of 40 steps; bit-for-bit test against the played shot.

- v1.13 scope (2026-12-13): force control and shot prediction in the pool window, phases 68-70. The prediction is the real solver on a clone (no approximate model); physics-core gets a contact log (observation only) because a collision inside one step is over before `contacts()` can see it.
- 68: Force control (ADR-0084). `cue::Drag` (0.6 m of pull is full power, click without pull shoots, right button cancels), fine (Shift) and coarse rates, meter on the near rail, title with percent and m/s.

- v1.11 scope (2026-12-12): physics foundations for a pool game, phases 58-63. ADR-0073 chooses a small in-house deterministic solver over wrapping rapier (determinism, CPU truth, no heavy deps, billiard contact model); lives in `extensions/physics`. Open: demo render path under the no-cross-family rule (ADR-0074 in Phase 58).
- v1.10 closed 2026-12-12 with 22 of 22 requirements (scans at 512 px), tech debt accepted; no full-workspace test run; nothing pushed.
- 57: Visual regression gate (ADR-0072). The GPU image of the reference sheet on the software adapter against the shared CPU golden (relief bound), nine sheet changes plus a GPU change as negative controls, `scripts/update-lab-goldens.sh` rewrites goldens and writes `target/image-diff/lab-contact-sheet.png`; inside the existing `gpu_lab` image-diff CI step.
- 56: Deep relief (ADR-0071). `Depth` Standard/Deep/Displace and `self_shadow` per sheet and material, sinusoidal projection, `auto_exposure`; displacement pushes spheres inward so the unit sphere stays the bounding volume; WARP at most 1 level, Arc one documented branch-flip pixel (13 levels, same pixel flips on the CPU alone).
- 55: Mips, AO switch and procedural environment (ADR-0070). Trilinear from ray-differential footprints, SH9 irradiance and GGX-prefiltered cubes in f64 from `+ - * /` and `sqrt`.
- 54: Parity root cause and threaded CPU renderer (ADR-0068, ADR-0069). Integer coverage test, cancellation-free discriminant, `engine-jobs` bands byte identical for any thread count, BVH for GLB meshes.

- v1.10 scope (2026-12-12): photographic material sheet; phases 52-57 (CC0 import and starter set, reference sheet and labels, CPU performance, filtering/AO/IBL, deep relief, regression gate). HOT-02 and physics excluded.
- 51: Review of 36-44 fixed shader reload after a failed first edit (42-B1), zero-length rotation in World and scene load (43-B1), recursive asset graph walk (44-B1), partial kernel reload, crash-report flood, ActionMap Deserialize validation and size cap, Vars caps and NaN bounds. REVIEW.md and VALIDATION.md exist for 36-44. Left items are in each REVIEW.md and docs/limitations.md.
- v1.9 closed 2026-12-12 with 28 of 29 requirements (HOT-02 deferred), tech debt accepted; no full-workspace run.

- 47: Material lab GPU pass (ADR-0062). Compute pass, bit-identical to the CPU image on WARP and within 1 level on Arc (bound 2); relief modes and parallax; `ComputeRunner`; `LabViewer`/`--live`. Root cause of the WARP detail-parity divergence: FXC folds an unsigned wrap test (kernel fixed, skip removed). DX12 compiler now defaults to FXC (a DXC build on the dev PATH crashed). Free-flight golden is one quantised hash. Linux GPU golden seeded from CPU; llvmpipe and Apple unmeasured.
- 43: Scene file (ADR-0058). Versioned, size-capped (16 MiB) ron in `engine-world` with exact round trip; asset refs are plain `Uuid`s, unresolved on load; plain-value properties, derive schema deferred; format marked unstable.
- 44: Asset graph (ADR-0059). `engine_assets::{AssetGraph, Lifetime}`: cycle rejection, dependencies-first closure, release by lifetime class keeping shared assets, once-only post-load hook; not wired to `ResidencyManager`, untyped edges.
- v1.8 closed 2026-12-11 with 15/15 requirements, tech debt accepted; no VALIDATION or code review for 41-44, full workspace tests not run for 43-44.

- 41: Runtime variables (ADR-0056). `engine_core::Vars` typed registry (bool, int, float, text; name rule, ranges, strict sets), `drain_changed`, per-user ron layer, `ARC_VARS` env layer with pending values validated at registration, text command interpreter (`help`, `list`, `get`, `set`, `reset`); `SceneState::vars`, `Runtime::scene_mut`. No console widget (no text input events), planetary flags not converted.
- 42: Shader hot reload (ADR-0057). `ARC_SHADER_RELOAD` opt-in mtime polling every 30 frames, naga validation without a device, `Kernel::reload` builds inside a wgpu error scope and keeps the old pipeline on any error, errors via `RenderBackend::shader_notes` into `SceneState::shader_notes`. Partial: only single-file compute kernels from `KernelCache::get`; render pipelines need restart.
- v1.8 scope: 999.31 variables, 999.26 shader hot reload, 999.30 scene file, 999.27 asset dependencies promoted; cook tool, asset sources, semver tooling and the collision trait deferred (external services or large design risk). Only Phase 41 is executed in the first run.
- 40: Profiler panel (ADR-0055). `engine_diagnostics::spans` ring of closed `tracing` spans (name, depth, thread, start, duration; 8192, drops oldest), per-thread call-tree aggregation, `DiagnosticsSnapshot::profiler()`, debug-ui collapsing section; `ARC_PROFILER=1` turns it on (and lets job spans through). Release cost 68 ns disabled vs 91 ns baseline, 248 ns enabled per span. No Tracy export; render passes are not spans.
- 39: Crash report and CPU memory (ADR-0054). Panic hook with report file, recent-log ring, named memory counters (`streaming.cpu` only), error policy, alloc baseline 7 allocations per headless frame.
- 38: Input actions (ADR-0053). `engine_sdk::ActionMap` (bindings, chords, contexts, dead zones, rebinding, ron, plain-value `PadEvent`); `FreeFlight` and `FlyCamera` run on default maps, trace pinned bit for bit. No gamepad device backend.
- 37: Typed events and stages (ADR-0052). `EventQueue<T>` double buffer plus `EventCursor` (exactly once if read each frame), `Events` TypeId registry in `SceneState`, `UpdateStage` order input, pre-sim, sim, post-sim, extract, render tracked by `Runtime`, one swap per frame on every exit path; `App::update` unchanged. Benchmark: queue about 1 percent of the world update at 20k entities. Per-entity typed data stays backlog.
- 36: Job counters and helping wait (ADR-0051). `JobCounter` guard-on-drop, `wait_counter`/`wait_helping` run queued jobs on the caller (ignoring pause), `map` returns input order, `stats()`; no unsafe borrowed scope, thread budget vs rayon is policy only.
- 35: End-to-end verdict (ADR-0050). Measured on the Arc B580, cube and real dataset, cold and warm, two passes: no GPU path lowers render-thread time or process CPU, dataset `all` +23 % CPU and 45 frames latency, nothing hitches or waits; every `--gpu-gen` path stays default off. Slow suites passed in release.
- 34: GPU-built cells (ADR-0049). `--gpu-gen cell` writes uv and the geomorph target of cube cells from a kernel (own module, WARP-safe, origin-relative formulation, tolerances measured on Arc B580 and WARP: uv 4e-7, morph position 1.5e-7 of the cell extent, morph normal one snorm step); twins equal the CPU morph exactly; whole-vertex-buffer ledger test passes. Partial: the worker still builds the CPU mesh (inputs), so no cell is built without the CPU; CELL-04 has no consumer (the pack stores no quantised payload and the dataset height read is a CPU cross-tile bicubic), reason recorded. Phase 35 measured (ADR-0050).
- Open decisions (rendering API, ECS, spatial backend, LOD transition) to be settled via prototype/benchmark ADRs; WS-05 closes in Phase 8 but ADRs are written as each spike lands.
- Crate layout conflict (separate `engine-render-backend` vs folded into `engine-render`): decide in Phase 1.
- 07.1-25: generator v2 (`generator_version`, ridge layer) is the app default; rock-slope thresholds calibrated to measured slopes (LO 1e-5, HI 1e-4); v2 costs about +23 % worker time (hex stream +23 %, descent p95 hex 13.7-15.4 ms), flagged for plan 26+.

- 07.1-26: present mode setting (default Fifo/2) with pure fallback selection; startup info and title via SDK host; windowed run: Fifo frames 31 ms with 11 ms CPU (present-bound), Immediate 4.6 ms, Mailbox unsupported on the Arc B580; default unchanged (ADR-0016).
- 07.1-27: hex prepare profiled per scope (footprint 2.8 us/call was the cost); per-thread footprint memo, range memo, faster pieces and request planning, provably safe selection reuse (SelectSlack), all output-identical with equality tests; hex worst-band prepare p95 9.8-11.1 -> 3.6-3.75 ms, descent p95 10.9 -> 4.1 ms; no bound or default changed; frames-to-detail gain on adaptive runs only (generator-bound otherwise).
- 14-01: Real-Earth pyramid format and bake tool built (ADR-0021, still proposed). Accepted user decisions 2026-11-28 recorded in ADR-0021 and ROADMAP Phase 14 (GEBCO base, 1-2 km first, sphere datum, flat water, LZ4, build-locally, no packs in git). Next: 14-02 PlanetTerrain dataset arm. User must run the first real bake (instructions in 14-01-SUMMARY.md).
- 14-02: PlanetTerrain dataset arm (HeightProvider now in planetary-core; pyramid level a pure function of mesh level; flat water with depth tint; cell bounds local and index-derived, residual 0; invented detail off by default and capped). planetary_flight --dataset target/earth/gebco-l5 works on hex and cube; dataset descent bench worst p95 4.75 ms hex, 1.62 ms cube; renders reviewed (summary lists colour, coast, faceting and water limitations). Next: 14-03 colour and per-vertex RGB decision, 14-04 tile cache.
- 11-10: Phase 11 complete (local gate green). v3 is the planetary app default (generator v3); payload stays v4 (D-01); Earth-like relief without exaggeration was superseded by the relief_scale decision (D-02 superseded 2026-11-27); ADR-0020 accepted. Final cost: mesh ratio gen3/gen2 <= 1.11, hex descent p95 4.2 ms v3 vs 4.4 ms v2. Open: Linux terrain_relief golden committed locally, push 2 pending the user; cargo-deny yanked sha2 0.11.2 on CI (planetary-bake) is a Phase 13 item.
- 14-03: Real surface colour (ADR-0021 notes added). NASA Blue Marble base map, September 2004 (plain, 2 km, pinned in the bake catalogue), baked by `planetary-bake bake-colour` as a sidecar (`colour.*` land layer, `colour_water.*` water layer, both RGB8, level 4, about 140 MB) beside the unchanged height pack; coasts classified by the heights so no rim; cell payload v5 and a new colour vertex layout with a land/water mask selected per fragment (procedural paths and goldens untouched). Gates pass (dataset descent hex 4.87 ms, cube 1.58 ms). Not done: sea ice (not in the source), colour morph, colour texture, 500 m source, haze tuning. Next: 14-04 tile cache and telemetry for both layers.
- 14-05: Close-up surface (ADR-0021 notes added). GEBCO re-baked at level 6 (0.6 km, 2.76 GB, 7.6 min) and sparsified (ocean tiles at the finest level dropped, 1.54 GB), bicubic Catmull-Rom reads with cubic-deviation bounds, sharded LRU tile cache, 500 m Blue Marble colour (8 pinned GeoTIFFs, 2.5 GB) baked by a streaming window builder in 43 min (colour pack 2.0 GB), colour morph, payload v6, 84-byte colour layout, fragment detail (world-fixed noise, cover classes, slope rock exposure, bump, dunes), detail on by default (120 m cap). Gates pass; dataset descent hex 4.58 ms, cube 1.57 ms. Not credible: flat water (reef and sea featureless below 3 km), rounded peaks, procedural dunes; the colour bake read phase is slow. Next: 14-04 cache telemetry and streaming, water shading.
- 14-05b: Water classes and detail by distance (ADR-0021 notes added). `planetary-bake bake-water --pack target/earth/gebco-l6s` (about 2 min 20 s, 12 GB, 9.5 MB plus 0.8 MB index) writes `water.idx` and `water.pack` beside the unchanged pack from its own heights and colour layers: ocean is the below-sea-level region connected to the global ocean, a depression the sea does not reach is land with negative heights, lakes are found by colour and flat at their level. Bounds, LodModel minimum height and the colour source follow the classes; a pack without the sidecar keeps the old rule. Fragment detail fades with the metres per pixel (full below 2.5 m, gone at 45 m) and follows relief and cover; geometry detail varies by district and is warped. Not done: Death Valley and Qattara floors in absent sparse tiles read from the level-5 ancestor (a re-sparsify with the class layer would keep them), slope-aligned detail, Ontario level, Great Salt Lake. Branch plan-14-05b.
- 10-free-flight: free-flight is the PlanetaryApp default, F toggles planet-aligned, Z/X roll, controller lives in planetary-app (no generic-crate change).

### Pending Todos

None yet.

### Quick Tasks Completed

| Date | Task | Commit | Notes |
|------|------|--------|-------|
| 2026-11-27 | 261127-upl record and replay flight paths | cdf5cbd | `--record-path` / `--replay-path` in planetary_flight |
| 2026-12-05 | 261205-bic in-engine settings box (F1) | a306fe2 | F1 menu, planetary_flight.ron (defaults < file < CLI), live settings; needs --features debug-overlay |
| 2026-12-05 | 261205-bgj fix rt culling without device | 79af65d | `--rt` disables culling only with an active RT device; warns to set ARC_RT=1 |
| 2026-12-05 | 261205-clm RT shadow optimizations | c29e795 | opt-in `shadow_rays=N`, `shadow_half`, `shadow_km=<km>` (CLI, file, F1 menu; one parser `apply_token`); poses -48/-64/-27 % trace, replay -41/-51/-16..25 %; default byte-identical |
| 2026-11-27 | smooth free-flight speed | 7c7d2a2 | altitude smoothing, boost ramp |
| 2026-11-28 | 20261128-streaming-lookahead | e8370ac | velocity lookahead prefetch (low priority) and per-frame upload byte cap; replay `drawn != wanted` 30% to 6% (GPU) |
| 2026-11-28 | 20261128-fetch-partial-download | (this commit) | planetary-bake fetch: .part + resume + size check, never hash a partial file |
| 2026-11-29 | 20261129-shoreline-cloud-bands | (this commit) | smooth shorelines (per-vertex shoreline field, payload v7, ADR-0026) and cloud stripes at some window sizes (integer depth texel in the half-resolution cloud pass) |
| 2026-11-29 | 20261129-sun-follow-pole | (this commit) | follow sun continuous over the poles; real-time sun and moon ephemeris (`--sun utc`, `--utc`, `--time-scale`), `--sun cycle`, moon disc and moonlight, ADR-0027 |
| 2026-11-29 | 20261129-sun-glare | (this commit) | wide veiling glare around the sun (power-law PSF pyramid), `--sun-glare`, `--sun-size`, `--sun-streaks`; about 0.18 ms at 1080p |
| 2026-12-01 | 20261201-master-test-fixes | (this commit) | streaming_lag regression from a7310c0 (gpu_frame scope probes advanced the SimClock, throttling the adaptive budget), payload v7 and gpu_lit test updates |
| 2026-12-01 | 20261201-engine-review-backlog | (this commit) | docs only: engine architecture review (`.planning/research/engine-architecture-review.md`), backlog 999.16-999.33, stale section 0 of the advanced roadmap corrected |

### Blockers/Concerns

- Local rustc is 1.69; the stack needs Rust >= 1.95 (blocks Phase 1).
- Research flags: Phase 3 (wgpu 30 API, software-adapter CI), Phase 6 (scheduler, determinism level), Phase 7 (LOD crack spike, precision), Phase 8 (egui/wgpu alignment).

Items acknowledged and deferred at milestone close on 2026-12-10 (v1.6; see milestones/v1.6-MILESTONE-AUDIT.md). The 22 open quick tasks, todos and verification gaps reported by audit-open are carried over unchanged from the tables above plus the tech debt below:

| Category | Item | Status |
|----------|------|--------|
| tech_debt | CELL-03 partial: the worker still builds the CPU mesh and the CPU draws first | open |
| tech_debt | CELL-04 partial: no decode consumer (pack stores no quantised payload; dataset height read is a CPU cross-tile bicubic) | open |
| tech_debt | No end-to-end win; all `--gpu-gen` paths default none (ADR-0050) | open |
| tech_debt | Colour at vertex rate only; desert, ice, airless, hex and `--debug-cells` stay CPU cells | open |
| tech_debt | Worker CPU time derived from process CPU; handover suites run on the null backend only | open |
| tech_debt | No VALIDATION.md or code review for phases 33-35; WARP skips detail parity | open |
| backlog | 999.36 GPU cells that remove CPU work; 999.35 remainder, GRAPH-02, AO-01, VOL-02, sky-view table and 999.34 remain open | open |

## Session Continuity

Last session: 2026-12-05T07:43:15.784Z
Stopped at: Completed 14-05b-PLAN.md; 11-06 re-flight still pending but Phase 14 is user-prioritised next
Resume file: None

## Deferred Items

Items acknowledged and deferred at milestone close on 2026-11-27:

| Category | Item | Status |
|----------|------|--------|
| todo | 2026-11-27-post-phase8-visual-feedback | pending (see PROJECT.md Next Milestone Goals) |
| tech_debt | IN-01, IN-02, IN-03, 03-VALIDATION, Nyquist 01-05, macOS goldens | open (see v1.0-MILESTONE-AUDIT.md) |

Items acknowledged and deferred at milestone close on 2026-12-05 (v1.1; see v1.1-MILESTONE-AUDIT.md):

| Category | Item | Status |
|----------|------|--------|
| quick_tasks | smooth-flight-speed | unknown |
| quick_tasks | fetch-partial-download | unknown |
| quick_tasks | streaming-lookahead | unknown |
| quick_tasks | shoreline-cloud-bands | unknown |
| quick_tasks | sun-follow-pole | unknown |
| quick_tasks | sun-glare | unknown |
| quick_tasks | engine-clock-timeline | missing |
| quick_tasks | engine-review-backlog | unknown |
| quick_tasks | master-test-fixes | unknown |
| quick_tasks | 261127-upl-add-record-replay-path-flags-to-planetar | missing |
| quick_tasks | 261205-bgj-fix-rt-culling-without-device | missing |
| quick_tasks | 261205-bic-in-engine-settings-box-f1 | missing |
| quick_tasks | 261205-clm-rt-shadow-optimizations | missing |
| todos | 2026-11-27-planet-generator-from-seed.md | open |
| todos | 2026-11-27-post-phase8-visual-feedback.md | open |
| todos | 2026-11-27-surface-detail-and-biomes.md | open |
| todos | 2026-11-28-advanced-engine-roadmap.md | open |
| todos | 2026-11-28-multi-scale-universe-and-strategy-versatility.md | open |
| verification_gaps | 11 | human_needed |
| verification_gaps | 15 | human_needed |
| verification_gaps | 16 | gaps_found |

Items acknowledged and deferred at milestone close on 2026-12-06 (v1.2; see milestones/v1.2-MILESTONE-AUDIT.md). The 18 open quick tasks, todos and verification gaps reported by audit-open are carried over unchanged from the v1.1 table above plus the tech debt below:

| Category | Item | Status |
|----------|------|--------|
| tech_debt | Phase 18 profile goldens verified on Windows x86_64 only; Linux/macOS hosted CI run pending (ADR-0008) | open |
| tech_debt | Image goldens are per-machine hardware output (WARP crashes on the planetary pipeline); CPU hash golden is the portable guard | open |
| tech_debt | Visual notes: seed 2 steep-wall tone step; desert basin floors grey-beige and faint limb glow; ice near-surface plain and ridges as colour bands | open |
| tech_debt | Ice not implemented: frozen-sea polygons, subsurface leads, plumes, thin-atmosphere variant | open |
| tech_debt | No VALIDATION.md (Nyquist) for phases 18-21; no code review for 19-21 | open |

Items acknowledged and deferred at milestone close on 2026-12-06 (v1.3; see milestones/v1.3-MILESTONE-AUDIT.md). The 22 open quick tasks, todos and verification gaps reported by audit-open are carried over unchanged from the tables above plus the tech debt below:

| Category | Item | Status |
|----------|------|--------|
| tech_debt | GRAPH-02 partial: transient pooling only for glare and bloom | open |
| tech_debt | PROF-01 partial: RT, denoise and BLAS-morph dispatches timed only inside their graph pass | open |
| tech_debt | Phase 22 goldens are exact hashes from Intel Arc B580 and may differ on other hardware | open |
| tech_debt | basic_scene instancing flags run only headless; no test for a device without vertex-stage storage buffers; 6.4 MB per-frame instance upload at 100k | open |
| tech_debt | No VALIDATION.md or code review for phases 22-24; SUMMARY files lack requirements-completed frontmatter | open |
| backlog | 999.34 per-archetype crater layouts (changes v1.2 goldens) | open |

Items acknowledged and deferred at milestone close on 2026-12-06 (v1.4; see milestones/v1.4-MILESTONE-AUDIT.md). The 22 open quick tasks, todos and verification gaps reported by audit-open are carried over unchanged from the tables above plus the tech debt below:

| Category | Item | Status |
|----------|------|--------|
| tech_debt | AO-01 partial: AO composited after the lit passes, not read by the lit shader, no depth pre-pass (ADR-0038) | open |
| tech_debt | VOL-02 partial: fog over an atmosphere sky holds only by pass order, never rendered together | open |
| tech_debt | Sky-view table built and tested but consumed by nothing | open |
| tech_debt | SHAD-02 sweeps not proptest; SHAD-04 tested only to an 80 m wall; only the sun casts shadows in the base path; local shadows capped at 4 lights and 24 tiles | open |
| tech_debt | Probe GI is sky visibility only; planetary app uses neither AO, probes nor fog | open |
| tech_debt | New HDR and compute GPU tests skip on CI software and paravirtual adapters (hardware GPU only); WARP crashes on the colour-morph lit pipeline | open |
| tech_debt | instancing_gpu pacing fix is time-based (30 ms per frame); macOS paravirtual skip may hide a real issue (undetermined) | open |
| tech_debt | TAA and upscaler judged on synthetic edges only; OIT covers lit textured meshes only; fog needs HDR and compute, no local-light shadows, no planet clouds | open |
| tech_debt | No VALIDATION.md or code review for phases 25-28; SUMMARY files have no frontmatter | open |
| tech_debt | GRAPH-02 and PROF-01 (v1.3) and backlog 999.34 remain open | open |

Items acknowledged and deferred at milestone close on 2026-12-08 (v1.5; see milestones/v1.5-MILESTONE-AUDIT.md). The 22 open quick tasks, todos and verification gaps reported by audit-open are carried over unchanged from the tables above plus the tech debt below:

| Category | Item | Status |
|----------|------|--------|
| tech_debt | TER-03 partial: morph targets and uv are not produced by the GPU, so the CPU mesh build is not removed | open |
| tech_debt | COL-04 partial: colour tiles viewed but not sampled by the draw path, no mesh-level pair comparison | open |
| tech_debt | Decode kernel and quantised payload have no cell-path consumer; payload larger than the LZ4 codec | open |
| tech_debt | Hex topology has no GPU kernel (flag prints a notice) | open |
| tech_debt | No end-to-end speedup; all `--gpu-gen` paths default none | open |
| tech_debt | WARP skips detail parity; GPU tests skip on CI software and paravirtual adapters (hardware run is local only) | open |
| tech_debt | No 30-VERIFICATION.md; no VALIDATION.md or code review for phases 29-32; SUMMARY files lack requirements-completed frontmatter | open |
| tech_debt | appearance_handover, appearance_series not run in v1.5 gates | open |
| backlog | 999.35 GPU streaming carry-over; GRAPH-02, AO-01, VOL-02, sky-view table and 999.34 remain open | open |

Items acknowledged and deferred at milestone close on 2026-12-11 (v1.7; see milestones/v1.7-MILESTONE-AUDIT.md). The open quick tasks, todos and verification gaps carried from v1.6 are unchanged, plus:

| Category | Item | Status |
|----------|------|--------|
| tech_debt | CRASH-02 partial: only `streaming.cpu` is fed, no jobs memory counter | open |
| tech_debt | SPAN-02 partial: render passes are not spans, no per-frame bars, no Tracy export; job spans need `ARC_PROFILER=1` | open |
| tech_debt | No gamepad device backend; events are not fed by input; typed entity data not started (999.21, 999.23 remainders) | open |
| tech_debt | Thread budget against rayon is policy only (ADR-0051) | open |
| tech_debt | No VALIDATION.md or code review for phases 36-40; slow planetary debug suites not run in v1.7 | open |
| backlog | 999.37 v1.7 remainder; 999.36, 999.35 remainder, GRAPH-02, AO-01, VOL-02, sky-view table and 999.34 remain open | open |

Items acknowledged and deferred at milestone close on 2026-12-11 (v1.8; see v1.8-MILESTONE-AUDIT.md). The 22 open-artifact items (4 old verification gaps, 13 quick tasks, 5 todos) are unchanged from v1.7.

| Category | Item | Status |
|----------|------|--------|
| tech_debt | No VALIDATION.md or code review for phases 41-44; full workspace tests not run for 43-44 | open |
| tech_debt | Shader reload single-file compute kernels only; scene refs unchecked; asset graph not wired to residency | open |

Items acknowledged and deferred at milestone close on 2026-12-12 (v1.9; see v1.9-MILESTONE-AUDIT.md). The 22 open-artifact items (4 old verification gaps, 13 quick tasks, 5 todos) are unchanged from v1.8.

| Category | Item | Status |
|----------|------|--------|
| requirement | HOT-02 console text-entry widget (platform has no text input events) | deferred |
| tech_debt | Render pipelines other than lit and unlit tables need a restart to reload (ADR-0065) | open |
| tech_debt | No full-workspace or slow planetary test run at v1.9 close; reviews 36-44 were agent read-only reviews; left findings listed in NN-REVIEW.md | open |

Items acknowledged and deferred at milestone close on 2026-12-12 (v1.10; see milestones/v1.10-MILESTONE-AUDIT.md). The 22 open-artifact items (4 old verification gaps, 13 quick tasks, 5 todos) are unchanged from v1.9.

| Category | Item | Status |
|----------|------|--------|
| requirement | HOT-02 console text-entry widget (platform has no text input events) | deferred |
| tech_debt | Scans are 512 px, not 1K-2K (single 128 MiB GPU texel binding) | open |
| tech_debt | No anisotropic filtering, subsurface scattering, clearcoat or bloom; procedural environment instead of an HDRI | open |
| tech_debt | Displacement is a shell ray march on spheres (meshes fall back to deep parallax); one hardware pixel at 13 levels on the Arc is a branch-flip noise floor | open |
| tech_debt | Linux (lavapipe) lab goldens never regenerated; macOS has no GPU goldens by design; nothing pushed, so CI has not seen v1.10 | open |
| tech_debt | No VALIDATION.md or review for phases 52-57; no full-workspace or slow planetary test run at close | open |

