# Engine Architecture Review (internal gap analysis)

Status: research / backlog input, created 2026-12-01. Nothing here is committed scope; the candidate items are filed as backlog entries 999.16 to 999.33 in `.planning/ROADMAP.md`.

Purpose: an internal review of the codebase against what a production-grade, general-purpose engine usually needs, written as our own analysis. Every "what we have" statement below was checked against the code on 2026-12-01. Where an item overlaps existing backlog entries (999.3 to 999.15) or the pillar ids in `advanced-engine-roadmap.md`, the overlap is named instead of duplicated.

Reading rules:
- Priority: P0 = cheap and prevents rework, or blocks stated priorities; P1 = next milestone; P2 = later; Skip = deliberately not.
- Size: S = days, M = 1-3 weeks, L = about a month, XL = multi-month.
- Home: CORE = a general-purpose `crates/engine-*` crate, EXT = an extension family under `extensions/`, TOOL = tooling outside the tier rules (xtask or a separate binary). Core never learns about extensions (CLAUDE.md, HLD 5.1, 22.4).
- Scope discipline still applies: items touching the physics and scripting boundaries, and anything that changes ADR-0018's "read-only overlay" rule, need a short ADR and user approval of wording first.

## 1. Top ten findings

| # | Finding | Prio | Size | Home | Backlog |
|---|---------|------|------|------|---------|
| 1 | The render graph is mostly nominal: `RenderGraph::main_p0` declares one pass; HDR post, atmosphere, GPU cull and ray tracing are sequenced by hand in the wgpu backend | P0 | L | CORE (graph in engine-render, executor in engine-render-wgpu) | 999.16 |
| 2 | No clock or timeline abstraction: no dt clamp, no fixed-step accumulator, no pause or single-step, no game time versus real time | P0 | S | CORE | 999.20 |
| 3 | Shader hot reload is absent and is the cheapest iteration-speed win | P0 | S | CORE (render-wgpu) | 999.26 |
| 4 | ADR-0017 (no ECS) stands, but its revisit trigger should be "define update stages and events before adopters depend on `App::update`", backed by a game-shaped benchmark | P1 | M-L | CORE (engine-sdk, engine-world) | 999.21 |
| 5 | The job system lacks dependency edges, join counters and a work-helping wait; `JobHandle::wait` blocks the calling thread | P1 | M | CORE (engine-jobs) | 999.22 |
| 6 | The asset layer lacks a dependency graph, lifetime classes beyond budgeted classes, post-load hooks, cooked formats and a cook tool | P1 | L | CORE + TOOL | 999.27, 999.28 |
| 7 | No debug draw, no runtime variables, no console: behaviour is tuned through CLI flags and CSVs; the overlay is read-only | P1 | M | CORE + debug-ui | 999.17, 999.31 |
| 8 | The hash grid is slow for moving objects (our own benchmark: 8x to 24x slower than a linear scan on updates); a dynamic BVH is the likely answer | P1 | M-L | CORE (engine-spatial) | 999.19 |
| 9 | There is no physics-seam trait (a backend-agnostic collision query); planet-scale f64 rebasing for physics is original design work | P1 (trait) / P2 (adapters) | M / L | CORE (trait) + EXT (adapters) | 999.24 |
| 10 | Input is raw events only (no action maps, rebinding or gamepad); there is no panic hook or crash report and no per-subsystem CPU memory accounting | P1 | M | CORE | 999.23, 999.32 |

Strengths to protect: determinism and golden-hash testing (ADR-0008), the f64 world with camera-relative rendering and origin rebasing (ADR-0004), crate-level dependency enforcement (ADR-0003, xtask and cargo-deny), the null backend plus software-adapter image diffs, GPU residency budgets with per-frame upload caps, and replayable flight paths with CSV telemetry. Third-party isolation (winit only in `engine-platform`, wgpu only in `engine-render-wgpu`) is the single most valuable adopter-protection mechanism and should stay mechanically enforced.

