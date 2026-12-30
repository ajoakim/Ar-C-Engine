# Roadmap: General-Purpose 3D Engine

## Milestones

- ✅ **v1.22 Commercial-engine capability gaps** — Phases 119-122 (shipped 2026-12-17, tech debt accepted) — [archive](milestones/v1.22-ROADMAP.md)
- ✅ **v1.21 Village sky, depth and form** — Phases 114-118 (shipped 2026-12-16, tech debt accepted) — [archive](milestones/v1.21-ROADMAP.md)
- ✅ **v1.20 Village form and light** — Phases 107-111 (shipped 2026-12-15, tech debt accepted) — [archive](milestones/v1.20-ROADMAP.md)
- ✅ **v1.19 Photoreal materials** — Phases 103-106 (shipped 2026-12-15, tech debt accepted) — [archive](milestones/v1.19-ROADMAP.md)
- ✅ **v1.18 Village overhaul** — Phases 97-102 (shipped 2026-12-15, tech debt accepted) — [archive](milestones/v1.18-ROADMAP.md)
- ✅ **v1.0 Engine Prototype** — Phases 1-8 incl. 7.1 (shipped 2026-11-27) — [archive](milestones/v1.0-ROADMAP.md)
- ✅ **v1.1 Visual Fidelity & Flight** — Phases 9-16 (shipped 2026-12-05, audit gaps accepted) — [archive](milestones/v1.1-ROADMAP.md)
- ✅ **v1.2 Planet Generator** — Phases 18-21 (shipped 2026-12-06, tech debt accepted) — [archive](milestones/v1.2-ROADMAP.md)
- ✅ **v1.3 Renderer foundations** — Phases 22-24 (shipped 2026-12-06, tech debt accepted) — [archive](milestones/v1.3-ROADMAP.md)
- ✅ **v1.4 Lighting and atmosphere** — Phases 25-28 (shipped 2026-12-06, tech debt accepted) — [archive](milestones/v1.4-ROADMAP.md)
- ✅ **v1.5 GPU generation and streaming** — Phases 29-32 (shipped 2026-12-08, tech debt accepted) — [archive](milestones/v1.5-ROADMAP.md)
- ✅ **v1.6 GPU cell completion and debt cleanup** — Phases 33-35 (shipped 2026-12-10, tech debt accepted) — [archive](milestones/v1.6-ROADMAP.md)
- ✅ **v1.7 Engine foundations** — Phases 36-40 (shipped 2026-12-11, tech debt accepted) — [archive](milestones/v1.7-ROADMAP.md)
- ✅ **v1.8 Content and tooling** — Phases 41-44 (shipped 2026-12-11, tech debt accepted) — [archive](milestones/v1.8-ROADMAP.md)
- ✅ **v1.9 Quality and material lab** — Phases 45-51 (shipped 2026-12-12, tech debt accepted) — [archive](milestones/v1.9-ROADMAP.md)
- ✅ **v1.10 Material lab II: photographic materials** — Phases 52-57 (shipped 2026-12-12, tech debt accepted) — [archive](milestones/v1.10-ROADMAP.md)
- ✅ **v1.11 Physics foundations** — Phases 58-63 (shipped 2026-12-12, tech debt accepted) — [archive](milestones/v1.11-ROADMAP.md)
- ✅ **v1.12 Pool game: look and play** — Phases 64-67 (shipped 2026-12-13, tech debt accepted) — [archive](milestones/v1.12-ROADMAP.md)
- ✅ **v1.13 Pool game: force and prediction** — Phases 68-70 (shipped 2026-12-13, tech debt accepted) — [archive](milestones/v1.13-ROADMAP.md)
- ✅ **v1.14 Scripting and material simulation** — Phases 71-76 (shipped 2026-12-13, tech debt accepted) — [archive](milestones/v1.14-ROADMAP.md)
- ✅ **v1.15 Debt paydown and in-scene text** — Phases 77-82 (shipped 2026-12-13, tech debt accepted) — [archive](milestones/v1.15-ROADMAP.md)
- ✅ **v1.16 Demonstration foundations** — Phases 83-89 (shipped 2026-12-14, tech debt accepted) — [archive](milestones/v1.16-ROADMAP.md)
- ✅ **v1.17 German village demonstration** — Phases 90-96 (shipped 2026-12-14, tech debt accepted) — [archive](milestones/v1.17-ROADMAP.md)
- 📋 **v1.46 Solar system and seamless scale change** — planned 2026-12-30, after the village (v1.45) and generated-planet fixes; scope below
- ⭐ **Phase 14 Real Earth: dataset-backed planet** — user-prioritised next (decided 2026-11-28); see below
- ⭐ **Phase 15 Atmosphere, lighting and post (photographic orbit look)** - user-prioritised (decided 2026-11-28, after the user could not see a credible orbit view); see below
- ⭐ **Phase 16 GPU offload (profile, compute framework, GPU-driven draw, GPU tile generation spike)** - user-prioritised (decided 2026-11-29: "focus on offloading work to the GPU from the CPU"); see below

## Phases

<details>
<summary>✅ v1.0 Engine Prototype (Phases 1-8) — SHIPPED 2026-11-27</summary>

Phases 1-8 plus inserted Phase 7.1, 90 plans, 45/45 requirements. Full details: [milestones/v1.0-ROADMAP.md](milestones/v1.0-ROADMAP.md).

</details>

### ✅ v1.1 Visual Fidelity & Flight (Shipped 2026-12-05)

**Milestone Goal:** Make the planetary reference look and fly better (seamless LOD detail transitions, real terrain relief with lit normals, 6DOF free flight) while closing the v1.0 tech debt, without adding planetary assumptions to the engine core.

- [x] **Phase 9: Overlay, CI & Test Hygiene** - Close IN-01..03 and fix overlay count formatting and the detail-patch cap display
- [x] **Phase 10: Free-Flight 6DOF Camera** - Roll, strafe and vertical movement in the planetary example without breaking orbit-to-surface flight
- [x] **Phase 11: Terrain Relief & Normals** - Generator v3 with hills and mountains plus height-derived normals and bump shading
- [x] **Phase 12: LOD Detail Transition** - Remove the blur-then-sharpen pop at level changes with a blended colour/detail transition
- [x] **Phase 13: Validation & CI Debt Closure** - 03-VALIDATION, Nyquist for phases 1-5, macOS goldens decision, bench job decision
- [x] **Phase 14: Real Earth: dataset-backed planet** - USER-PRIORITISED NEXT: real elevation, bathymetry and colour baked into a cube-face tile pyramid and streamed through the existing LOD path
- [x] **Phase 15: Atmosphere, lighting and post (photographic orbit look)** - USER-PRIORITISED: HDR pipeline with filmic tone mapping and bloom, physically based atmosphere (LUTs, aerial perspective, limb glow), sun and ocean shading, clouds, grading

- [x] **Phase 16: GPU offload** - USER-PRIORITISED: profile first (G-01), compute framework and GPU culling behind `--gpu-cull` (G-02), GPU cell generation spike (G-03); the CPU function stays the truth for collision and gameplay, every GPU path is off by default until a benchmark shows a win
 (completed 2026-12-05)

<details>
<summary>✅ v1.2 Planet Generator (Phases 18-21) — SHIPPED 2026-12-06</summary>

Phases 18-21, 18 plans, 11/11 requirements: seeded planet profile, `--planet-seed` / `--archetype`, rocky airless, desert and ice archetypes. Full details: [milestones/v1.2-ROADMAP.md](milestones/v1.2-ROADMAP.md).

</details>

<details>
<summary>✅ v1.3 Renderer foundations (Phases 22-24) — SHIPPED 2026-12-06</summary>

Phases 22-24, 15 plans, 17/19 requirements satisfied and 2 partial (GRAPH-02, PROF-01): render graph carries the real frame, compute framework with capability negotiation and GPU profiler, GPU-driven rendering. Full details: [milestones/v1.3-ROADMAP.md](milestones/v1.3-ROADMAP.md).

</details>

<details>
<summary>✅ v1.4 Lighting and atmosphere (Phases 25-28) — SHIPPED 2026-12-06</summary>

Phases 25-28, 23 plans, 32/34 requirements satisfied and 2 partial (AO-01, VOL-02): light model and cascaded shadows, clustered lights with local shadows, GTAO and probe GI stage one, TAA with temporal upscaling, OIT and grading, generic atmosphere with compute tables, aerial perspective and froxel fog. Full details: [milestones/v1.4-ROADMAP.md](milestones/v1.4-ROADMAP.md).

</details>


<details>
<summary>✅ v1.5 GPU generation and streaming (Phases 29-32) — SHIPPED 2026-12-08</summary>

Phases 29-32, 20 plans, 28/30 requirements satisfied and 2 partial (TER-03, COL-04): GPU-decodable tile payload and slot residency, GPU terrain detail and normals, GPU colour synthesis, budgeted non-blocking streaming integration with a parity table; every GPU path stays default off (no end-to-end win measured). Full details: [milestones/v1.5-ROADMAP.md](milestones/v1.5-ROADMAP.md).

</details>

<details>
<summary>✅ v1.6 GPU cell completion and debt cleanup (Phases 33-35) — SHIPPED 2026-12-10</summary>

Phases 33-35, 11 plans, 10/12 requirements satisfied and 2 partial (CELL-03, CELL-04): colour tiles reach the draw path at vertex rate with a mesh-level pair comparison, GPU-built cell attributes (uv and morph targets) verified word by word against the CPU mesh, the Phase 30 verification debt closed, and one honest end-to-end measurement and slow-suite run showing no win, so every `--gpu-gen` path stays default off (ADR-0050). Full details: [milestones/v1.6-ROADMAP.md](milestones/v1.6-ROADMAP.md).

</details>

<details>
<summary>✅ v1.7 Engine foundations (Phases 36-40) — SHIPPED 2026-12-11</summary>

Phases 36-40, 10 plans, 14/16 requirements satisfied and 2 partial (CRASH-02, SPAN-02): job counters with a helping wait and ordered map, typed events with a declared stage order, input actions with contexts, chords and rebinding, a panic hook with crash report and CPU memory counters, and an in-process span ring with a debug-ui profiler panel (ADR-0051 to ADR-0055). Full details: [milestones/v1.7-ROADMAP.md](milestones/v1.7-ROADMAP.md).

</details>

<details>
<summary>✅ v1.8 Content and tooling (Phases 41-44) — SHIPPED 2026-12-11</summary>

