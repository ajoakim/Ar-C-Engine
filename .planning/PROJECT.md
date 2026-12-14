# General-Purpose 3D Engine

## Previous Milestone (detail): v1.10 Material lab II: photographic materials (shipped 2026-12-12)

**Goal:** The material lab renders a photographic 3x3 PBR material-ball sheet (real CC0 scans, deep relief, image-based lighting, bright rim light with a dark side) on CPU and GPU, quickly, behind a regression gate.

**Delivered:**
- CC0 texture import tool with licence records and nine real materials at 512 px (Phase 52); 3x3 reference sheet, labels, presets, live switcher (Phase 53)
- Exact-silhouette parity fix, threaded CPU renderer and BVH (Phase 54); mips, AO and procedural environment lighting (Phase 55)
- Deep parallax, height self-shadow, true displacement, sinusoidal poles, metered exposure (Phase 56)
- Visual regression gate with negative controls and golden regeneration with a contact sheet (Phase 57)

## Current Milestone: none (v1.14 Scripting and material simulation shipped 2026-12-13)

A sandboxed, deterministic Rhai script layer with hot reload, a host layer under `apps/`, a pool game whose rules are a script, one surface definition that drives physics and look with wet, worn and hot state, and breakable glass and ceramic (ADR-0087 to ADR-0093). Next milestone not chosen.

## Previous Milestone: v1.13 Pool game: force and prediction (shipped 2026-12-13)

Force control (meter, readout, fine and coarse, mouse pull-back) and a shot prediction two interactions deep from the real solver on a clone, drawn on the table (ADR-0084 to ADR-0086).

## Previous Milestone: v1.12 Pool game: look and play (shipped 2026-12-13)

PBR surfaces in the lit path, a pool window with that look, a cue with aiming, ball in hand and replayable sessions (ADR-0080 to ADR-0083).

## Previous Milestone: v1.11 Physics foundations (details)

**Goal:** A small deterministic rigid-body physics extension (`extensions/physics`, ADR-0073: in-house solver, not rapier) that runs a pool game: spheres, planes and boxes, fixed timestep, friction, spin, rolling and per-material restitution, with a visible result in every phase.

**Target features:**
- Physics extension crate, fixed-step world on the engine timeline, shapes, debug draw (Phase 58)
- Broadphase, narrow phase, ray and overlap queries, time of impact (Phase 59)
- Sequential-impulse solver, friction and restitution per material pair, determinism gate (Phase 60)
- Sliding, rolling, spin, ball-ball throw and cushion-height contact (Phase 61)
- Pool table demo: cue strike, rack, pockets, materials, headless PNGs and live (Phase 62)
- Replay, visual regression gate, bench and milestone gate (Phase 63)

Out of scope: scripting, soft bodies, skeletal animation, joints and vehicles, rapier, multithreaded step.

## What This Is

An open-source, general-purpose 3D engine written in Rust, designed to support applications ranging from conventional 3D games and simulations to planetary-scale visualization, scientific applications, and other specialized spatial environments. The initial development effort uses planetary-scale rendering and exploration as its primary reference implementation — an architectural stress test — while a conventional 3D scene serves as a secondary reference use case validating that the engine core remains useful without planetary systems.

## Core Value

The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.) — specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

## Current State

Shipped v1.0 (2026-11-27), v1.1 (2026-12-05), v1.2, v1.3 and v1.4 (all 2026-12-06), v1.5 (2026-12-08), v1.6 (2026-12-10), v1.7 and v1.8 (both 2026-12-11) and v1.9, v1.10 and v1.11 (all 2026-12-12). v1.0: about 55,300 lines of Rust across a tiered Cargo workspace (core, platform, render, world/spatial/assets, jobs/streaming/procedural, SDK, debug-ui, planetary extension), two SDK-only reference apps (conventional-3d, planetary-app) and ADRs 0001-0019. All 45 v1 requirements are complete; milestone accepted with tech debt (see `.planning/v1.0-MILESTONE-AUDIT.md`). The planetary reference runs on an H3-inspired hex topology with the cube-sphere kept as oracle.

## Milestone gap note: none between v1.11 and the next (v1.11 shipped 2026-12-12)