## 2. Rendering

### 2.1 Render graph carries the real frame (finding 1)

What we have: `engine-render/src/graph.rs` is a pure data structure with named passes, declared reads and writes, topological ordering and cycle detection. The SDK runtime compiles `RenderGraph::main_p0()` (one pass named `main`, writing backbuffer and depth). The real work happens elsewhere: `engine-render-wgpu/src/post.rs` (about 1.5k lines) records the HDR chain, atmosphere, clouds, bloom and composite through a private `pass_timed` helper, and `backend.rs` (about 1.5k lines) records the main pass and the GPU cull kernel. Ray tracing passes live in the optional `rt` module.

What is missing: passes declared in the graph with resource descriptions (size, format, lifetime class: transient, persistent, imported, history), transient texture pooling and aliasing, per-pass enable flags, culling of unused passes, and GPU timing keyed by graph pass name (timestamps already exist in `gpu_timing.rs`). History resources matter for the planned temporal denoiser (plan 16-04); each new GPU-driven or ray-traced feature otherwise multiplies hand-ordered code.

Recommendation: keep the graph GPU-type-free in `engine-render`; make it the only way to schedule a pass; migrate pass by pass behind image-diff goldens so each step is verifiable. Risk: medium-high, because it rewrites the backend's inner loop. Priority P0, size L, home CORE. Overlaps 999.3 (minimal render graph) and 999.4.

### 2.2 Debug draw and pass debug groups

What we have: an egui overlay of a read-only `DiagnosticsSnapshot`, wgpu labels on resources, GPU timestamp telemetry. What is missing: world-space debug primitives (lines, boxes, spheres, frusta, text) with lifetimes and depth control, and consistent debug groups per graph pass so vendor capture tools read cleanly. First uses: LOD cell bounds, cull frusta, selected cut, streaming pins. P1, M, CORE (command buffer in engine-render, pass in render-wgpu). Overlaps 999.14 (frame capture and debug views).

### 2.3 Visibility structure for many dynamic objects (finding 8)

What we have: terrain visibility via screen-space-error LOD with horizon and frustum culling, an optional GPU culling kernel with a CPU twin (ADR-0028), and a generic hash grid with a linear-scan oracle (ADR-0006). ADR-0006 records that updates are the weak point: moving 10 percent of entities and back is 8x to 24x slower than a linear scan at every N, because the grid re-buckets cells and maintains an ordered map.

What is missing: a structure that handles moving objects well. A dynamic BVH (build, refit, frustum and ray queries) fits ordinary scenes, picking, ray casts and ray-tracing instance selection; it also feeds instance-level GPU culling. Benchmark against the grid before replacing it. P1, M-L, CORE (engine-spatial). Overlaps 999.4 (instancing, GPU culling) and 999.8 (instance scatter).

### 2.4 Materials and shader strategy

What we have: a `Material` struct, lit and unlit pipelines, WGSL compiled in with `include_str!`, a pipeline set keyed by vertex layout. What is missing: a decided variant strategy (keyed specialisation to cached pipelines, async prewarm, avoid a runtime-branching ubershader), shader module composition (WGSL has no include; `wesl` is deferred in the stack), parameter reflection, pipeline cache persistence. Decide this before adding PBR, IBL, shadows and clustered lights. P1, M, CORE. Overlaps 999.8 and 999.9.

### 2.5 Items already covered by the backlog

Cascaded shadows, clustered lights, AO and GI staging are 999.9; PBR/IBL and mesh LOD are 999.8; TAA, upscaling, OIT and volumetrics are 999.10; GPU particles and skinning are 999.6; cluster geometry is 999.11 (long-term). Draw-list sort keys and a depth pre-pass are P2 and should be measured first, since indirect GPU draws reduce the value of CPU sorting.

## 3. Runtime foundation

### 3.1 Clock and fixed-step timeline (finding 2)