Phases 41-44, 6 plans, 15/15 requirements satisfied (SHD-02 and SHD-03 for single-file compute kernels only): a typed runtime variable registry with a command interpreter and `ARC_VARS`, shader hot reload with naga validation and an error overlay, a versioned scene file with save/load and typed errors, and an asset dependency graph with lifetime classes and post-load hooks (ADR-0056 to ADR-0059). Full details: [milestones/v1.8-ROADMAP.md](milestones/v1.8-ROADMAP.md).

</details>

<details>
<summary>✅ v1.9 Quality and material lab (Phases 45-51) — SHIPPED 2026-12-12</summary>

Phases 45-51, 7 plans, 28 of 29 requirements satisfied (HOT-02 console text entry deferred): PBR material files and texture sets, a CPU reference material sheet renderer and a WGSL PBR pass with software-adapter goldens and a live viewer, glTF/GLB models in the lab, asset graph to residency and checked scene loads, render-pipeline shader reload, and a code review with VALIDATION files for phases 36-44 that fixed three real bugs and a dozen hardening gaps (ADR-0060 to ADR-0065). Details: [milestones/v1.9-ROADMAP.md](milestones/v1.9-ROADMAP.md).

</details>

<details>
<summary>✅ v1.10 Material lab II: photographic materials (Phases 52-57) — SHIPPED 2026-12-12</summary>

Phases 52-57, 6 plans, 22/22 requirements satisfied (the nine CC0 scans are 512 px): an importer and nine real ambientCG materials, a 3x3 reference sheet with presets, labels and a live switcher, an exact-silhouette parity fix and a threaded CPU renderer with a BVH, mips, AO and procedural environment lighting, deep parallax with self-shadow and true displacement with sinusoidal poles and metered exposure, and a visual regression gate with negative controls and a golden-regeneration command that writes a contact sheet (ADR-0066 to ADR-0072). Full details: [milestones/v1.10-ROADMAP.md](milestones/v1.10-ROADMAP.md).

</details>

<details>
<summary>✅ v1.11 Physics foundations (Phases 58-63) — SHIPPED 2026-12-12</summary>

Phases 58-63, 6 plans, 24/24 requirements satisfied: a deterministic in-house rigid-body extension (fixed step, spheres, planes and boxes, broadphase and narrow phase, queries, sequential-impulse solver with friction, spin and material pairs), ball dynamics, a pool table with cue strike, pockets, PNG sequences and a live window, replay traces, a picture gate with negative controls, benches and an allocation check (ADR-0073 to ADR-0079). Details: [milestones/v1.11-ROADMAP.md](milestones/v1.11-ROADMAP.md).

</details>

<details>
<summary>✅ v1.12 Pool game: look and play (Phases 64-67) — SHIPPED 2026-12-13</summary>

Phases 64-67, 4 plans, 14/14 requirements satisfied: PBR surfaces in the engine's lit path with a CPU reference and GPU parity, a pool window with felt, scanned walnut and glossy numbered balls under shadowed lamps, a cue with mouse and key aiming, ball in hand, squirt and replayable played sessions (ADR-0080 to ADR-0083). Details: [milestones/v1.12-ROADMAP.md](milestones/v1.12-ROADMAP.md).

</details>

<details>
<summary>✅ v1.13 Pool game: force and prediction (Phases 68-70) — SHIPPED 2026-12-13</summary>

Phases 68-70, 3 plans, 12/12 requirements satisfied: a power meter, percent and m/s readout, fine and coarse control and a mouse pull-back for the cue's force; a shot predictor that plays the real solver on a clone (contact log in physics-core, bit-for-bit against the played shot) and a window that draws the paths two interactions deep with a ghost ring and markers (ADR-0084 to ADR-0086). Details: [milestones/v1.13-ROADMAP.md](milestones/v1.13-ROADMAP.md).

</details>

<details>
<summary>✅ v1.14 Scripting and material simulation (Phases 71-76) — SHIPPED 2026-12-13</summary>

Phases 71-76, 6 plans, 22/22 requirements satisfied (ADR-0087 to ADR-0093): a sandboxed Rhai script layer with an operation budget, typed errors and hot reload; a host layer under `apps/` binding variables, scene, input and physics; a pool game whose rules are a script and a scene script that spawns bodies; one surface definition that drives physics and look, with wet, worn and hot state; breakable glass and ceramic; pictures, gates with 21 negative controls and docs. Details: [milestones/v1.14-ROADMAP.md](milestones/v1.14-ROADMAP.md).

</details>

<details>
<summary>✅ v1.15 Debt paydown and in-scene text (Phases 77-82) — SHIPPED 2026-12-13</summary>

Phases 77-82, 6 plans, 17/17 requirements satisfied (ADR-0094 to ADR-0098): the rebound of a ball set down near a surface fixed at its root, ball-ball torsion, first-contact fouls in the scripted pool, a built-in text path with a GPU pass equal to its CPU twin, a console that types commands, and the stale software-adapter claims audited with a real WARP crash fixed. Details: [milestones/v1.15-ROADMAP.md](milestones/v1.15-ROADMAP.md).

</details>

## Phase Details

### Phase 9: Overlay, CI & Test Hygiene
**Goal**: The diagnostics overlay is accurate and robust, and CI and image-diff checks stop hiding small regressions
**Depends on**: Nothing (v1.0 shipped)
**Requirements**: DEBT-01, DEBT-02, DEBT-03, DEBT-04, DEBT-05
**Success Criteria** (what must be TRUE):
  1. Changing the version in `rust-toolchain.toml` alone is enough for CI toolchain checks to follow it (no second hard-coded version string remains)
  2. Overlay counts such as "selected" and "queue pending" display as integers, while times and ratios keep decimals
  3. The "detail patches used / cap" line is either never above the cap or is labelled so a reader knows what the two numbers mean, and a test pins this
  4. Reconfiguring the surface format rebuilds the overlay painter, and the overlay can take a window scale factor so it is legible on HiDPI
  5. An image-diff test fails on a small-feature change (a negative control of a few pixels) while still reporting max delta
**Plans**: 4 plans

Plans:
- [x] 09-01-PLAN.md — CI derives toolchain from rust-toolchain.toml; image-diff absolute bad-pixel cap + small-change negative control (DEBT-01, DEBT-03)
- [x] 09-02-PLAN.md — Held-mesh overlay line uses the true base+detail cap, pinned by tests (DEBT-05)
- [x] 09-03-PLAN.md — Integer counts, painter rebuild on format change, window scale factor (DEBT-02, DEBT-04)
- [x] 09-04-PLAN.md — Full local gate and requirement bookkeeping (DEBT-01..05)

### Phase 10: Free-Flight 6DOF Camera
**Goal**: The user can fly the planetary example freely in all six degrees of freedom, which also makes judging the later visual work easier
**Depends on**: Phase 9
**Requirements**: CAM-01, CAM-02, CAM-03, CAM-04, CAM-05, CAM-06
**Success Criteria** (what must be TRUE):
  1. The user can roll about the view axis, strafe left/right and move up/down along the camera axes in the planetary example
  2. A long scripted sequence of roll, pitch and yaw inputs leaves the camera orientation normalised and drift-free (unit test passes)
  3. The existing orbit-to-surface flight and scripted descent behave as before, with a documented toggle or default between free-flight and planet-aligned orientation
  4. `check-deps` and the sdk-only guard stay green: no planetary concept appears in any generic crate
**Plans**: 3 plans

Plans:
- [x] 10-01-PLAN.md — Z/X/F key codes; pure f64 quaternion FreeFlight controller with drift, roll-axis, camera-relative and levelling tests (CAM-01..04, CAM-06)
- [x] 10-02-PLAN.md — Integrate into planetary_flight input handling, document default and F toggle, scripted descent unchanged (CAM-01..03, CAM-05, CAM-06)
- [x] 10-03-PLAN.md — Full local gate, human flight checkpoint, requirement bookkeeping (CAM-01..06)

**UI hint**: yes

### Phase 11: Terrain Relief & Normals
**Goal**: The planet surface shows convincing hills and mountains that read under light, at a bounded generation cost
**Depends on**: Phase 10
**Requirements**: TERR-01, TERR-02, TERR-03, TERR-04, TERR-05, TERR-06
**Success Criteria** (what must be TRUE):
  1. Selecting generator v3 yields visibly more varied relief than v2 and is deterministic across runs for a given seed, while v1 and v2 still reproduce their existing goldens bit-for-bit
  2. Patch normals come from height data and agree across patch and LOD seams within the tested tolerance (no lighting seams)
  3. The terrain shader uses those normals so relief is visible under directional light, covered by an image-diff golden
  4. Measured worker time and hex descent p95 stay within the stated bounds against the v2 baseline, and rendering still never blocks on generation
  5. After a human flight confirms the relief, v3 is the app default and an ADR records layers, normals method and measured cost
**Plans**: 15 plans