Next milestone not chosen. Candidates: 1K-2K scans in the GPU pass (packing or several texel bindings), anisotropic filtering, subsurface and clearcoat, an HDRI environment, a Linux golden regeneration and a CI run of v1.10, console text entry (HOT-02, needs platform text input), reload for the remaining render pipelines, input to events wiring, GPU cells that remove CPU work (999.36), 999.37 remainder, GRAPH-02, AO-01, VOL-02, sky-view table, hex GPU kernels, cook tool (999.28), asset sources (999.29), semver tooling (999.25), a cue and squirt model, a pool aiming UI, a zero-allocation step, joints and convex hulls.

## Previous Milestone: v1.11 Physics foundations (shipped 2026-12-12)

A deterministic in-house rigid-body extension (`extensions/physics`: world, collision, solver, friction, spin, materials), a pool table with cue strike, pockets, PNG sequences and a live window, replay traces, a picture gate with negative controls, benches and an allocation check (ADR-0073 to ADR-0079). No squirt or cue model; the step still allocates temporaries.

## Earlier Milestone: v1.10 Material lab II: photographic materials (shipped 2026-12-12)

A photographic 3x3 sheet of nine CC0 scans on CPU and GPU: importer and licence sidecars, presets, labels and a live switcher, an exact-silhouette parity fix, a threaded renderer with a BVH, mips, AO and procedural environment lighting, deep parallax with self-shadow and true displacement, sinusoidal poles, metered exposure, and a visual regression gate with negative controls (ADR-0066 to ADR-0072). Scans are 512 px; no anisotropy, subsurface, clearcoat or bloom.

## Earlier Milestone: v1.9 Quality and material lab (shipped 2026-12-12)

A headless, golden-testable material lab (material files and texture sets, CPU reference and WGSL PBR renderers with software-adapter goldens, live viewer, GLB models), the asset graph wired to residency with checked scene loads, render-pipeline hot reload, and a code review with VALIDATION files for phases 36-44 that fixed real bugs (ADR-0060 to ADR-0065). HOT-02 console text entry deferred.

## Earlier Milestone: v1.8 Content and tooling (shipped 2026-12-11)

Iteration and content handling in the general core: typed runtime variables with ranges, change observation, a per-user file, `ARC_VARS` and a command interpreter (ADR-0056); shader hot reload with naga validation, a pipeline swap that keeps the old pipeline on error and overlay notes, opt-in via `ARC_SHADER_RELOAD` (ADR-0057); a versioned, size-capped ron scene file with exact `World` round trip and typed errors (ADR-0058); an asset dependency graph with lifetime classes and a post-load hook (ADR-0059). 15 of 15 requirements are satisfied; shader reload covers only single-file compute kernels. Accepted tech debt: `.planning/milestones/v1.8-MILESTONE-AUDIT.md` (no VALIDATION or code review for 41-44, full workspace tests not run for 43-44, features not yet consumed by the reference apps).

## Earlier Milestone: v1.7 Engine foundations (shipped 2026-12-11)

The general core is useful beyond planets: `JobCounter`, a helping wait and an ordered `map` in `engine-jobs` (ADR-0051), typed double-buffered events with a declared stage order (ADR-0052), input actions with contexts, chords, dead zones, rebinding and ron (ADR-0053), a panic hook with a crash report, recent log and CPU memory counters plus the written error policy (ADR-0054), and an in-process span ring with a debug-ui profiler panel, free when off (ADR-0055). 14 of 16 requirements are satisfied; CRASH-02 (no jobs memory counter) and SPAN-02 (no per-pass spans, no per-frame timeline) are partial. Accepted tech debt: `.planning/milestones/v1.7-MILESTONE-AUDIT.md`, backlog 999.37. No planetary code, ECS, physics or GPU path was added. Candidates next: GPU cells that remove CPU work (999.36), 999.37 remainder (gamepad backend, entity data, per-pass spans), GRAPH-02, AO-01, VOL-02, sky-view table, hex GPU kernels, virtual texturing, collision trait (999.24), shader hot reload (999.26).

## Previous Milestone: v1.6 GPU cell completion and debt cleanup (shipped 2026-12-10)