What we have: the runtime measures an `Instant`-based frame delta and passes `dt` to `App::update(dt, scene)`; the planetary app has `--time-scale` and deterministic replay of recorded paths. A search finds no dt clamp, no fixed-step accumulator and no pause or single-step.

What is missing: a plain value type in engine-core giving real time, game time, a scale, pause, single-step, a dt clamp (so a breakpoint, window drag or stall does not produce one enormous frame that misbehaves in free-flight smoothing and velocity-based streaming lookahead), a fixed-step helper with a maximum-steps-per-frame cap, and an interpolation factor for rendering. Prefer integer ticks with a derived f64 delta so replays do not drift. Keep it a value type, not a global. P0, S, CORE. Unblocks physics, animation, replay and the debug camera.

### 3.2 Update stages, events and entity data (finding 4)

What we have: `engine_world::World` (generational ids, f64 transforms in frames, hierarchy, dirty tracking, no per-entity data beyond transforms) and a single `App::update` callback plus the per-frame `gpu_frame` hook. ADR-0017 measured transform storage only. Its revisit trigger (b) already names "system scheduling" but our measurements cannot answer it.

Finding: the decision to defer an ECS stands. The larger risk is shipping an `App::update` callback with no stage order that every adopter bakes into their games and that cannot later change without breakage. Recommendation: before any ECS decision, define declared stages (input, pre-simulation, simulation, post-simulation, extract, render) with the ability for extensions to register work in a stage; write down the rule that reads of other objects see last-frame state unless explicitly ordered; add typed per-frame event queues (double-buffered, no callback webs, no string-keyed bus); add a way to attach typed data to entities and iterate it; run a game-shaped benchmark to feed the ADR-0017 follow-up. Reframe the revisit trigger as "define update stages and events before adopters depend on `App::update`". P1, M-L, CORE. Overlaps 999.13.

### 3.3 Job system (finding 5)

What we have: `engine-jobs` is a priority thread pool: `submit(priority, closure)` returns a `JobHandle` with cancel token, status and `wait`; pause and resume; panics caught; named workers. Verified: `JobHandle::wait` blocks the calling thread on a channel.

What is missing: join counters or latches, dependency edges or a small scoped fan-out/fan-in API, a work-helping wait (so a wait issued from a worker on a small pool cannot starve or deadlock), per-job spans recorded into diagnostics, and an explicit thread-budget policy against `rayon`, to avoid oversubscribing cores. Fibers are not needed in Rust; counters plus continuation closures or a helping wait cover the same ground. Rule to document: any parallel stage whose output order matters sorts by a stable key (consistent with ADR-0008). P1, M, CORE. Overlaps 999.13 and roadmap F2.

### 3.4 Input actions (finding 10, part)

What we have: raw `InputEvent` with `KeyCode` and mouse events in `engine-platform`; the fly camera is implemented by hand in the app; no gamepad. What is missing: an action and axis map layer (named actions, bindings, contexts, rebinding, dead zones, chords, serialisable) consuming raw platform events without importing winit, plus gamepad and text input. P1, M, CORE. Overlaps 999.13.

### 3.5 Physics seam (finding 9)

What we have: bounding-volume queries in `engine-spatial`; terrain heights available as a CPU function (design rule: the CPU stays truth for collision). No ray cast, shape cast or overlap API. Because CLAUDE.md forbids a particular physics engine in core, the seam must exist first: a backend-agnostic `CollisionWorld`-style trait (ray cast, shape cast, overlap) with a documented timing contract against the update stages (after-step versus last-frame), implemented first over the height function and scene bounds. Adapters for an external open-source physics engine are extension work, later. Planet scale adds a twist outside common practice: bodies live in a local f32 frame that is rebased when the origin moves, and terrain collision must come from the height function and tile pyramid, not LOD-dependent meshes. That is original design work and high risk; start with a short spike. P1 (trait) / P2 (adapters, rebased frame), M / L. Needs an ADR touching the physics boundary. Overlaps 999.13 and 999.2.

### 3.6 Startup order and API stability