Plans:
- [x] 11-01-PLAN.md — Generator-version axis on the mesh bench, `--generator` flag, v2 mesh byte golden, mesh ratio script, v2 baselines (TERR-02, TERR-05)
- [x] 11-02-PLAN.md — Generator v3 hills and mountains layers, additive, guard v3-inert equals v2 (TERR-01, TERR-02)
- [x] 11-03-PLAN.md — Relief calibration (slope/relief bands) and LodModel v3 bounds (TERR-01)
- [x] 11-04-PLAN.md — v3 cost bounds enforced by command: mesh ratio <= 1.5, hex descent p95 < 8 ms (TERR-05)
- [x] 11-05-PLAN.md — v3 border stencil and rock thresholds, normal seam and cross-LOD tolerance tests (TERR-03)
- [x] 11-06A-PLAN.md — Gap fix (inserted): sun follows the camera in free flight, startup readout of generator/topology/sun elevation (TERR-04)
- [x] 11-06B-PLAN.md — Gap fix (inserted): `relief_scale` exaggeration for generator v3 (user decision 2026-11-27, supersedes D-02), `--relief` flag, cost table; voids the earlier flight approval (TERR-01, TERR-05)
- [x] 11-06C-PLAN.md — Gap fix (inserted): rounded crease in the v3 mountains and ridge shapes (sawtooth at high relief), crease regression test, mountains amplitude 3900 m; voids the earlier flight approval (TERR-01, TERR-03)
- [x] 11-06D-PLAN.md — Gap fix (inserted): bell-shaped v3 mountain heights (range-height multiplier, peaks no longer all equal), distribution test with old-shape control, LodModel terms, app ambient 0.10; voids the earlier flight approval (TERR-01)
- [x] 11-06E-PLAN.md � Gap fix (inserted): mountain hierarchy for generator v3 (range-spine envelope, domain warp, ridged multifractal with octave weighting, two-field range height), recalibrated bands with before/after in ADR-0020, v3-only cost trims (detail 8 / hills 3 / ridge 2 octaves, mountains skipped where the gate is 0), app ambient 0.18; voids the earlier flight approval (TERR-01)
- [x] 11-06F-PLAN.md - Gap fix (inserted): belt envelope for generator v3 (plate-boundary belts with sharp front, gaps and plains replace the isotropic spine band that read as blobs and worms at orbit scale), LodModel dE re-proved, bands recalibrated in ADR-0020 item 11, cheap lattice hash for the v3 mountains path; voids the earlier flight approval (TERR-01)
- [x] 11-06G-PLAN.md - Gap fix (inserted): irregular clustered belts (warped multi-scale partition, density field, hot-spot chains, plateaus, drainage valleys), continents (land 28 percent) with orogens on margins, v3 land-cover palette (latitude, altitude, moisture, slope; the near-white flats were a sampler-edge colour bug), measured Earth-statistics diagnostic, LodModel re-proved, bands recalibrated in ADR-0020 item 12; voids the earlier flight approval (TERR-01); remaining gaps listed for 11-06H
- [x] 11-06-PLAN.md — Pre-flight cost evidence, ADR-0020 draft, human flight of v3 with hash-bound verdict line (TERR-05, TERR-06)
- [x] 11-07-PLAN.md — Pin v3 goldens, make v3 the app default after approval, accept ADR-0020 (TERR-01, TERR-02, TERR-06)
- [x] 11-08-PLAN.md — Terrain relief image-diff golden through LitTextured and CI wiring (TERR-04)
- [x] 11-09-PLAN.md — Linux golden via CI regeneration, each push explicitly user-authorised (TERR-04)
- [x] 11-10-PLAN.md — Full gate, invariance audit, requirement bookkeeping (TERR-01..06)

**UI hint**: yes

### Phase 12: LOD Detail Transition
**Goal**: Level changes during flight no longer show a blur-then-sharpen pop in surface colour and detail
**Depends on**: Phase 11
**Requirements**: VIS-01, VIS-02, VIS-03, VIS-04, VIS-05, VIS-06
**Success Criteria** (what must be TRUE):
  1. During a descent the user sees surface colour and detail blend across level changes instead of popping, confirmed in a human flight
  2. A scripted descent test measures sharpness/colour change across level changes and passes a stated threshold, with the v1.0 behaviour recorded as the failing baseline
  3. The blend follows the same morph factor as vertex geomorphing, adds no synchronous waits, introduces no seam cracks, and the coarse-fallback path also blends
  4. Any new blend input in the generic render API carries no planetary types, and an ADR extends or supersedes ADR-0014 with the measurement behind the choice
**Plans**: 9 plans

Plans:
- [x] 12-01-PLAN.md — Wave 0 measure-only: appearance-handover metric (procedural v3 + dataset colour path), v1.0 baseline, T calibrated from measurement, before-images, verdict line (VIS-03)
- [x] 12-02-PLAN.md — Generic morph_normal / morph_surface vertex inputs in engine-render, shader blend by draw.params.x, no visible change yet (VIS-02, VIS-05)
- [x] 12-03-PLAN.md — Target fields (identity values), payload v8/v9 with strict decoding, production source and estimates switched (VIS-01, VIS-04)
- [x] 12-04-PLAN.md — Worker-side parent-level morph normal and morph_rough targets, first-frame and seam equality tests, new v8 goldens beside untouched ones (VIS-01, VIS-04)
- [x] 12-05-PLAN.md — Uploader supplies targets; VIS-03 metric passes on v3 shipped data; coarse-fallback arrivals; no-block and seam suites (VIS-01..04)
- [x] 12-06-PLAN.md — GPU frame series and pose images after the fix vs Wave 0 before (VIS-01, VIS-03)
- [x] 12-07-PLAN.md — Cost re-check (mesh ratio, strict 8 ms descent bench) and ADR-0031 extending ADR-0014 (VIS-04, VIS-06)
- [x] 12-08-PLAN.md — Full local gate, phase invariants, VIS-02..06 bookkeeping (VIS-01 left for the flight)
- [x] 12-09-PLAN.md — Human flight checkpoint (user verdict), VIS-01 and phase completion only on approval (VIS-01)
**UI hint**: yes

### Phase 13: Validation & CI Debt Closure
**Goal**: The remaining v1.0 validation paperwork and CI gaps are closed or explicitly documented as decisions
**Depends on**: Phase 12
**Requirements**: DEBT-06, DEBT-07, DEBT-08, DEBT-09, DEBT-10
**Success Criteria** (what must be TRUE):
  1. `03-VALIDATION.md` has its Wave 0 rows resolved against current tests and truthful `nyquist_compliant` / `wave_0_complete` flags
  2. Phases 01, 02, 04 and 05 each have an audited VALIDATION.md with gaps filled by tests or a recorded justification
  3. macOS image-diff goldens pass on a macOS runner, or the skip is documented with reason, CI behaviour and revisit condition
  4. The bench job is either blocking with a stated regression threshold or recorded as intentionally non-blocking with the reason
**Plans**: 5 plans

Plans:
- [x] 13-01-PLAN.md — cargo-deny: bump yanked sha2 0.11.2 to 0.11.3 with a minimal lockfile diff (CI fix)
- [x] 13-02-PLAN.md — Audit VALIDATION.md for phases 01, 02, 03 (DEBT-06, DEBT-07)
- [x] 13-03-PLAN.md — Audit VALIDATION.md for phases 04, 05 (DEBT-08)
- [x] 13-04-PLAN.md — ADR-0032: macOS goldens and bench job decisions from CI evidence (DEBT-09, DEBT-10)
- [x] 13-05-PLAN.md — Full local gate and DEBT-06..10 bookkeeping (DEBT-06..10)

### Phase 14: Real Earth: dataset-backed planet (USER-PRIORITISED NEXT)
**Goal**: A planet that is as close to the real Earth as practical (real elevation, coastlines, ice, land-cover colour), baked offline from open datasets into a cube-face tile pyramid and streamed through the same LOD and streaming path as generated terrain; procedural generation stays for fictional planets
**Depends on**: User decision (2026-11-28): this milestone goes next, ahead of further procedural terrain tuning (11-06H onward) and independent of the Phase 12/13 ordering, which the user decides separately. Technically it needs only the shipped v1.0 streaming/LOD path and the streaming-lookahead quick task.
**Requirements**: DATA-* (to be defined in REQUIREMENTS.md when the phase is planned in full; see ADR-0021)
**Design**: `.planning/research/real-earth-data.md`, `docs/architecture/adr/0021-dataset-backed-planets.md` (proposed until the first slice is rendered and inspected)
**Accepted decisions (user, 2026-11-28)**: 1-2 km Earth first, then about 460 m global, 90/30 m land only as optional regional bakes; disk budget about 10 GB; keep the sphere datum; base heights GEBCO (public domain) and a NASA Blue Marble style colour image for the first slice; non-commercial and share-alike data excluded from shipped assets (local-bake option only, off by default); build locally by default, no baked packs in git, only tiny public-domain fixtures; flat water with depth tint, no seabed geometry; invented fine detail below native resolution allowed with a capped amplitude; Antarctica and Greenland show the ice surface; rivers and borders not needed for the first public milestone; colour path is a class palette first, then per-vertex RGB; pure-Rust LZ4 compression only.
**Success Criteria** (what must be TRUE):
  1. `planetary-bake` turns a user-supplied (or checksum-verified downloaded) global elevation raster into a deterministic cube-face pyramid, and the same bake at 1 and 4 workers gives identical bytes
  2. An offscreen render of the baked Earth from orbit is recognisable (continents, coasts, major ranges, ice caps), inspected before the user is asked to fly
  3. A descent from orbit on the dataset planet streams through the existing LOD path, never blocks the frame, and meets the same descent budget as generated terrain
  4. The engine core is unchanged: no `engine-*` crate learns about datasets, latitude/longitude or geography, and no trigonometry enters the runtime or deterministic path (ADR-0008)
  5. Licences are recorded (`THIRD_PARTY_DATA.md`), no dataset is committed, and ADR-0021 is accepted after a human flight
**Plans**: 5 delivered, 9 open (14-06 to 14-14)

Plans:
- [x] 14-01-PLAN.md - Format and bake skeleton: `planetary-dataset` (int16 tile pyramid, index with per-tile min/max and mip-error, LZ4, `HeightProvider` reader) and `planetary-bake` (lat/lon to cube-face reprojection, area-correct downsampling, checksummed `--download`), synthetic fixture and tests
- [x] 14-02-PLAN.md - Height provider integrated into `PlanetTerrain` (dataset arm), cube and hex sampling by direction, `--planet earth:<dir>`, residual and cell range from the index, seam and determinism tests on the fixture
- [x] 14-03-PLAN.md - Real surface colour: NASA Blue Marble base map baked as a colour sidecar (`bake-colour`, land and water layers, coast classified by the heights), per-vertex RGB with a land/water mask (cell payload v5, `VertexLayout::PosNormalUvMorphColor`), ocean depth ramp modulated by the image, inspected renders on hex and cube (no sea ice in the source; haze, colour morph and colour texture left)
- [ ] 14-04-PLAN.md - SUPERSEDED, re-scoped (see `14-CONTEXT.md`): streaming path delivered in 14-02, bounded sharded LRU tile cache and one-time missing-lookup warning delivered in 14-05; cache telemetry, missing-tile app test and descent gate moved to 14-06 and 14-10
- [x] 14-05-PLAN.md / 14-05b-PLAN.md - delivered (about 460 m global bake, GEBCO level 6 sparse, bicubic reads, 500 m colour, detail, water classes; see the delivered list below). Optional 90/30 m regional bakes and the roughness layer are open: roughness is superseded by the derived relief-character byte, regional bakes are in 14-13
- [x] 14-06-PLAN.md - Tile cache telemetry (hits, misses, resident bytes, missing lookups in the perf CSV) and missing-tile fallback test on the fixture (wave 6)
- [x] 14-07-PLAN.md - `THIRD_PARTY_DATA.md`, DATA-01..09 in REQUIREMENTS.md, no-dataset-in-git and catalogue-licence test (wave 6)
- [x] 14-08-PLAN.md - Hypsometric plausibility test (fixture plus real pack) (wave 6)
- [x] 14-09-PLAN.md - Bathymetry (depth tint) scale setting beside relief scale; ice-surface test for Antarctica and Greenland (wave 7)
- [x] 14-10-PLAN.md - Descent gate on the dataset arm (fixture test plus recorded strict bench on the real pack) (wave 8)
- [x] 14-11-PLAN.md - Fixture payload goldens, 14-VALIDATION.md, ADR-0021 acceptance checklist (wave 7)
- [x] 14-12-PLAN.md - DECISION (not autonomous): snow line and land cover from the photograph or modelled, coast refinement, epoch (wave 8)
- [x] 14-13-PLAN.md - NOT autonomous, big downloads and long bakes: dry-depression re-sparsify on a full level-6 bake, optional 90/30 m regional bakes, coast refinement per 14-12 (wave 9)
- [x] 14-14-PLAN.md - NOT autonomous: offscreen inspection, human flight, ADR-0021 acceptance (wave 9)