Synthesised colour reaches the drawn vertex buffer (vertex rate) and the uv and geomorph target of cube cells come from a kernel, each with a CPU twin, a per-field tolerance table and a mesh-level pair comparison; the whole GPU-built vertex buffer matches the CPU mesh word by word. One honest end-to-end measurement (cube and the real dataset, cold and warm, process CPU and working set) showed no win: render-thread time is equal or slightly higher, total CPU is equal or up to 23 % higher, so every `--gpu-gen` path stays default off (ADR-0050). 10 of 12 requirements are satisfied; CELL-03 (the CPU mesh is still built and drawn first) and CELL-04 (no decode consumer, reason in ADR-0049) are partial. Accepted tech debt: `.planning/milestones/v1.6-MILESTONE-AUDIT.md`, backlog 999.36. Previous: v1.5 GPU generation and streaming, v1.4 Lighting and atmosphere, v1.3 Renderer foundations and v1.2 Planet Generator. Design source: `.planning/research/advanced-engine-roadmap.md`.

## Requirements

### Validated

- ✓ Modular Rust workspace with enforced crate boundaries and dependency direction — v1.0
- ✓ Engine lifecycle, configuration, module registration and minimal public SDK — v1.0
- ✓ World/entity/transform/identity with multiple coordinate spaces and high-precision `WorldPos` — v1.0
- ✓ Rendering framework with replaceable backend boundary, render graph and geometry-agnostic extraction — v1.0
- ✓ Pluggable spatial interfaces with camera-relative transforms and origin rebasing — v1.0
- ✓ Asset/resource lifecycle with stable IDs and CPU/GPU residency states — v1.0
- ✓ Job scheduling and async streaming with priority, cancellation, coarse fallback and budgets — v1.0
- ✓ Deterministic, independently seeded procedural generation framework — v1.0
- ✓ Planetary extension (stable cell IDs, hex/cube topologies, planetary camera, orbit-to-surface) — v1.0
- ✓ Screen-space-error terrain LOD, crack-free, never blocking render — v1.0
- ✓ Two reference applications on the public SDK — v1.0
- ✓ Diagnostics, tests (unit, integration, perf, image-diff) and ADRs for open decisions — v1.0

- ✓ Seeded planet profile, `--planet-seed` / `--archetype` selection, rocky airless, desert and ice archetypes — v1.2
- ✓ Render graph carries the real frame: declared passes, lifetimes, per-pass flags and timing — v1.3 (GRAPH-02 transient pooling partial: glare and bloom only)
- ✓ Capability negotiation, compute framework, CPU/GPU parity harness, timestamp profiler with CPU fallback — v1.3 (PROF-01 partial: RT/denoise internals)
- ✓ GPU-driven rendering: instancing, GPU cull to indirect draws, optional multi-draw, HZB occlusion, 100k instances — v1.3
- ✓ Light model (directional, point, spot), cascaded and contact shadows, planetary sun and shadow feed — v1.4 (SHAD-02 sweeps not proptest; SHAD-04 tested to an 80 m wall)
- ✓ Clustered lights in compute with CPU twin and fallback, shadowed local lights (4 lights, 24 tiles), GTAO, baked probe ambient (GI stage one, ADR-0039) — v1.4 (AO-01 partial: composited after the lit passes)
- ✓ TAA with temporal upscaling, weighted blended OIT, tone-map set, 3D LUT grade, histogram auto-exposure — v1.4 (reviewed on synthetic scenes)
- ✓ Generic atmosphere description with compute tables, aerial perspective, per-archetype planet parameters, froxel volumetric fog — v1.4 (VOL-02 partial; sky-view table unconsumed)

- ✓ GPU-decodable tile payload, generic decode kernel and slot residency; GPU terrain detail and normals kernel; GPU colour synthesis with per-adapter output; non-blocking promotion-on-ready streaming stage, hitch harness and parity table, all default off — v1.5 (TER-03 partial: morph targets and uv CPU-only; COL-04 partial: colour tiles not drawn; no end-to-end speedup measured)

- ✓ Colour tiles in the draw path at vertex rate with mesh-level pair comparison, GPU cell uv and geomorph target kernels with a whole-vertex-buffer ledger, end-to-end measurement and verdict, all `--gpu-gen` paths default off — v1.6 (CELL-03 partial: CPU mesh still built; CELL-04 partial: no decode consumer)
- ✓ Job counters and helping wait, typed events and stage order, input actions, crash report and CPU memory counters, in-process profiler panel — v1.7 (CRASH-02 partial: no jobs counter; SPAN-02 partial: no per-pass spans)
- ✓ Photographic material lab: CC0 import and nine scans, reference sheet, threaded CPU renderer with BVH, mips, AO and environment lighting, deep parallax with self-shadow and displacement, visual regression gate — v1.10 (scans at 512 px; no anisotropy, subsurface, clearcoat or bloom)
- ✓ Material files and texture sets, CPU and GPU PBR material lab with goldens and live viewer, GLB models in the lab, asset graph wired to residency with checked scene loads, render-pipeline hot reload, review and VALIDATION of 36-44 — v1.9 (HOT-02 console text entry deferred)
- ✓ Runtime variables and command interpreter, shader hot reload with error overlay, versioned scene file with save/load, asset dependency graph with lifetime classes — v1.8 (shader reload limited to single-file compute kernels; scene asset refs and graph not wired to residency)