`engine-core` has a `Module` trait with dependencies, a lifecycle state machine and reverse-order shutdown. Open check: confirm that the SDK and both apps actually run their subsystems through it, and add a failure-injection shutdown-order test (P2, S). Separately, everything gameplay-facing in the SDK (`App`, `SceneState`, input event types) will change when stages, events and actions land; mark the SDK surfaces explicitly experimental, add `#[non_exhaustive]` on enums that will grow (the render graph error type already has it), and add a semver-check job before the first published release. P1, S-M, CORE/TOOL. Overlaps 999.15.

## 4. Assets and tooling

### 4.1 Shader hot reload (finding 3)

WGSL is compiled in with `include_str!` (for example `pipeline.rs`, `post.rs`, `compute.rs`). A file watcher that validates with naga, swaps the pipeline on success and keeps the old one with the error shown in the overlay on failure is the cheapest iteration win and does not depend on the render graph work. P0, S-M, CORE (render-wgpu). Overlaps 999.14. Textures and glTF reload follow once the asset layer has dependency tracking.

### 4.2 Asset dependency graph, lifetime classes, cook tool (finding 6)

What we have: `AssetId` (UUID v5 over a normalised key), typed generation-checked `Handle<T>`, `AssetRegistry`, `AsyncLoader`, and `ResidencyManager` with per-class byte budgets, per-frame upload caps, LRU eviction candidates and a generation-checked state machine that avoids stale async completions. `planetary-bake` is a real prototype of a conditioning pipeline (resume, checksums, reproject, verify). Nothing automatic reloads assets.

What is missing: a dependency graph between assets (model, mesh, material, texture) so composite assets load and release together; lifetime classes (global, level, short-lived, streamed) beyond budget classes; a formal post-load hook (GPU upload is effectively this today); cross-reference patching by id; versioned cooked formats; and a general `cook` CLI (glTF to engine formats, texture compression, mesh LOD generation, content hashing, incremental cache) that lifts the download-bake-verify subcommand shape from `planetary-bake`. Decide one composite-resource model before the glTF/material/texture/mesh-LOD work multiplies asset types, so extensions do not each invent their own loading (planetary-dataset already has its own). P1, L, CORE (engine-assets, formats) + TOOL. Overlaps 999.8.

Related: an `AssetSource` abstraction (directory, packed archive, in-memory, later web) with per-user and shipped roots and prioritised async reads on `engine-jobs`; a precondition for a web build. P1, M, CORE. Overlaps 999.14.

### 4.3 Scene description and save/load

There is RON engine config and versioned payloads in the planetary cache, but no scene or world serialisation. A versioned, serde-based scene format (entities, transforms, typed properties, asset references by `AssetId`) is the foundation for templates, examples, a runtime inspector and any later editor. Mark it unstable at first. If an inspector needs a property grid, decide early on a derive-based schema; retrofitting reflection is the expensive part. P1, M-L, CORE (engine-world) with extension components. Overlaps 999.13 and 999.14. Do not start an editor before scene format, schema, hot reload and a runtime inspector exist; the editor never lives in `crates/`.

## 5. Diagnostics and developer tools

### 5.1 Runtime variables and console (finding 7)

What we have: typed RON config with per-module sections, `deny_unknown_fields` and a size cap; the planetary app has a large ad hoc CLI flag set (for example `--lookahead`, `--upload-kb`, `--present-mode`); the overlay is read-only by decision (ADR-0018). What is missing: a typed, ranged, documented, change-notified runtime variable registry with a per-user override layer, plus a console panel in debug-ui, so flags can be tuned live. This revisits ADR-0018's read-only rule and needs an ADR and user approval of wording. P1, M, CORE (registry) + debug-ui. If interned names are wanted for variables, events and graph resources, use our own fixed, versioned hash (never the std hasher; ADR-0008) because a hash that reaches a file format is a compatibility promise.

### 5.2 Crash report and memory accounting (finding 10, part)