Delivered so far: 14-01, 14-02, 14-03, 14-05, 14-05b (summaries in `.planning/phases/14-real-earth-dataset-planet/`). Reconciliation of delivered versus open: `14-CONTEXT.md`.

### Phase 15: Atmosphere, lighting and post (photographic orbit look) (USER-PRIORITISED)
**Goal**: The orbit, limb and ground views read as photographs of Earth rather than 1990s 3D models: black space with stars, a thin luminous atmosphere band at the limb, a sun with a soft terminator and a dark night side, aerial perspective at every altitude, shaded ocean with sun glint, cloud layers with shadows, and a scene-referred HDR pipeline with exposure, filmic tone mapping, bloom and grading. Generic effects live in `engine-render` / `engine-render-wgpu`; planet parameters (radii, scattering coefficients, cloud source) live in the planetary extension.
**Depends on**: Phase 14 (dataset Earth) for the review scenes; independent of the other open phases.
**User feedback (2026-11-28)**: "we still can't see the basic orbit view, it all looks very 1990s 3D models"; six reference photographs of Earth from orbit are used for visual comparison only (never copied into the repository).
**Techniques**: published literature only: Bruneton and Neyret, Precomputed Atmospheric Scattering (2008); Hillaire, A Scalable and Production Ready Sky and Atmosphere Rendering Technique (2020); Schneider, Real-time volumetric cloudscapes; Jimenez, SIGGRAPH 2014 Advances in Real-Time Rendering course (bloom down/up filter); Narkowicz, ACES filmic curve fit.
**Success Criteria** (what must be TRUE):
  1. With `post` on, the scene renders into an Rgba16Float target, is tone mapped and bloomed, and space is black with stars; with it off every existing golden is bit-identical
  2. The atmosphere is physically derived (Rayleigh, Mie, ozone, multiple-scattering LUT), seamless from ground to 12000 km, replaces the ring heuristic (kept behind `--no-atmosphere`) and fits the frame budget
  3. Sun extinction, sky ambient, soft terminator, dark night side and ocean Fresnel and glint are visible in inspected renders next to the reference photographs
  4. Clouds with weather structure and soft surface shadows exist for the planet
  5. Reviewed renders at ground sunrise/sunset, 100, 400, 1500, 12000 km, night side, sun glint and oblique Sahara/Himalaya views, saved as contact sheets, with the remaining fakeness stated plainly
**Plans**: 5 plans

Plans:
- [x] 15-01-PLAN.md - HDR pipeline (Rgba16Float scene target, depth-aware composite pass), exposure, filmic tone mapping, bloom, black space and stars, sun-mode flag, offscreen review harness; no-HDR path and all goldens unchanged
- [x] 15-02-PLAN.md - Physically based atmosphere: transmittance and multiple-scattering LUTs, per-pixel sky and aerial perspective from any altitude, limb glow, terminator softening; ring and haze kept as a cheap fallback
- [x] 15-03-PLAN.md - Lighting and ocean: sun extinction and sky ambient in the lit shaders, dark night side, ocean Fresnel, glint and depth colour, night lights if a licensed dataset is available
- [x] 15-04-PLAN.md - Clouds: procedural global cloud cover with weather structure, shell compositing, soft surface shadows, optional real cloud image
- [x] 15-05-PLAN.md - Photographic polish: cloud weather map, half-resolution cloud pass, cirrus, auto exposure, shelf water and glint, far relief, dune fix, review sheets (ADR-0025)

### Phase 18: Seeded Planet Profile
**Goal**: A seed (and optionally an archetype) deterministically yields a complete planet profile, verifiable by tests alone with no rendering
**Depends on**: Nothing (v1.1 shipped; planetary extension only)
**Requirements**: GEN-01, GEN-02, GEN-03, GEN-04, DOC-01
**Success Criteria** (what must be TRUE):
  1. `PlanetProfile::from_seed(seed, None)` picks a weighted archetype among rocky airless, desert and ice, and `from_seed(seed, Some(a))` forces it; the profile carries radius, mass and gravity, rotation and tilt, star colour and distance, and atmosphere, cloud and water settings
  2. A test changes one parameter's stream and shows every other parameter unchanged (independent seeded streams)
  3. Golden tests pin the profiles of a fixed seed set byte-for-byte, and the same goldens pass at different thread counts and on the CI platforms
  4. An ADR records the profile and seed scheme and the limitations (no gas giants, rings, lava, ocean worlds, RON file, menu picker, star systems), and `check-deps` stays green with no planetary type in any generic crate
**Plans**: 4 plans

Plans:
- [x] 18-01-PLAN.md - Profile types (Archetype, AtmosphereLevel, PlanetProfile) and independent seeded streams (layer_seed scheme)
- [x] 18-02-PLAN.md - Archetype table with weights 14:14:8 and ranges, weighted pick, `PlanetProfile::from_seed`, canonical bytes
- [x] 18-03-PLAN.md - Independence, golden, thread-count and distribution tests (tests only, no rendering)
- [x] 18-04-PLAN.md - ADR-0033 profile and seed scheme with limitations, check-deps gate

### Phase 19: Generated Planet Selection and Rocky Airless
**Goal**: The user can start `planetary_flight` on a generated planet from a seed and fly a Moon/Mercury-like airless world, with the offscreen review routine established for all archetypes
**Depends on**: Phase 18
**Requirements**: CLI-01, CLI-02, ARCH-01, ARCH-04
**Success Criteria** (what must be TRUE):
  1. `--planet-seed <n>` and `--archetype <name>` start a generated planet; an unknown archetype name, or combining with `--dataset` or `--generator`, exits with a clear error message
  2. A rocky airless planet shows a grey palette with craters, a black sky with stars and a sharp terminator, with atmosphere and clouds switched off
  3. The real-time sun, F1 menu and RT options still work on the generated planet
  4. Offscreen images of the rocky world (orbit, limb, near surface, terminator) were rendered and viewed by the executor and any mismatch fixed before the phase closes; the same routine gates Phases 19 and 20
**Plans**: 4 plans

Plans:
- [x] 19-01-PLAN.md - Seeded crater layer and `Surface::Airless` rocky_airless terrain parameters
- [x] 19-02-PLAN.md - Grey airless palette with seeded albedo variation
- [x] 19-03-PLAN.md - `--planet-seed` / `--archetype`, `set_generated`, airless forcing, menu rows
- [x] 19-04-PLAN.md - Offscreen review routine and the executor's render-and-look pass
**UI hint**: yes

### Phase 20: Desert Archetype
**Goal**: A Mars-like desert planet renders convincingly from orbit to surface
**Depends on**: Phase 19 (rocky airless reviewed first)
**Requirements**: ARCH-02
**Success Criteria** (what must be TRUE):
  1. A desert seed shows an iron-oxide palette with dry basins and craters, not Earth colours
  2. A thin butterscotch atmosphere is visible at the limb and a pale sky near the surface, with clouds and water off
  3. Offscreen images from orbit, limb and near surface were viewed by the executor and corrected before the phase closes, and the rocky airless world is unchanged (image-diff golden)
**Plans**: 5 plans

Plans:
- [x] 20-01-PLAN.md - Rocky-airless golden (CPU hash and image diff) captured before any change
- [x] 20-02-PLAN.md - Surface::Desert, basins layer, iron-oxide palette
- [x] 20-03-PLAN.md - Desert in the app: CLI, forcing, thin butterscotch atmosphere, menu rows
- [x] 20-04-PLAN.md - Review routine checklist and the executor's render-and-look pass
- [x] 20-05-PLAN.md - Full gate and docs
**UI hint**: yes

### Phase 21: Ice Archetype
**Goal**: A Europa-like ice planet renders convincingly and the generator covers all three first-phase archetypes
**Depends on**: Phase 20
**Requirements**: ARCH-03
**Success Criteria** (what must be TRUE):
  1. An ice seed shows a bright ice palette with a visible specular response under the sun, long ridges and few craters
  2. The atmosphere is absent or thin, as the profile says, and the sky and terminator match
  3. Offscreen images were viewed by the executor and corrected before the phase closes; rocky and desert worlds are unchanged, and a seed with no archetype still picks one of the three
**Plans**: 5 plans

Plans:
- [x] 21-01-PLAN.md - Desert golden (CPU hash and image diff) captured before any ice change
- [x] 21-02-PLAN.md - Surface::Ice, ridge-line layer, ice palette column in core
- [x] 21-03-PLAN.md - Ice palette, generic light specular, ice in the app, seed-only coverage
- [x] 21-04-PLAN.md - Review checklist and the executor's render-and-look pass
- [x] 21-05-PLAN.md - Full gate and docs
**UI hint**: yes

### Phase 22: Render graph carries the real frame
**Goal**: Every pass of the real frame is a declared graph pass with typed resources, so features compose without hand-ordered passes; the graph stays GPU-type-free in `engine-render` (promoted from backlog 999.16; design: `.planning/research/engine-architecture-review.md` section 2.1).
**Depends on**: Phase 16 (GPU cull, GPU timestamps), Phase 15 (HDR post chain)
**Requirements**: GRAPH-01, GRAPH-02, GRAPH-03, GRAPH-04, GRAPH-05, GRAPH-06
**Success Criteria** (what must be TRUE):
  1. HDR post, atmosphere, bloom, composite, GPU cull and the ray tracing passes are scheduled only through declared graph passes
  2. Image-diff goldens for the existing reference views are unchanged after each pass migration
  3. Transient textures are pooled, and a history resource survives across frames for the denoiser
  4. Disabling a pass by flag removes it and any pass that only fed it, with no validation errors
  5. The overlay shows GPU time per graph pass name
**Plans**: 6 plans