### Active

Carried backlog candidates for later milestones. Carried candidates: 1K-2K scans in the GPU pass, anisotropic filtering, subsurface, clearcoat, HDRI, HOT-02 console text entry, remaining render-pipeline reload, 999.36, 999.37, GRAPH-02, AO-01, VOL-02.

### Out of Scope (P0)

- Editor / visual development environment — deferred until runtime and SDK stabilize
- Physics engine integration — future phase, optional capability
- Gameplay scripting / scripting VM — future capability, not committed before evaluation
- Large-scale ECS commitment — ADR-0017 spike did not justify adoption; revisit on evidence
- Full geospatial data ingestion pipeline (NASA/USGS/Copernicus/etc.) — P2
- Persistent world editing / modification overlays — P2
- Full weather, day-night cycle, seasons, clouds — later phases
- Plugin marketplace / dynamic plugin loading / external plugin ABI — deferred until a real requirement emerges
- Ray tracing / advanced GPU-driven rendering — future rendering capabilities
- Advanced simulation, comprehensive animation system — future phases

## Context

This project starts from a single source document: `HLD.md` (v2.0, ~2,257 lines), the High-Level Design authored as an architecture proposal and foundation for implementation. The HLD's Section 22 ("First Coding-Agent Assignment") is the immediate implementation target: bootstrap a Rust workspace and deliver a working prototype (engine core, SDK foundation, rendering, spatial, planetary extension, terrain LOD, async generation/streaming, diagnostics, tests, docs) validated by two reference applications. Section 23 lists open technical decisions (rendering API, ECS, spatial backends, planet LOD/transition technique, etc.) that must be resolved through early P0 prototyping and benchmarking rather than assumed. Section 24's guiding statement: "Build a general-purpose engine that provides stable foundational capabilities and extensible interfaces. Validate those capabilities through demanding reference applications, beginning with planetary-scale rendering, while ensuring that specialized implementations remain independent of the engine core."

## Constraints