What we have: `thiserror` Results, `catch_unwind` around jobs, tracing with env-filter targets. A search finds no panic hook. GPU residency is budgeted, but CPU memory is not accounted per subsystem. What is missing: a written error policy (panic means bug, Result means recoverable, `debug_assert` for invariants); a panic hook that writes recent log lines, recent frame stats, adapter info and the last `DiagnosticsSnapshot` to a file; per-subsystem CPU memory counters (tagged in our own large buffers, optionally a counting global allocator in debug builds) with a leak check at shutdown; and a measurement of per-frame allocations in extraction, culling and draw-list building before deciding whether a frame arena is worth adding. Do not build a custom allocator hierarchy or a pointer-relocating defragmenter; ownership and generational handles remove most of the motivation. P1 for the hook (S), P2 for accounting (M), CORE (engine-diagnostics). Overlaps 999.15 (crash and security reporting).

### 5.3 In-process hierarchical profiler

What we have: tracing spans, `FrameStats`, per-scope prepare timings, GPU timestamp telemetry, CSV output. What is missing: a per-frame span ring and a timeline panel in debug-ui showing jobs, streaming and render passes together, with optional Tracy or puffin export through the `profiling` facade listed in the stack. P1, M, CORE (diagnostics) + debug-ui. Depends on the job spans in 3.3. Overlaps 999.3 (GPU profiler).

### 5.4 Smaller items

Pause, single-step and slow motion with the debug camera still running (needs 3.1) and a consistent screenshot hotkey: P1, S. A default log file sink and a documented tracing target naming scheme per crate: P2, S.

## 6. Other subsystems

- Animation (skeletal clips, skinning, blend trees): not started; glTF import is static meshes only (ADR-0007). P2 (P1 if a character demo becomes a goal). Skinning and clips are core, blend graphs and state machines belong in an extension. Overlaps 999.12 and 999.6.
- Audio: nothing. P2, EXT (new `audio` family) behind a small trait over an existing open-source output library, using the same camera-relative frame for positional audio. No bespoke DSP.
- Scripting: deferred by CLAUDE.md; keep out of core and do not design the event system around it. P2, EXT.
- UI: egui for tools only; in-game UI is an adoption question, not a toolkit to write. P2, EXT.
- Conventional-scene streaming and save/load, reusing `engine-streaming`: P2, M.
- Platform targets: Windows-first, Linux and macOS CPU CI, no web or mobile yet (999.14).

## 7. Deliberately not doing

Custom global allocator or defragmenting allocator; fibers or coroutine jobs; lock-free data-structure work; portal, BSP or precomputed-visibility schemes (our targets are open worlds; a BVH plus GPU occlusion is the right family); our own physics solver, audio DSP or UI toolkit (wrap open-source components); networking beyond deterministic-tick and serialisation hooks; console-platform topics.

## 8. Suggested ordering

- Cheap and unblocking now: clock (3.1), shader hot reload (4.1), crash hook and allocation measurement (5.2). All S or S-M with no prerequisites.
- Structural bet: render graph (2.1), then dynamic BVH (2.3), then materials strategy (2.4) and lighting; lights, shadows and instance culling all need graph-owned resources.
- Adopter bet: update stages and events (3.2), input actions (3.4), asset model and cook (4.2), scene format (4.3), API stability tiers (3.6); together these make "a game developer can start a project" credible. Backlog items 999.13 and 999.15 are currently too coarse to schedule; the entries 999.20 to 999.33 are their concrete first slices.

## 9. Design checklist for upcoming reviews

- Does the new feature schedule through the render graph and report GPU time by pass name?
- Does a new parallel stage define a stable result order?
- Does a new asset type declare its dependencies, lifetime class and post-load step?
- Does a new gameplay-facing API state which stage it runs in and whether it reads last-frame or current state?
- Is any new hash or id part of a file format, and is it versioned?
- Does the feature work on the null backend and the software adapter, so CI can see it?
- Could an adopter swap the backing library (physics, audio, UI) without touching core?