Plans:
- [x] 22-01-PLAN.md — Bit-exact frame baselines (engine views, planet views) captured before any migration (GRAPH-03)
- [x] 22-02-PLAN.md — Graph core in engine-render: typed resources, flags, dead-pass culling, slots, history (GRAPH-01, GRAPH-02, GRAPH-05)
- [x] 22-03-PLAN.md — Real-frame scheduler, scene and cull passes, name-keyed GPU timing, overlay rows (GRAPH-01, GRAPH-03, GRAPH-04, GRAPH-06)
- [x] 22-04-PLAN.md — Atmosphere, clouds, sky, exposure, glare, bloom, composite as graph passes (GRAPH-01, GRAPH-03, GRAPH-05, GRAPH-06)
- [x] 22-05-PLAN.md — Ray tracing passes, denoiser history resource, glare/bloom texture sharing (GRAPH-02 partial, GRAPH-04, GRAPH-05)
- [x] 22-06-PLAN.md — Full gate, ADR-0034, bookkeeping (GRAPH-01..06)

### Phase 23: Compute framework, capability negotiation and GPU profiler
**Goal**: One compute-pass abstraction, one place that negotiates optional GPU features with fallbacks, and a profiler so everything after is measured (promoted from backlog 999.3; GC1, GC12, GC13).
**Depends on**: Phase 22
**Requirements**: CAP-01, CAP-02, CAP-03, COMP-01, COMP-02, COMP-03, PROF-01, PROF-02
**Success Criteria** (what must be TRUE):
  1. The capabilities struct and its fallbacks are visible in telemetry and the overlay, and the default path starts on an adapter lacking every optional feature
  2. The Phase 16 GPU cull kernel runs on the new compute abstraction with unchanged output
  3. A parity test compares a GPU kernel with its CPU twin on the headless software adapter within a documented tolerance
  4. Per-pass and per-dispatch GPU timings appear in the snapshot, or CPU timers with a visible notice when timestamps are unsupported
**Plans**: 3 plans

Plans:
- [x] 23-01-PLAN.md - Baselines, one place for capability negotiation, all-off set (CAP-01..03)
- [x] 23-02-PLAN.md - Kernel/cache/pool, cull port, CPU fallback workload, parity harness (COMP-01..03)
- [x] 23-03-PLAN.md - Per-dispatch stamps, CPU-timer fallback, overlay capability lines, docs, gate (PROF-01 partial, PROF-02, CAP-03)

### Phase 24: GPU-driven rendering
**Goal**: Many instances render with a handful of draws: CPU instancing first, then GPU frustum/distance culling into indirect draws, optional multi-draw, and HZB occlusion; the first prerequisite for surface props (promoted from backlog 999.4; GC3, GC4, A2).
**Depends on**: Phase 23
**Requirements**: DRAW-01, DRAW-02, DRAW-03, DRAW-04, DRAW-05
**Success Criteria** (what must be TRUE):
  1. 100k instances of a mesh render in the conventional scene with a bounded number of draw calls
  2. The GPU cull output matches its CPU twin within tolerance, and turning the flag off falls back to the CPU path
  3. Multi-draw indirect is used only when the capability is present and a benchmark justifies it
  4. HZB occlusion culls hidden instances in a test scene and is off by default
  5. Per-pass GPU timings for cull, depth pyramid and draw are published
**Plans**: 6 plans

Plans:
- [x] 24-01-PLAN.md - Baselines, instance types, extraction, CPU twin (DRAW-01, DRAW-02)
- [x] 24-02-PLAN.md - Instanced draws in the wgpu backend, CPU instancing path (DRAW-01, DRAW-05)
- [x] 24-03-PLAN.md - GPU frustum and distance cull into indirect draws (DRAW-02)
- [x] 24-04-PLAN.md - Multi-draw indirect, benchmarked, left off (DRAW-03)
- [x] 24-05-PLAN.md - Depth pyramid and two-phase occlusion cull, off by default (DRAW-04)
- [x] 24-06-PLAN.md - Timings, example flags, docs, gate (DRAW-05)

### ✅ v1.4 Lighting and atmosphere (Phases 25-28, shipped 2026-12-06)

**Milestone Goal:** The general renderer gets a lighting and image-quality baseline (light model, cascaded and contact shadows, clustered lights, GTAO, TAA with upscaling, OIT) and an upgraded generic atmosphere with volumetric fog, built on the v1.3 frame graph, capability negotiation, compute framework and GPU timing. Promoted from backlog 999.9 and 999.10. Requirements: `.planning/REQUIREMENTS.md`.

- [x] **Phase 25: Light model and cascaded shadows** - Light declarations in the scene, cascaded shadow maps, contact shadows, planetary sun feed
- [x] **Phase 26: Clustered lights, ambient occlusion and GI staging** - Compute light culling, GTAO, GI ADR and irradiance probe stage one
- [x] **Phase 27: Image quality: TAA, upscaling, OIT, grading** - Jitter and motion vectors, TAA, temporal upscale, weighted blended OIT, tone-map set, LUT grade, auto-exposure
- [x] **Phase 28: Atmosphere and volumetrics upgrade** - Generic atmosphere description, multi-scattering LUTs, aerial perspective, planetary parameters, froxel fog

### Phase 25: Light model and cascaded shadows
**Goal**: Sun shadows work in the general renderer: lights are declared in the scene, a cascaded depth-only pass is a graph pass, contact shadows add fine detail, and the planetary extension feeds the generic settings (promoted from backlog 999.9: B1, B3).
**Depends on**: Phase 24 (graph, timing, instancing), Phase 22
**Requirements**: LIGHT-01, LIGHT-02, SHAD-01, SHAD-02, SHAD-03, SHAD-04, SHAD-05, SHAD-06
**Success Criteria** (what must be TRUE):
  1. Directional, point and spot lights declared in a scene reach the lit shader, and a single-sun scene is image-identical to the pre-phase golden
  2. A cascaded shadow pass appears as a named graph pass with GPU time, can be turned off by flag, and instanced meshes cast shadows
  3. Cascade splits are a tested pure function, and reviewed offscreen images show no acne, peter-panning or visible cascade seam
  4. Contact shadows add detail at prop contacts behind a flag
  5. The planetary app shows surface shadows near the ground through generic settings only, with no planet type in core
**Plans**: 6 plans (25-01 to 25-06), executed

### Phase 26: Clustered lights, ambient occlusion and GI staging
**Goal**: Many lights are affordable and ambient light is believable: compute clustered culling with a CPU twin, GTAO, a GI stage plan, and a probe-volume ambient term (promoted from backlog 999.9: GC5, B6, B4 stage one).
**Depends on**: Phase 25
**Requirements**: CLUS-01, CLUS-02, CLUS-03, CLUS-04, AO-01, AO-02, AO-03, GI-01, GI-02
**Success Criteria** (what must be TRUE):
  1. 1000 point lights render in the test scene with cluster culling timed as its own pass, and the CPU twin matches the GPU within the documented tolerance
  2. With compute unavailable or the flag off, the fallback path renders the same scene within tolerance
  3. A bounded number of local lights cast shadows from the atlas
  4. GTAO darkens creases and prop bases without halos, and the shader matches the CPU reference
  5. The GI ADR is accepted and the probe-volume ambient replaces the constant term behind a flag, with the old term as fallback
**Plans**: 6 plans (26-01 to 26-06), executed; AO-01 partial, see 26-VERIFICATION.md

### Phase 27: Image quality: TAA, upscaling, OIT, grading
**Goal**: A stable, scalable final image: jittered TAA with motion vectors and a temporal upscaler, weighted blended OIT, and the finishing chain (operators, LUT grade, histogram auto-exposure) (promoted from backlog 999.10: C1 to C3, C6).
**Depends on**: Phase 25 (shadow stability under jitter), Phase 26 (AO denoise inputs)
**Requirements**: TAA-01, TAA-02, TAA-03, TAA-04, OIT-01, OIT-02, GRADE-01, GRADE-02
**Success Criteria** (what must be TRUE):
  1. Jitter and motion vectors are available as graph resources and TAA reduces measured edge shimmer on a scripted path
  2. History is rejected on cuts, rebases and resizes with no ghost trails, shown by a scripted test
  3. Rendering at a reduced scale with the temporal upscaler is visually reviewed against native and timed per pass
  4. Overlapping transparent meshes render without sorting, depth-tested against opaque, and compose with TAA
  5. Default settings keep the current look (image-diff golden), and auto-exposure matches its CPU twin
**Plans**: 6 plans (27-01 to 27-06), executed

### Phase 28: Atmosphere and volumetrics upgrade
**Goal**: A generic atmosphere interface with multi-scattering LUTs and aerial perspective works from ground to space in the conventional scene and the planet, with froxel volumetric fog; planet parameters stay in the planetary extension (promoted from backlog 999.10: B7, B8).
**Depends on**: Phase 25 (cascade shadows), Phase 26 (clustered lights), Phase 27 (TAA reprojection)
**Requirements**: ATM-01, ATM-02, ATM-03, ATM-04, ATM-05, VOL-01, VOL-02, VOL-03, VOL-04
**Success Criteria** (what must be TRUE):
  1. The existing atmosphere is expressed through the generic description with unchanged goldens, and LUT compute passes match their CPU reference
  2. The conventional outdoor scene shows aerial perspective and a seamless sky with a time-of-day sun, and the planet is continuous from ground to orbit
  3. Archetype atmosphere parameters come from the planetary extension, and airless and ice worlds stay thin or absent
  4. Froxel fog with cascade shadows produces a reviewed light-shaft image, off by default, with inject, light and integrate timed per pass
  5. An ADR records the cloud-layer decision, and sunset images were viewed and corrected by the executor
**Plans**: 5 plans

<details>
<summary>✅ v1.16 Demonstration foundations (Phases 83-89) — SHIPPED 2026-12-14</summary>

Phases 83-89, 7 plans, 22/22 requirements satisfied (ADR-0099 to ADR-0104): seeded instance scatter and foliage, mesh level of detail, image-based lighting, glTF materials that keep their PBR maps and emissive, a water plane in the post chain, and asset sidecars with licences. Details: [milestones/v1.16-ROADMAP.md](milestones/v1.16-ROADMAP.md).

</details>

<details>
<summary>✅ v1.17 German village demonstration (Phases 90-96) — SHIPPED 2026-12-14</summary>

Phases 90-96, 7 plans, 15/15 requirements satisfied (ADR-0105 to ADR-0110): a procedural building kit and a dusk village with a firelit tavern, wet, snow and char states, a script-driven tankard and skittles game room, animated wheel, sign and smoke, and a camera tour. Details: [milestones/v1.17-ROADMAP.md](milestones/v1.17-ROADMAP.md).