- **Tech stack**: Rust is the primary and only implementation language for the engine core, SDK, and extensions.
- **Architecture**: Engine core must not depend on planetary topology, terrain generation, geographic datasets, a particular physics engine, or a particular editor (HLD §5.1).
- **Architecture**: Planetary-specific functionality must live only in the planetary extension, never in the general engine core (HLD §22.4).
- **Performance**: Rendering must never block synchronously on terrain generation or loading; generation/streaming must be asynchronous (HLD §22.4, §12.8).
- **Scope discipline**: No premature ECS, physics, scripting, editor, plugin marketplace, geospatial ingestion, weather/day-night, or ray tracing commitments in P0 (HLD §22.4).
- **Simplicity**: Prefer simple, measurable implementations; avoid abstractions with no current use or clear architectural justification (HLD §22.4).
- **Documentation**: Assumptions, limitations, and architectural decisions (ADRs) must be recorded as work proceeds (HLD §22.4).

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Use GSD (get-shit-done) as the multi-agent planning/execution workflow | User confirmed GSD is a good fit for phased, multi-agent development of this engine | ✓ Good (v1.0) |
| Granularity: Standard (5-8 phases, 3-5 plans each) | Balanced phase size for a project of this scope | ✓ Good (v1.0) |
| Execution: Parallel plans where independent | Speeds up independent deliverables (e.g., core vs. rendering vs. spatial) | ✓ Good (v1.0) |
| Commit planning docs to git | Full traceability of planning artifacts | ✓ Good (v1.0) |
| Research/Plan-check/Verifier agents enabled | Extra quality gates before/after each phase | ✓ Good (v1.0) |
| Model profile: Balanced (Sonnet) | Good quality/cost ratio for most agents | ✓ Good (v1.0) |
| Planet topology: H3-inspired hex grid (half-cell, 4-children nested scheme) instead of cube-sphere; real H3 rejected (non-nesting children leave ~7% gaps; needs trig) | User's original inspiration was Uber H3 (hex gives way to its parts on descent, aggregates on ascent). Research (HEX-TOPOLOGY.md) found a nested half-cell scheme that fits ADR-0008 exact arithmetic; cube-sphere kept behind a `Topology` trait as oracle/fallback; sphere spikes with a go/no-go gate before the full build; Nanite ideas borrowed (tight bounds, error rule, culling) but no cluster DAG yet. Decided 2026-11-25 after the Phase 7 flight found detail not streaming in | ✓ Good (v1.0, ADR-0011) |
| Rendering API, ECS, spatial backends, planet LOD/transition technique | Decided via prototypes/benchmarks: wgpu (ADR-0005), hash-grid spatial (ADR-0006), no ECS in P0 (ADR-0017), geomorphing (ADR-0014) | ✓ Good (v1.0) |
| Hex planet topology: aperture-4 half-cell hierarchy on an icosahedron, gnomonic exact-op projection, `Topology` trait with cube-sphere as oracle (ADR-0011) | Hex cells give the visible LOD unit without H3 gaps or trigonometry in the deterministic path; proven by coverage and seam proofs and the full scripted descent at real defaults | ✓ Good (v1.0) |
| Atmosphere as limb-ring mesh, not shader pass (ADR-0019) | Cheapest minimal atmosphere meeting PLAN-08; user override accepted | ⚠️ Revisit if a true scattering pass is wanted |
| Seeded planet profile from independent streams, three archetypes in the planetary extension only (ADR-0033) | Same seed gives the same planet on every platform; changing one parameter never reshuffles others; core untouched | ✓ Good (v1.2; Linux/macOS golden run pending) |
| Render graph, compute framework and GPU-driven draw live in the generic render crates; every GPU path off by default with a CPU twin (ADR-0034, 0035, 0036) | Features compose without hand-ordered passes; parity harness and image goldens keep CPU the truth; multi-draw benchmarked and left unused | ✓ Good (v1.3; GRAPH-02 and PROF-01 partial) |
| Lighting, shadows, AO, TAA, OIT and atmosphere live in the generic render crates as flagged graph passes, off by default with a CPU reference; planet parameters only in the planetary extension (ADR-0037 to ADR-0043) | Features compose through the frame graph; GI staged (probes first, ADR-0039); AO is a post composite because there is no depth pre-pass (ADR-0038); fog is froxel compute with cloud layers left in the planetary extension (ADR-0043) | ✓ Good (v1.4; AO-01 and VOL-02 partial) |
| GPU tile work is cosmetic, asynchronous and parity-tested against its CPU twin; a path defaults on only if a recorded benchmark shows a win (ADR-0044 to ADR-0047) | CPU stays the truth for collision, goldens and caches; render never waits on a GPU result (fences polled, promote on ready); kernels and residency generic in `engine-render-wgpu`, planet rules only in the planetary extension; all paths shipped default off because no end-to-end win was measured | ⚠️ Revisit when GPU-built cells (morph targets, uv) remove the CPU mesh build; TER-03 and COL-04 partial |
| GPU cell work stays opt-in until it removes CPU work (ADR-0048 to ADR-0050) | Colour at vertex rate and GPU-built uv and morph targets are correct and parity-tested, but the worker still builds the CPU mesh, so measured render-thread and total CPU time are equal or higher (dataset `all` +23 % CPU) | ⚠️ Revisit when the CPU mesh build is skipped for promoted cells (999.36) |
| Runtime foundations stay plain values in general crates (ADR-0051 to ADR-0055) | Counters, event queues, action maps, crash hook and span ring are small, tested, opt-in or free when off, and add no dependency or ECS | ✓ Good (v1.7); gamepad backend, entity data and per-pass spans deferred (999.37) |
| The material lab keeps new shading behind opt-in sheet fields with the old behaviour as default; CPU twin and WGSL stay identical, and parity bounds come from measured noise floors, never loosened (ADR-0066 to ADR-0072) | Old goldens never move; every divergence was root-caused (silhouette coverage, branch flips) | ✓ Good (v1.10); Linux and CI unmeasured |
| egui debug overlay confined to debug-ui and an optional SDK feature (ADR-0018) | Diagnostics without egui leaking into core | ✓ Good (v1.0) |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-13 after v1.13 milestone*