</details>

## Progress

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 1-8 (incl. 7.1) | v1.0 | 90/90 | Complete | 2026-11-27 |
| 9. Overlay, CI & Test Hygiene | v1.1 | 4/4 | Complete | 2026-11-27 |
| 10. Free-Flight 6DOF Camera | v1.1 | 3/3 | Complete | 2026-11-27 |
| 11. Terrain Relief & Normals | v1.1 | 17/17 | Complete | 2026-12-03 |
| 12. LOD Detail Transition | v1.1 | 9/9 | Complete | 2026-12-03 |
| 13. Validation & CI Debt Closure | v1.1 | 5/5 | Complete | 2026-12-03 |
| 14. Real Earth: dataset-backed planet (user-prioritised next) | v1.1 | 14/14 | Complete | 2026-12-05 |
| 15. Atmosphere, lighting and post (user-prioritised) | v1.1 | 0/5 | In progress | - |
| 16. GPU offload (user-prioritised) | v1.1 | 8/8 | Complete   | 2026-12-05 |
| 18. Seeded Planet Profile | v1.2 | 4/4 | Complete | 2026-12-05 |
| 19. Generated Planet Selection and Rocky Airless | v1.2 | 4/4 | Complete | 2026-12-05 |
| 20. Desert Archetype | v1.2 | 5/5 | Complete | 2026-12-05 |
| 21. Ice Archetype | v1.2 | 5/5 | Complete | 2026-12-05 |
| 22. Render graph carries the real frame | v1.3 | 6/6 | Complete (GRAPH-02 partial) | 2026-12-06 |
| 23. Compute framework, capabilities, GPU profiler | v1.3 | 3/3 | Complete (PROF-01 partial) | 2026-12-06 |
| 24. GPU-driven rendering | v1.3 | 6/6 | Complete | 2026-12-06 |
| 25. Light model and cascaded shadows | v1.4 | 6/6 | Complete | 2026-12-06 |
| 26. Clustered lights, AO and GI staging | v1.4 | 6/6 | Complete (AO-01 partial) | 2026-12-06 |
| 27. Image quality: TAA, upscaling, OIT, grading | v1.4 | 6/6 | Complete | 2026-12-06 |
| 28. Atmosphere and volumetrics upgrade | v1.4 | 5/5 | Complete (VOL-02 partial) | 2026-12-06 |
| 29. GPU-friendly tile decode and residency | v1.5 | 5/5 | Complete | 2026-12-06 |
| 30. GPU terrain detail and normals | v1.5 | 5/5 | Complete (TER-03 partial) | 2026-12-06 |
| 31. GPU colour-detail synthesis | v1.5 | 5/5 | Complete (COL-04 partial) | 2026-12-06 |
| 32. Async streaming, hitch measurement and parity gate | v1.5 | 5/5 | Complete | 2026-12-07 |
| 33. Colour tiles reach the draw path, Phase 30 debt | v1.6 | 4/4 | Complete | 2026-12-09 |
| 34. GPU-built cells | v1.6 | 4/4 | Complete (CELL-03, CELL-04 partial) | 2026-12-09 |
| 35. End-to-end measurement and close | v1.6 | 3/3 | Complete | 2026-12-10 |
| 36. Job counters, scopes and work-helping wait | v1.7 | 2/2 | Complete | 2026-12-11 |
| 37. Typed events and update stages | v1.7 | 2/2 | Complete | 2026-12-11 |
| 38. Input actions | v1.7 | 2/2 | Complete | 2026-12-11 |
| 39. Panic hook, crash report, CPU memory accounting | v1.7 | 2/2 | Complete (CRASH-02 partial) | 2026-12-11 |
| 40. Hierarchical profiler panel | v1.7 | 2/2 | Complete (SPAN-02 partial) | 2026-12-11 |
| 41. Runtime variables and console commands | v1.8 | 2/2 | Complete | 2026-12-11 |
| 42. Shader hot reload with error overlay | v1.8 | 2/2 | Complete | 2026-12-11 |
| 43. Scene description format and save/load | v1.8 | 1/1 | Complete | 2026-12-11 |
| 44. Asset dependency graph and lifetime classes | v1.8 | 1/1 | Complete | 2026-12-11 |
| 45. PBR material files and texture sets | v1.9 | 1/1 | Complete | 2026-12-12 |
| 46. Material sheet and CPU reference render | v1.9 | 1/1 | Complete | 2026-12-12 |
| 47. GPU PBR pass, goldens and live viewer | v1.9 | 1/1 | Complete | 2026-12-12 |
| 48. glTF/GLB models in the lab and assets convention | v1.9 | 1/1 | Complete | 2026-12-12 |
| 49. Asset and scene wiring | v1.9 | 1/1 | Complete | 2026-12-12 |
| 50. Render pipeline hot reload and console input | v1.9 | 1/1 | Complete (HOT-02 deferred) | 2026-12-12 |
| 51. Review and VALIDATION for phases 36-44 | v1.9 | 1/1 | Complete | 2026-12-12 |
| 52. CC0 texture import tool and starter set | v1.10 | 1/1 | Complete | 2026-12-12 |
| 53. Reference sheet, labels, presets and live switcher | v1.10 | 1/1 | Complete | 2026-12-12 |
| 54. CPU renderer performance | v1.10 | 1/1 | Complete | 2026-12-12 |
| 55. Filtering, ambient occlusion and environment lighting | v1.10 | 1/1 | Complete | 2026-12-12 |
| 56. Deep relief: parallax self-shadow and true displacement | v1.10 | 1/1 | Complete | 2026-12-12 |
| 57. Visual regression gate and milestone gate | v1.10 | 1/1 | Complete | 2026-12-12 |
| 58. Physics extension, stepping and shapes | v1.11 | 1/1 | Complete | 2026-12-12 |
| 59. Collision detection and queries | v1.11 | 1/1 | Complete | 2026-12-12 |
| 60. Solver, friction and materials | v1.11 | 1/1 | Complete | 2026-12-12 |
| 61. Ball dynamics | v1.11 | 1/1 | Complete | 2026-12-12 |
| 62. Pool table demonstration | v1.11 | 1/1 | Complete | 2026-12-12 |
| 63. Replay, regression gate and milestone gate | v1.11 | 1/1 | Complete | 2026-12-12 |
| 64. Lit PBR surface path | v1.12 | 1/1 | Complete | 2026-12-13 |
| 65. Pool materials, lamps and look | v1.12 | 1/1 | Complete | 2026-12-13 |
| 66. Cue, aiming and ball in hand | v1.12 | 1/1 | Complete | 2026-12-13 |
| 67. Session replay and milestone gate | v1.12 | 1/1 | Complete | 2026-12-13 |
| 68. Force control | v1.13 | 1/1 | Complete | 2026-12-13 |
| 69. Shot prediction engine | v1.13 | 1/1 | Complete | 2026-12-13 |
| 70. Prediction in the window and milestone gate | v1.13 | 1/1 | Complete | 2026-12-13 |
| 71. Script core | v1.14 | 1/1 | Complete | 2026-12-13 |
| 72. Host layer and bindings | v1.14 | 1/1 | Complete | 2026-12-13 |
| 73. Scripted pool | v1.14 | 1/1 | Complete | 2026-12-13 |
| 74. Materials that behave | v1.14 | 1/1 | Complete | 2026-12-13 |
| 75. Fracture and script access | v1.14 | 1/1 | Complete | 2026-12-13 |
| 76. Pictures, gates, docs and milestone gate | v1.14 | 1/1 | Complete | 2026-12-13 |
| 77. Contact rebound and solver debt | v1.15 | 1/1 | Complete | 2026-12-13 |
| 78. First contact and fouls | v1.15 | 1/1 | Complete | 2026-12-13 |
| 79. In-scene text | v1.15 | 1/1 | Complete | 2026-12-13 |
| 80. Console text entry | v1.15 | 1/1 | Complete | 2026-12-13 |
| 81. Software-adapter debt | v1.15 | 1/1 | Complete | 2026-12-13 |
| 82. Milestone gate | v1.15 | 1/1 | Complete | 2026-12-13 |
| 83. Instance scatter and foliage | v1.16 | 1/1 | Complete | 2026-12-14 |
| 84. Mesh level of detail | v1.16 | 1/1 | Complete | 2026-12-14 |
| 85. Image-based lighting | v1.16 | 1/1 | Complete | 2026-12-14 |
| 86. glTF PBR materials on import | v1.16 | 1/1 | Complete | 2026-12-14 |
| 87. Water surface | v1.16 | 1/1 | Complete | 2026-12-14 |
| 88. Content pipeline | v1.16 | 1/1 | Complete | 2026-12-14 |
| 89. Milestone gate | v1.16 | 1/1 | Complete | 2026-12-14 |
| 90. Building kit, village layout and demo app | v1.17 | 1/1 | Complete | 2026-12-14 |
| 91. Dusk lighting and tavern interior | v1.17 | 1/1 | Complete | 2026-12-14 |
| 92. Material states: wet, snow, char | v1.17 | 1/1 | Complete | 2026-12-14 |
| 93. Tavern physics and scripts | v1.17 | 1/1 | Complete | 2026-12-14 |
| 94. Animated props | v1.17 | 1/1 | Complete | 2026-12-14 |
| 95. Camera tour and live window | v1.17 | 1/1 | Complete | 2026-12-14 |
| 96. Showcase and milestone gate | v1.17 | 1/1 | Complete | 2026-12-14 |

### Phase 16: GPU offload (USER-PRIORITISED)
**Goal**: Move CPU work to the GPU where measurement says it pays, behind a capability negotiation with a CPU fallback, with the CPU function remaining the single source of truth for collision and gameplay (roadmap pillar GC).
**Plans**: 8 plans
- [x] 16-01-PLAN.md - G-01 profile first: runtime, backend and GPU-timestamp telemetry, per-tile stage bench, `.planning/research/gpu-offload-profile.md` with the ranked table
- [x] 16-02-PLAN.md - G-02 compute framework (capabilities, pipelines, storage buffers, async readback, CPU-fallback trait, timestamps in telemetry) and the first workload (GPU cull to indirect draws, `--gpu-cull`), ADR-0028
- [x] 16-03-PLAN.md - G-03 GPU cell generation spike (dataset arm first), benchmark against the CPU path, verdict and limits
G-04 GPU-driven ray tracing integration, split per 16-RESEARCH.md (decided 2026-12-04); order 16-04a, then b, c, d in parallel, then e:
- [x] 16-04a-PLAN.md - Telemetry and baseline: RT review set defined, before-numbers and images from master, per-pass GPU ms (glare, RT trace, one bracket around the BLAS/TLAS build, denoise) in `GpuPassTimings` and appended CSV columns
- [x] 16-04b-PLAN.md - AS build budget: per-frame BLAS build cap, nearest first, unbuilt meshes kept out of the TLAS, `blas_deferred`
- [x] 16-04c-PLAN.md - Temporal denoiser for RT visibility (blue noise, camera-relative reprojection, clamp, spatial filter, reflection hole fill), `denoise` token, off by default
- [x] 16-04d-PLAN.md - CPU caster-aware selection: generic RT-only draw list in the packet, light-swept caster frustum in the planetary extension (`--rt-casters`), ADR-0029 addendum (no GPU-driven TLAS in wgpu 30)
- [x] 16-04e-PLAN.md - Morph-aware BLAS: compute-written per-mesh position buffer (STORAGE | BLAS_INPUT, no pooling), thresholded rebuilds inside the budget, `morph_blas` token
Deferred (not planned): 16-04f pooled vertex/index buffers plus `multi_draw_indexed_indirect` (default off, benchmark-gated; 16-02 showed GPU culling pays only with it, and it is the largest and least certain item of the phase)

## Backlog

Candidates live in `.planning/todos/pending/`; the post-Phase-8 visual feedback todo is covered by Phases 9-12.

### Phase 999.1: Planet generator from seed (PROMOTED)

Promoted to milestone v1.2 Planet Generator (Phases 18-21, 2026-12-05); gas giants, rings, lava, ocean worlds, RON profile file, menu picker and star systems remain future work. Detail: `.planning/todos/pending/2026-11-27-planet-generator-from-seed.md`

### Phase 999.2: Multi-scale universe and strategy-game versatility (milestone A PROMOTED to v1.46 on 2026-12-30; milestone B BACKLOG)

**Goal:** Render several scales seamlessly (solar system with parallax, planet, first-person surface) and show that the core is versatile enough for a strategy map game on the hex planet grid; candidate milestones A (multi-scale), B (strategy versatility) and C (real Earth).
**Requirements:** TBD
**Plans:** 0 plans
Milestone C (real Earth, dataset-backed planet) has been promoted out of this backlog item to Phase 14, user-prioritised next (2026-11-28). Milestones A and B remain here; the on-disk tile cache built in Phase 14 is a shared prerequisite for them.
Detail: `.planning/todos/pending/2026-11-28-multi-scale-universe-and-strategy-versatility.md`

### Milestone v1.46: Solar system and seamless scale change (PLANNED)

**Goal:** lift off from Earth and fly to the Moon, Mars, Jupiter and Saturn with no load time. The renderer changes regime by distance (deep-space impostors, orbital sphere, surface terrain) and hides the swaps with haze; nothing blocks and nothing teleports. Origin: user, 2026-12-28 and 2026-12-30; detail in `.planning/todos/pending/2026-11-28-multi-scale-universe-and-strategy-versatility.md` and `docs/planetary-catalog.md` (section Stars and a flyable solar system).
**Planned phases (numbers assigned when the milestone starts):**
1. `StarSystem` data (Sol as authored data first, seeded systems after), Kepler orbit solver, system clock with time scale, golden tests.
2. System map view with orbit lines and body list; impostor planets (lit discs with phase, sun colour); flight speed scaled by distance to the nearest body; fast-travel to a body.
3. Regime handoff: impostor to orbital sphere to terrain, with hysteresis and terrain prefetch; origin rebasing across scales; stable depth range from metres to AU.
4. Earth liftoff to Moon and Mars flights end to end (atmosphere to space handoff, surface terrain for both).
5. Gas giants (banded atmosphere, virtual surface) and Saturn rings for the Jupiter and Saturn legs.
**Success criteria:** an orbit-to-ground flight at each destination records zero blocking waits (`no_wait_guard`) and no pop visible beyond what haze hides; the non-system planet paths stay byte-identical; `check-deps` keeps all planetary and system types out of generic crates.
**Open decisions for the user:** real or compressed orbit distances (compressed plus fast-travel suggested); gas giants visitable to the virtual surface or viewed from orbit only in the first cut.

- [x] 14-05-PLAN.md - Credible close-up surface: GEBCO level 6 (sparse in the open ocean), bicubic sampling, data-driven fine detail on by default, 500 m Blue Marble colour via a streaming bake, colour morph, fragment albedo and bump detail; reviewed on hex and cube from 100 km to 100 m (flat water, rounded peaks and the 43 minute colour bake remain)
- [x] 14-05b-PLAN.md - Water class sidecar and detail by distance (user review of 14-05): `planetary-bake bake-water` classifies every finest node as ocean (below-sea-level region connected to the global ocean, exact 4-connected labelling joined across the cube edges), inland water (found by colour, opened, levelled at its shallowest nodes) or land; land below sea level that the sea does not reach keeps its real negative heights (the Qattara depression, Death Valley), lakes are flat at their own level (Victoria, the Great Lakes, the Caspian, the Dead Sea), LOD bounds re-proved for negative land and both topologies, depth tint read one level coarser; fragment and geometry detail fade with distance and follow relief and cover (no pebble texture at 100 km), warped, drifting octave weights; a pack without the sidecar loads as before

### Phase 999.3: Compute framework, capability negotiation and GPU profiler (GPU foundation) (PROMOTED)

Promoted to milestone v1.3 Renderer foundations, Phase 23 (2026-12-06).

### Phase 999.4: GPU-driven rendering: GPU culling, indirect draws, instancing, HZB occlusion (PROMOTED)

Promoted to milestone v1.3 Renderer foundations, Phase 24 (2026-12-06).

### Phase 999.5: GPU generation and streaming: terrain detail/normals, colour synthesis, GPU-friendly tile decode (PROMOTED)

Promoted to milestone v1.5 GPU generation and streaming, Phases 29-32 (2026-12-07); virtual texturing with page-table feedback, KTX2 transcoding, GPU-resident vertex output for all tiles and GPU culling for planet patches remain future work. Detail: `.planning/research/advanced-engine-roadmap.md` (section 1. Pillar GC)

### Phase 999.6: GPU simulation and skinning: particles/VFX, fluid/cloth, skinning, spatial-query assist (BACKLOG)

**Goal:** GC6, GC7, GC11. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 1. Pillar GC)

### Phase 999.7: Flagship orbit-to-surface demo as acceptance test (AC1-AC9) (BACKLOG)

**Goal:** section 10a; integration milestone on top of Phase 14. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 10a. The flagship demo)

### Phase 999.8: Surface meshes: glTF completeness, PBR and IBL, mesh LOD, instance scatter, foliage (PROMOTED)

Promoted with 999.39 to milestone v1.16 Demonstration foundations, Phases 83-86 (2026-12-14): instance scatter, foliage, mesh LOD, IBL, glTF PBR materials. Not promoted: KTX2, meshopt, billboards, wind.
Detail: `.planning/research/advanced-engine-roadmap.md` (section 5. Pillar E / 2. Pillar A)

### Phase 999.9: Shadows and lighting baseline: cascaded and contact shadows, clustered lights, AO, GI staging (PROMOTED)

Promoted to milestone v1.4 Lighting and atmosphere, Phases 25 and 26 (2026-12-06); virtual shadow maps, dynamic GI beyond probe stage one, DoF, motion blur and AA selection remain future work. Detail: `.planning/research/advanced-engine-roadmap.md` (section 3. Pillar B)

### Phase 999.10: Atmosphere and volumetrics upgrade; HDR, tonemapping, bloom, TAA and upscaling, OIT (PROMOTED)

Promoted to milestone v1.4 Lighting and atmosphere, Phases 27 and 28 (2026-12-06); virtual shadow maps, dynamic GI beyond probe stage one, DoF, motion blur and AA selection remain future work. Detail: `.planning/research/advanced-engine-roadmap.md` (section 4. Pillar C)

### Phase 999.11: Virtualized (cluster) geometry and virtual texturing (long-term research) (BACKLOG)

**Goal:** A7, E4, B2; multi-year, wgpu limits noted. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 2. Pillar A)

### Phase 999.12: Animation and content: skeletal animation, blend trees, IK, morph targets, decals, water (BACKLOG; water promoted to v1.16 Phase 87)

**Goal:** D2, D3, D5, D8. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 6. Pillar D)

### Phase 999.13: Runtime platform: ECS benchmark decision, input, audio, pluggable physics and scripting, retained UI (BACKLOG)

**Goal:** Pillar F; needs user approval of scope wording. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 8. Pillar F)

### Phase 999.14: Tooling and DX: runtime inspector then editor, hot shader reload, templates, web (WebGPU) and mobile CI (BACKLOG)

**Goal:** Pillar G. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 9. Pillar G)

### Phase 999.15: Open-source readiness: contributing docs, governance, semver policy, plugin API, release and security process, example games (BACKLOG)

**Goal:** Pillar H. Vision backlog, not committed; scope wording awaits user approval.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/advanced-engine-roadmap.md` (section 10. Pillar H)

### Engine architecture review backlog (999.16 to 999.33)

Candidates from the internal engine architecture review (`.planning/research/engine-architecture-review.md`). Grouped by theme; they are concrete first slices of the coarser 999.3-999.15 items and remain vision backlog, not committed scope. Items already covered by 999.3-999.15 (shadows and clustered lights 999.9, PBR and mesh LOD 999.8, GPU particles and skinning 999.6, animation 999.12, TAA and volumetrics 999.10) are intentionally not repeated.

Theme: Rendering

### Phase 999.16: Render graph carries the real frame (PROMOTED)

Promoted to milestone v1.3 Renderer foundations, Phase 22 (2026-12-06).

### Phase 999.17: Debug draw and per-pass debug groups (BACKLOG)

**Goal:** World-space lines, boxes, spheres, frusta and text with lifetimes and depth control, plus debug groups per graph pass; first uses: LOD cell bounds, cull frusta, streaming pins. Complements 999.14 (frame capture and debug views).
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 2.2)

### Phase 999.18: Material variant strategy and shader module composition (BACKLOG)

**Goal:** Decide keyed pipeline specialisation, async prewarm and WGSL composition before PBR, IBL, shadows and clustered lights are added; feeds 999.8 and 999.9.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 2.4)

### Phase 999.19: Dynamic BVH and instance-level culling (BACKLOG)

**Goal:** The hash grid is 8x to 24x slower than a scan on updates (ADR-0006); add a refit BVH for CPU queries, picking and instance culling, benchmarked against the grid. Feeds 999.4 and 999.8.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 2.3)

Theme: Runtime foundation

### Phase 999.20: Engine clock and fixed-step timeline (PROMOTED)

Promoted 2026-12-11: already shipped as ADR-0030 (`engine_core::Timeline`); nothing left to promote.

(original text follows)

**Goal:** Plain value type: real vs game time, dt clamp, pause, single-step, slow motion, fixed-step accumulator with a step cap, integer ticks. P0, size S; unblocks physics, animation, replay and the debug camera (touches 999.13).
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 3.1)

### Phase 999.21: Update stages, typed events and entity data (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.7, Phase 37 (first slice; entity data stays backlog).

(original text follows)

**Goal:** Define stage order and the last-frame-read rule in the SDK, typed per-frame event queues and typed per-entity data, plus a game-shaped benchmark that feeds the ADR-0017 follow-up; revisit trigger becomes "before adopters depend on `App::update`". First slice of 999.13.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 3.2)

### Phase 999.22: Job counters, scopes and work-helping wait (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.7, Phase 36.

(original text follows)

**Goal:** Join counters, a scoped fan-out/fan-in API, a helping `wait` (today `JobHandle::wait` blocks) and a thread-budget policy against rayon; per-job spans for the profiler panel. Part of 999.13.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 3.3)

### Phase 999.23: Input actions and gamepad (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.7, Phase 38 (gamepad device backend stays backlog).

(original text follows)

**Goal:** Action and axis maps with contexts, rebinding, dead zones, chords and gamepad, consuming raw platform events without leaking winit. Part of 999.13.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 3.4)

### Phase 999.24: Collision query trait and rebased-frame spike (BACKLOG, first slice promoted to v1.11 Phase 59 as COL-03)

**Goal:** Backend-agnostic ray cast, shape cast and overlap trait with a timing contract against the stages, first over the height function and scene bounds; short spike on physics in a rebased local f32 frame. Needs an ADR; relates to 999.13 and 999.2.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 3.5)

### Phase 999.25: API stability tiers and semver check (BACKLOG)

**Goal:** Mark experimental SDK surfaces, add `#[non_exhaustive]` where enums will grow and a semver-check job before the first release; also verify that apps run through the `Module` lifecycle. Moves part of 999.15 earlier.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 3.6)

Theme: Assets and tooling

### Phase 999.26: Shader hot reload with error overlay (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.8, Phase 42.

(original text follows)

**Goal:** Watch WGSL, validate with naga, swap pipelines on success, keep the old one and show the error on failure. P0, size S-M; the quick win of 999.14.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 4.1)

### Phase 999.27: Asset dependency graph, lifetime classes and post-load hooks (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.8, Phase 44.

(original text follows)

**Goal:** Composite assets with dependency tracking, lifetime classes beyond budget classes, a formal post-load step and reference patching by id; decide before 999.8 multiplies asset types.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 4.2)

### Phase 999.28: General cook tool and cooked formats (BACKLOG)

**Goal:** Incremental `cook` CLI (glTF to engine formats, texture compression, mesh LOD, content hashing) with versioned cooked formats, lifted from the `planetary-bake` shape. Pairs with 999.8.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 4.2)

### Phase 999.29: Asset source abstraction (BACKLOG)

**Goal:** One trait for where bytes come from (directory, pack, memory, web) with per-user and shipped roots and prioritised async reads on `engine-jobs`; precondition for the web target in 999.14.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 4.2)

### Phase 999.30: Scene description format and save/load (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.8, Phase 43.

(original text follows)

**Goal:** Versioned serde scene files with asset references by `AssetId`; foundation for templates, a runtime inspector and any later editor (999.14); decide the derive-based property schema early.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 4.3)

Theme: Diagnostics

### Phase 999.31: Runtime variables and developer console (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.8, Phase 41.

(original text follows)

**Goal:** Typed, ranged, documented variable registry with a per-user layer and an egui console; turns the planetary app's CLI flags into live-tunable variables. Needs an ADR revisiting the read-only overlay rule (ADR-0018).
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 5.1)

### Phase 999.32: Panic hook, crash report and CPU memory accounting (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.7, Phase 39.

(original text follows)

**Goal:** Written error policy, a panic hook dumping recent logs, frame stats, adapter info and the last diagnostics snapshot, per-subsystem CPU memory counters, and a per-frame allocation measurement before any arena. Touches 999.15 (crash reporting).
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 5.2)

### Phase 999.33: In-process hierarchical profiler panel (PROMOTED)

Promoted 2026-12-11: promoted to milestone v1.7, Phase 40.

(original text follows)

**Goal:** Span ring and timeline panel in debug-ui showing jobs, streaming and render passes together, optional Tracy or puffin export via the profiling facade; extends 999.3 and Phase 16-01 telemetry.
**Requirements:** TBD
**Plans:** 0 plans
Detail: `.planning/research/engine-architecture-review.md` (section 5.3)

### Phase 999.34: Per-archetype crater layouts for generated planets (BACKLOG)

**Goal:** The same seed gives a different crater layout per archetype, so `--archetype` on one seed no longer yields recoloured copies of the same world (found while picking README gallery shots: rocky airless and desert share every large crater at every seed). Salt the crater (and basin) streams by archetype in `planetary-core`; keep `from_seed(seed, None)` picks and profile goldens (GEN-02) stable unless deliberately re-captured.
**Requirements:** TBD
**Plans:** 0 plans
Note: changes the rocky airless, desert and ice image and CPU-hash goldens (captured in Phases 19 to 21), so re-capture them as part of the phase and re-run the review routine (`docs/planet-review-routine.md`); refresh the README gallery seeds afterwards.

### Phase 999.35: GPU streaming carry-over from v1.5 (PROMOTED, partly done in v1.6)

Promoted to milestone v1.6 (Phases 33-35) on 2026-12-09. Still backlog: hex-topology detail kernel, WARP detail parity, VALIDATION.md and code review for phases 29-35.

### Phase 999.36: GPU cells that remove CPU work (BACKLOG)

**Goal:** Make a GPU path earn default-on (ADR-0050): drop the CPU mesh build and parent-vertex sampling for promoted cells (parent lattice from the detail output), a decode consumer (pack that stores the quantised payload plus a cross-tile bicubic and water-gate kernel, CELL-04), per-fragment colour tile sampling, higher promotion budgets during descent (only 36 to 41 dataset cells were promoted), a hardware handover run with `--gpu-gen all`, a per-thread worker timer for measurements.
**Requirements:** TBD
**Plans:** 0 plans
Note: CELL-03 and CELL-04 partial from v1.6. Detail: `.planning/milestones/v1.6-MILESTONE-AUDIT.md`, `.planning/research/gpu-e2e-measurement.md`.

### Phase 999.37: v1.7 remainder: engine foundations follow-ups (BACKLOG)

**Goal:** Close what v1.7 left partial or out: a gamepad device backend feeding `PadEvent` (999.23 remainder), typed per-entity data and events consumed by actions (999.21 remainder: input is not an event source yet), a jobs memory or queue-depth counter for `memory` (CRASH-02), a span per render-graph pass or a dynamic-name span path (SPAN-02), per-frame bars and pause/scrub in the profiler panel, optional Tracy or puffin export through the `profiling` facade, and the thread budget against rayon as code instead of policy (999.22). Not promoted: each needs a consumer first.
**Requirements:** TBD
**Plans:** 0 plans
Note: partials and limits are in `.planning/milestones/v1.7-MILESTONE-AUDIT.md`, ADR-0051 to ADR-0055 and `docs/limitations.md`.

### Phase 999.38: Engine demonstration: small German village with a tavern (PROMOTED)

Promoted to milestone v1.17, Phases 90-96 (2026-12-14) on instruction, with Rust-generated geometry instead of Blender or Sculta (none is installed).

(original text)

**Goal:** A showcase scene that exercises the renderer, physics, scripting and materials together: half-timbered houses around a market square, a well, a church, a stream and mill, and a tavern lit from inside (clustered lights, firelight against a cold dusk, volumetric haze), cobble, plaster, timber, thatch and iron materials, snow and wet variants through the material state system, tavern props with physics (barrels, tankards that shatter, a skittles game), animated props (swinging sign, smoke, waterwheel) and a scripted camera tour. First of the two demonstration scenes; models are built with the headless tools (Blender CLI or Sculta, GLB output only; Sculta is GPL-3.0 so it stays an external tool and is never linked).
**Requirements:** TBD
**Plans:** 0 plans
Note: 999.39 is promoted (v1.16 Phases 83-89, foundations done); scope wording awaits user approval.

### Phase 999.39: Demonstration foundations: instance scatter, image-based lighting, full glTF materials, water (PROMOTED)

Promoted to milestone v1.16, Phases 83-89 (2026-12-14), together with 999.8 and the water item of 999.12.

**Goal:** What both demonstration scenes need and the engine lacks: instance scatter and foliage (999.8: trees, grass, rice), image-based lighting, glTF materials that keep their PBR maps on import, mesh level of detail, and a water surface (reflection, refraction, shoreline) with a use in the moat, river and stream. Includes a content pipeline note: headless model generation to GLB, asset sidecars with licences.
**Requirements:** TBD
**Plans:** 0 plans
Note: overlaps 999.8 and the water item in 999.12; promote them together. Scope wording awaits user approval.

### Phase 999.40: Engine demonstration: medieval Japanese castle town (BACKLOG)

**Goal:** Second demonstration scene: a castle on a stone-walled hill with a moat, a main street of townhouses, a temple and torii gate on the slope, cedars, rice paddies and a river outside the walls. Shows long dawn and dusk shadows, mist, lantern-lit night streets, rain driving the wet-surface material state, water reflections, level-of-detail terrain, a gate that opens by script, breakable pots and roof tiles (fracture) and a scripted tour. Start with a simple three-tier keep and one roof profile.
**Requirements:** TBD
**Plans:** 0 plans
Note: 999.39 is promoted (v1.16 Phases 83-89, foundations done) and this benefits from 999.38 (the building kit). Scope wording awaits user approval.

### Phase 999.41: Demonstration launcher and tour (BACKLOG)

**Goal:** One launcher that lists and starts the demonstrations (planet flight, material lab, pool game, scripted demos, material behaviours, the two scenes) with a scripted tour mode and a flag to record a replay or a video frame sequence, so a visitor sees every pillar without reading flags.
**Requirements:** TBD
**Plans:** 0 plans
Note: scope wording awaits user approval.
