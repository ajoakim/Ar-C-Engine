# Advanced Engine Capability Roadmap (vision backlog)

Status: research / backlog, created 2026-11-28. Nothing here is committed scope.
Source of intent (user, paraphrased): "This is a graphic 3D game engine; I would like all advanced techniques on the roadmap; I want this to eventually be an open source option for game devs." Follow-up: "GPU processing should definitely be on the table."

Reading rules:
- This document is a backlog and a sequencing proposal. CLAUDE.md scope discipline still applies to P0/v1.x work until the user approves the wording changes in "Open questions" (Q1-Q3).
- Sizes: S = days, M = 1-3 weeks, L = 1-3 months, XL = 3+ months (multi-year if done to production quality). Estimates are rough, for one experienced engineer plus an AI assistant.
- Risk: L/M/H = technical or schedule uncertainty.
- Placement: CORE (general-purpose crate), EXT (extension crate, core never depends on it), TOOL (xtask or separate binary), APP (example).
- wgpu facts: checked against the docs.rs wgpu-types `Features` page (https://docs.rs/wgpu-types/latest/wgpu_types/struct.Features.html) and wgpu v30 release information (https://docs.rs/crate/wgpu/30.0.2, https://sourceforge.net/projects/wgpu.mirror/files/v30.0.0/), all accessed 2026-11-28. Items not verified are marked (unverified).

## 0. Where the engine is today (verified from the repo)

Existing crates: `engine-core`, `engine-math`, `engine-world` (slotmap scene, no ECS, ADR-0017), `engine-spatial` (hash grid, ADR-0006), `engine-render` (backend trait, no GPU types), `engine-render-wgpu` (the only crate allowed to use wgpu, ADR-0005; lit/textured pipeline, glTF import ADR-0007, shared index buffers ADR-0013, geomorph ADR-0014), `engine-streaming`, `engine-jobs`, `engine-assets`, `engine-procedural`, `engine-diagnostics`, `engine-platform` (winit), `debug-ui` (egui), `engine-sdk` (ADR-0009 per-frame GPU hook), and the planetary extension (`planetary-core`, `planetary-terrain`, `planetary-dataset`, `planetary-bake`, `planetary-app`). wgpu 30.0.2 is pinned in the workspace `Cargo.toml`. Both MIT and Apache-2.0 licence files exist at the repo root. Render and GPU state after Phases 15 and 16 (checked against the code on 2026-12-01):
- `engine-render` has a GPU-type-free `RenderGraph` (named passes with declared reads and writes, topological order, cycle detection), but the only declared graph is `RenderGraph::main_p0()`, a single pass. The real frame is sequenced by hand in `engine-render-wgpu` (`post.rs`, `backend.rs`). The graph is therefore a thin shell, not yet the owner of the frame; see `engine-architecture-review.md` section 2.1 and backlog 999.16.
- A compute facility exists (ADR-0028): `GpuCapabilities` negotiation, an asynchronous readback ring, a GPU culling kernel with a CPU twin (`--gpu-cull`, default off because it was a net loss at current draw counts, see the Phase 16 summaries), non-blocking GPU timestamp telemetry per pass, and an ignored GPU grid-generation spike (not the default path). There is no general compute-pass framework yet (no pipeline cache or buffer pool for arbitrary kernels, no graph-owned compute passes) and no GPU particle or skinning use.
- Post-processing exists (Phase 15): HDR chain, tone mapping, bloom, auto exposure, physical atmosphere, clouds, sun glare. Experimental hardware ray tracing sits behind the `raytracing` feature (ADR-0029); the denoiser and acceleration-structure budgeting of plan 16-04 are planned, not done.
- Still absent: raster shadows, skinning, a material system beyond the lit and unlit pipelines, bindless-style tables and shader hot reload.

## 1. Pillar GC: GPU compute as a first-class capability (user requirement)

Principle: compute is a core engine facility (generic, no planetary assumptions) exposed through `engine-render` traits and implemented in `engine-render-wgpu`. Extensions (planetary, particles) consume it. Rule for any GPU port of data that gameplay reads (heights, normals, collision, picking): the CPU function remains the single source of truth; the GPU path must match it within a documented tolerance enforced by a parity test; adoption requires a benchmark showing a win on the CPU-bound hot path first (HLD 22.4 simplicity).

wgpu facts that shape this pillar:
- Compute shaders, storage buffers and textures, `dispatch_workgroups_indirect`, and `draw_indirect` / `draw_indexed_indirect` are core WebGPU, so they work on native and web. `INDIRECT_FIRST_INSTANCE` is web and native (not GLES/WebGL).
- `MULTI_DRAW_INDIRECT_COUNT` is native only (DX12, Vulkan 1.2+). On web use one indirect draw per batch or per bucket. Browser-side multi-draw-indirect is experimental (https://developer.chrome.com/blog/new-in-webgpu-134, status unverified).
- `SUBGROUP` operations: native only (Vulkan, DX12, Metal); may move to WebGPU later. Always keep a non-subgroup fallback.
- `TIMESTAMP_QUERY`: web and native (adapter-dependent). The in-pass variant `TIMESTAMP_QUERY_INSIDE_PASSES` is native and generally absent on tile-based GPUs. Pass-boundary timestamps are the portable shape. `PIPELINE_STATISTICS_QUERY` is native only (Vulkan, DX12).
- Binding arrays: `TEXTURE_BINDING_ARRAY` native only (DX12, Metal, Vulkan); `BUFFER_BINDING_ARRAY` Vulkan only; non-uniform indexing native only; `PARTIALLY_BOUND_BINDING_ARRAY` Vulkan and DX12. No bindless on web: use texture arrays, atlases or virtual-texture indirection there.
- Atomics: 32-bit integer atomics on storage buffers are core; `SHADER_FLOAT32_ATOMIC` is native only.
- Workgroup limits: WebGPU defaults are 256 invocations per workgroup, 256x256x64 dimensions, 16 KiB workgroup storage, 128 MiB max storage-buffer binding (general knowledge, unverified for wgpu 30). Query `adapter.limits()` at runtime and request raised limits only behind capability checks.
- Async compute: wgpu exposes one queue per device. There is no portable async-compute queue (unverified for later wgpu versions). Treat "async compute" as opportunistic: order independent compute passes adjacently and avoid unnecessary dependencies.
- Readback latency: `map_async` readback completes at least a frame later. GPU results the CPU needs (picking, collision, culling counts) must be consumed 1-3 frames late or computed on the CPU. Never block the frame on a readback (CLAUDE.md: rendering never blocks synchronously).
- Mesh shaders: `EXPERIMENTAL_MESH_SHADER` is native only and experimental (Vulkan via naga; DX12 and Metal need passthrough shaders per docs; the v30 notes mention naga HLSL-writer mesh shader support).
- Ray query: `EXPERIMENTAL_RAY_QUERY` is native, experimental, Vulkan only.

| # | Item | What / why game devs want it | Prereqs (have / missing) | Size | Risk | wgpu / web notes | Placement |
|---|------|------------------------------|--------------------------|------|------|------------------|-----------|
| GC1 | Compute-pass framework | A compute-pass abstraction in `engine-render` (pipeline cache, bind groups, buffer pool, dispatch and indirect dispatch, scratch allocator) so every GPU feature stops hand-rolling wgpu. Needed by nearly everything below. | Have: backend trait (ADR-0005), per-frame hook (ADR-0009). Missing: pass/resource abstraction, render graph (A1). | M | L | Core WebGPU, web OK. | CORE |
| GC2 | Async compute / pass overlap | Overlap culling and simulation with raster. | GC1, render graph. | M | M | No portable second queue (see above). | CORE |
| GC3 | GPU-driven rendering: GPU culling, indirect draws, instancing | Frustum and distance culling in compute writes an indirect draw buffer; thousands of objects with a handful of draws. | GC1; ADR-0013 shared index buffers; instance data layout. | L | M | `draw_indexed_indirect` is web-safe; one indirect draw per mesh/material bucket; multi-draw-count as a native-only optimisation. | CORE |
| GC4 | HZB occlusion culling | Two-phase hierarchical-Z occlusion culling, common in GPU-driven pipelines. | GC3, depth-pyramid pass, reversed-Z (already in the stack decisions). | M | M | Compute and storage textures, web OK. | CORE |
| GC5 | GPU light and cluster culling | Clustered shading (Olsson, Billeter, Assarsson, "Clustered Deferred and Forward Shading", 2012) light lists built in compute. | GC1; light model in the scene. | M | L | Storage buffers and atomics, web OK. | CORE |
| GC6 | GPU skinning and morph targets | Skinning in compute or in the vertex stage; large crowds. | Skeleton runtime (D2). | M | L | Vertex-stage skinning is web-safe; compute skinning helps multi-pass reuse (shadows). | CORE |
| GC7 | GPU particles / VFX, fluid and cloth sims | Millions of particles, GPU sorting, simple SPH or position-based sims. | GC1, GC3 indirect draw, a GPU radix-sort primitive. | L | M | Atomics and storage, web OK; subgroup ops only as an optimisation. | EXT (`ext-vfx`) over CORE compute |
| GC8 | GPU terrain height/detail, normal and mesh generation | Move heavy generator detail layers, normals and patch vertex generation to compute; the planetary generator is the first user. Rule: the CPU function stays the truth for collision and gameplay; a parity test asserts the per-field tolerance; benchmark CPU vs GPU first. GPU results are cosmetic and never enter golden-hash tests (float order differs across vendors). | GC1; ADR-0008 determinism; ADR-0020 height-derived normals; benchmark harness. | L | H | f32 only in core WGSL (no f64), so f64 positions are reduced to camera-relative f32 on the CPU before dispatch; GPU generation is limited to local detail layers. | EXT (planetary) over CORE compute |
| GC9 | GPU texture / virtual-texture and colour-detail synthesis | Compose colour detail (detail noise, splat blending) on GPU; page-table feedback for virtual texturing (E4). | GC1; ADR-0021 colour sidecar; E4. | L | M | Check storage-texture format support per adapter; feedback readback is 1-3 frames late by design. | CORE (virtual texture) + EXT (planet colour) |
| GC10 | GPU-side streaming decompression | Tile formats designed for GPU decode (block-compressed payloads uploaded directly, delta or quantised height tiles decoded in compute) to shrink streaming hitches, which are already in the backlog. | `planetary-dataset` codec; KTX2 (E2). | L | M | `TEXTURE_COMPRESSION_BC` and `_ASTC` are web+native but adapter-dependent (desktop BC, mobile ASTC): ship both or transcode. Compute decode of custom codecs is portable. | EXT + CORE upload path |
| GC11 | GPU-assisted spatial queries and physics broadphase | GPU raycasts against heightfields (picking, line of sight), GPU broadphase for large dynamic sets. Late readback makes this advisory; authoritative queries stay on CPU (`engine-spatial`). | GC1; ADR-0006. | L | H | Not suitable for per-frame authoritative physics. | EXT |
| GC12 | GPU profiling and CPU/GPU parity testing | Timestamp queries around every graph pass, shown in `debug-ui`; parity harness (seeded inputs, tolerance table, headless software adapter in CI). | `engine-diagnostics`, `debug-ui`, existing headless GPU tests (`tests/gpu_lit.rs`). | M | L | `TIMESTAMP_QUERY` is optional; fall back to CPU timers. CI software adapters support compute, but timestamp support is not assured (unverified). | CORE + TOOL |
| GC13 | Capability negotiation layer | One place that requests optional wgpu features, exposes a capabilities struct and selects fallbacks (no subgroup, no multi-draw-count, no bindless). Without it every item above forks the codebase. | `engine-render-wgpu` device creation. | S-M | L | Native-only features must be optional and never required on the default path. | CORE |

Parity testing strategy (GC6-GC11): (1) every GPU kernel has a CPU reference in the same crate; (2) a test runs both on seeded inputs and asserts a per-quantity tolerance recorded in the ADR; (3) GPU-only outputs that feed gameplay are forbidden; (4) cross-vendor differences are accepted only inside the tolerance and never enter golden-hash tests; (5) a benchmark must show the win before the GPU path becomes default, and the CPU path stays as the fallback and the web/low-end path.

## 2. Pillar A: Rendering core

| # | Item | Why | Prereqs | Size | Risk | wgpu / web | Placement |
|---|------|-----|---------|------|------|-----------|-----------|
| A1 | Render graph (pass/resource DAG, transient resource aliasing, ordering) | Foundation for post, shadows, GPU culling; features compose without hand-ordered passes. | Backend trait (ADR-0005). wgpu hides barriers, so the graph handles ordering and lifetime. | L | M | Fine on web. | CORE |
| A2 | Instancing and batching | Foliage, props, strategy-map units (backlog 999.2). | CPU instancing first; GC3 for the GPU path. | M | L | Web OK. | CORE |
| A3 | Visibility buffer / deferred / clustered forward choice | Decouples shading cost from geometry. Visibility buffer: Burns and Hunt, "The Visibility Buffer: A Cache-Friendly Approach to Deferred Shading" (JCGT 2013). Recommendation: start with clustered forward (MSAA-friendly, web-safe) and keep a visibility-buffer path as an experiment. | A1, GC5. | L | M | Fine on web. | CORE |
| A4 | PBR materials and IBL | Metallic-roughness (glTF-compatible), prefiltered environment maps, BRDF LUT. | ADR-0007 glTF import; texture pipeline. | M | L | Web OK. | CORE |
| A5 | Material system / shader graph | Data-driven materials, shader permutations, later a node-graph editor. WGSL per stack decision; evaluate WESL when shader reuse hurts. | A4, hot shader reload (G4). | L (graph editor XL) | M | Web OK. | CORE runtime + TOOL |
| A6 | Bindless-style resource model | Material and texture tables indexed from shaders. Portable path: texture arrays, atlases and a storage-buffer material table. Native-only path: binding arrays. | A4, GC13. | M | M | Binding arrays native only; no web bindless. | CORE |
| A7 | Virtualized geometry with cluster hierarchies | Mesh clusters with a hierarchical LOD (cluster DAG simplification, as in published GPU-driven pipeline work and the open meshoptimizer library) so detailed meshes need no authored LODs. | GC3, GC4, D1, E1. | XL (multi-year to production quality) | H | Feasible as compute-culled hardware raster with per-cluster indirect draws on wgpu (web OK, performance bounded). Software rasterisation of micro-triangles in compute needs 64-bit atomics for a packed visibility target; core WebGPU only has 32-bit atomics, so a packed 32-bit workaround or a native-only feature is needed (unverified for wgpu 30). Mesh shaders are native-only experimental, not the base path. | CORE, opt-in long pole |
| A8 | Anti-aliasing foundation | MSAA first (core WebGPU), then see Pillar C. | A1. | S | L | Web OK. | CORE |

## 3. Pillar B: Lighting and shadows

| # | Item | Why | Prereqs | Size | Risk | wgpu / web | Placement |
|---|------|-----|---------|------|------|-----------|-----------|
| B1 | Cascaded shadow maps | Baseline sun shadows; depth-only pass with PCF or PCSS. | A1, light model. | M | L | Web OK. | CORE |
| B2 | Virtual shadow maps | Page-based high-resolution shadows with caching; needs page-table feedback. | B1, GC3, virtual-texturing machinery (E4). | XL | H | Heavy; native-first recommended. | CORE (late) |
| B3 | Contact / screen-space shadows | Fine detail near contact points. | A1, depth buffer. | S | L | Web OK. | CORE |
| B4 | Global illumination, staged | (1) baked probes and lightmaps, (2) dynamic irradiance probes (DDGI, Majercik et al., JCGT 2019, ray-traced or traced against a voxel/SDF scene substitute), (3) SDF/voxel GI via compute ray marching, (4) screen-space GI, (5) optional hardware RT with ReSTIR (Bitterli et al., SIGGRAPH 2020) much later. Full dynamic GI is a multi-year item. | A1, GC1, B1, A4. | XL | H | Software GI in compute is possible on web but costly. Hardware RT: `EXPERIMENTAL_RAY_QUERY` is Vulkan-only and experimental; do not depend on it. | CORE (probes) + EXT (RT) |
| B5 | Reflections | SSR (hierarchical trace), box-projected reflection probes, planar reflections for water. | A4, A1. | M-L | M | Web OK. | CORE |
| B6 | Ambient occlusion (GTAO) | Jimenez et al., "Practical Real-Time Strategies for Accurate Indirect Occlusion" (2016). | A1 depth and normal inputs. | S-M | L | Web OK. | CORE |
| B7 | Sky and atmosphere | The engine has a minimal limb ring (ADR-0019, ADR-0015). Upgrade to Bruneton-Neyret precomputed scattering ("Precomputed Atmospheric Scattering", 2008) or Hillaire's real-time multi-scattering LUT method (EGSR 2020). Planet scale makes this a differentiator. | A1, GC1 for LUT precompute. | L | M | Compute LUTs, web OK. | CORE (generic interface) + EXT (planet parameters) |
| B8 | Volumetric fog and clouds | Froxel volumetric fog (Wronski, "Volumetric Fog", SIGGRAPH 2014); raymarched cloud layers. | B7, B1, GC1. | L | M | 3D storage textures, web OK. | CORE |
| B9 | Area lights | Linearly Transformed Cosines (Heitz et al., 2016). | A4. | M | L | LUT textures, web OK. | CORE |
| B10 | Light culling | See GC5. | | | | | |

## 4. Pillar C: Image quality and post-processing

| # | Item | Why | Prereqs | Size | Risk | Notes | Placement |
|---|------|-----|---------|------|------|-------|-----------|
| C1 | HDR pipeline, tonemapping, auto-exposure (histogram compute) | Everything else assumes linear HDR. Quick win. | A1 | S-M | L | Web OK (rgba16float targets). | CORE |
| C2 | Bloom, colour grading LUT, vignette | Expected baseline. | C1 | S | L | Web OK. | CORE |
| C3 | TAA and temporal upscaling | Jitter plus history; upscaling in the spirit of published spatial/temporal upscalers (open designs; review licences before reusing code, otherwise reimplement from papers). | A1 motion vectors, C1 | L | M | Compute, web OK. | CORE |
| C4 | Depth of field, motion blur | Cinematic effects; need a velocity buffer. | C3 | M | L | Web OK. | CORE |
| C5 | Anti-aliasing options | MSAA, FXAA, SMAA, TAA selectable. | A8, C3 | S-M | L | Web OK. | CORE |
| C6 | Order-independent transparency | Weighted blended OIT (McGuire and Bavoil, 2013) first; per-pixel linked lists later. | A1 | M | M | Web OK for weighted blended. | CORE |

## 5. Pillar D: Geometry and content

| # | Item | Why | Prereqs | Size | Risk | Notes | Placement |
|---|------|-----|---------|------|------|-------|-----------|
| D1 | Mesh LOD and simplification | Offline LOD chains with the `meshopt` crate (deferred in the stack); feeds A7. | E1 | M | L | Build-time tool. | TOOL + CORE runtime |
| D2 | Skinned meshes and animation (skeleton, clips, blend trees, IK) | Characters; needs glTF skins and animations. | ADR-0007; `engine-world` hierarchy | L | M | Vertex skinning web OK; see GC6. | CORE (`engine-animation`) |
| D3 | Morph targets | Shape and facial animation. Terrain geomorphing (ADR-0014) is a different feature. | D2 | S-M | L | Web OK. | CORE |
| D4 | GPU particles / VFX | See GC7. | | | | | EXT |
| D5 | Decals | Projected or deferred decals. | A3 | M | L | Web OK. | CORE |
| D6 | Terrain generalisation: clipmaps, virtual texturing, displacement | Planet terrain already streams LOD patches; most game developers need a non-planetary heightfield terrain (clipmap). It must live in a generic crate so the core stays planet-free. | `engine-streaming`, E4 | L | M | WebGPU has no hardware tessellation stage; use compute subdivision or displaced meshes. | CORE (heightfield) vs EXT (planet) |
| D7 | Vegetation and instanced foliage | Wind, impostors, LOD cross-fade. | A2, GC3 | M-L | L | Web OK. | EXT or CORE sample |
| D8 | Water and ocean | FFT ocean (Tessendorf), planar/SSR reflections, shoreline foam. | B5, GC1 | L | M | Compute FFT is portable. | EXT |
| D9 | Hair and cloth | Later; cloth simulation via GC7. | D2, GC7 | XL | H | Defer. | EXT |

## 6. Pillar E: Assets and pipeline

| # | Item | Why | Prereqs | Size | Risk | Notes | Placement |
|---|------|-----|---------|------|------|-------|-----------|
| E1 | glTF 2.0 completeness | Static lit meshes exist (ADR-0007); add skins, animations, KHR extensions (materials, lights, texture transform, meshopt compression). | ADR-0007 | M | L | | CORE |
| E2 | KTX2 / Basis Universal texture compression | VRAM and bandwidth; transcode to BC or ASTC per adapter. | `engine-assets`; `ktx2` crate | M | M | See GC10. | CORE + TOOL |
| E3 | Asset cache, hot reload, dependency tracking | Iteration speed; cooked-asset cache. Phase 14 builds an on-disk tile cache that can be generalised. | `engine-assets`, ADR-0021 | L | M | | CORE |
| E4 | Texture, mesh and virtual-texture streaming | General streaming with budgets; planetary streaming exists (`engine-streaming`). | GC9, A1 | XL | H | Page-table feedback readback is late by frames. | CORE |
| E5 | Baked data formats | Versioned binary formats (postcard) with migration; dataset packs exist (ADR-0021). | | M | L | | CORE |
| E6 | Build and cook tool | A CLI for import, cook and pack; `planetary-bake` is the prototype of the pattern. | E5 | L | M | | TOOL |

## 7. Pillar F: Platform and runtime

| # | Item | Why | Prereqs | Size | Risk | Notes | Placement |
|---|------|-----|---------|------|------|-------|-----------|
| F1 | ECS decision (revisit by benchmark) | Game developers expect queries and systems. ADR-0017 says revisit when a workload needs more than about 4e4-5e4 dynamic entities, multi-component queries or World at the top of a profile. This vision plausibly triggers condition (b); run the benchmark on a game-shaped workload (strategy units, crowds). | ADR-0017, `spikes/ecs-bench` | M | M | Core must stay ECS-optional (for example an adapter crate). | CORE decision, likely EXT adapter |
| F2 | Job system and async | `engine-jobs` exists; add frame-graph-aware scheduling. | `engine-jobs` | M | L | Web threads need SharedArrayBuffer (unverified). | CORE |
| F3 | Scene graph | `engine-world` exists; add prefab and scene serialisation. | | M | L | | CORE |
| F4 | Input (action maps, gamepad, rebinding) | | `engine-platform` | M | L | | CORE |
| F5 | Audio | Spatial audio behind a trait with an open-source Rust backend. | | L | M | Pluggable. | EXT |
| F6 | Physics integration (pluggable) | Trait plus adapters for an open-source Rust physics engine; the core stays independent (CLAUDE.md). A surface-mode character controller is already a candidate in 999.2. | `engine-spatial` | L | M | | EXT |
| F7 | Scripting (pluggable) | Embedded script VM or WASM plugins behind a trait. | | L | H | | EXT |
| F8 | Networking hooks | Deterministic tick, snapshot and serialisation hooks; no netcode commitment. | F3 | M | M | | CORE hooks / EXT |
| F9 | Save/load, localisation | serde/ron/postcard serialisation and string tables. | E5 | M | L | | CORE |
| F10 | UI: immediate (egui in `debug-ui`) and retained game UI | Game UIs need layout, text shaping, styling. | `debug-ui` | XL | M | Adopt an existing open-source approach before writing one. | EXT |
| F11 | Accessibility | Input remapping, subtitles, colour-blind modes, UI scaling. | F4, F10 | M | L | | CORE + EXT |

## 8. Pillar G: Tooling and developer experience

| # | Item | Why | Prereqs | Size | Risk | Notes | Placement |
|---|------|-----|---------|------|------|-------|-----------|
| G1 | Editor / inspector (egui-based first) | The biggest adoption factor for non-programmers. Start with a runtime inspector (scene tree, values, material tweaks) in `debug-ui`, then a standalone editor binary. | F3, F1 | XL | M | Core must not depend on any editor (CLAUDE.md). | TOOL |
| G2 | GPU profiler | Timestamp-query pass timings; see GC12. | GC12 | M | L | | CORE + `debug-ui` |
| G3 | Frame capture and debug views | Depth, cluster, overdraw visualisation; debug groups for external capture tools. | A1 | M | L | | CORE |
| G4 | Hot shader reload | WGSL file watching with validation errors in the overlay. Quick win. | A5 | S-M | L | | CORE |
| G5 | Docs, tutorials, templates | Project template and tutorial examples. | `docs/sdk-usage.md` | M | L | See adoption note. | TOOL / APP |
| G6 | CI on Windows, Linux, macOS and web (WebGPU) | Desktop CI exists (Phases 9 and 13 close debt); add a wasm32 build and browser smoke test. | Phase 13 | M | M | The web build needs the winit web backend and an async device request instead of blocking on it. | TOOL |
| G7 | Mobile feasibility | Android and iOS via wgpu; tile-based GPUs lack in-pass timestamps; ASTC textures. Study spike only. | | M (spike) | H | | TOOL |
| G8 | Benchmark suite | criterion benches exist; add frame-time scenario benches tracked in CI. | | M | L | | TOOL |

## 9. Pillar H: Open-source readiness

The repo already has MIT and Apache-2.0 licence files (dual licence, the Rust convention). Not present at the repo root (verified): CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, GOVERNANCE, CHANGELOG.

| # | Item | Size | Notes |
|---|------|------|-------|
| H1 | Licensing audit: `deny.toml` licence policy exists; add third-party notices for shipped assets and fonts (ADR-0018 covers overlay fonts); decide contributor terms (inbound = outbound, or DCO). | S | |
| H2 | CONTRIBUTING, CODE_OF_CONDUCT, issue and PR templates, good-first-issue labels. | S | Quick win. |
| H3 | Governance: maintainers list, decision process (ADRs already act as the RFC process), release roles. | S-M | |
| H4 | API stability and semver policy: tier the crates (stable core API, unstable extensions), `#[non_exhaustive]`, deprecation window, a semver-check tool in CI. wgpu breaks roughly quarterly (CLAUDE.md), so keep it isolated inside `engine-render-wgpu` (already enforced). | M | |
| H5 | Plugin/extension API: how third parties add extensions without forking (registration trait, versioned extension manifest). The planetary extension is the proving case. | L | |
| H6 | Example games: a small first-person scene, the strategy map (999.2), the planet app; these are the adoption funnel. | L | |
| H7 | Release process: crates.io publishing order, changelog, tagged releases, MSRV policy (pinned in `rust-toolchain.toml`). | M | |
| H8 | Security policy: SECURITY.md, advisory checks in CI, fuzzing of asset loaders (glTF, KTX2, dataset packs parse untrusted data). | M | |

## 10. Pillar I: Existing differentiators (already built; protect and promote)

- Planetary-scale rendering on a cube-sphere/hex topology with streaming LOD, skirts and geomorphing (ADR-0010, 0011, 0012, 0014).
- Camera-relative rendering with f64 world positions and frame/rebasing semantics (ADR-0004): most general-purpose engines struggle at planetary scale, so this is the strongest story.
- Real-Earth dataset path (ADR-0021, Phase 14) and the bake-tool pattern.
- Deterministic generator and streaming (ADR-0008, ADR-0020).
- Strict architecture enforcement (`xtask check-deps`, `cargo deny`): extension code cannot leak into core. This is what makes "general-purpose" credible.
- GPU work must preserve these: f64 stays CPU-side, GPU math is camera-relative f32.

## 10a. The flagship demo as acceptance test

Framing (user, paraphrased): the planetary model was always a tech demo of the engine; it was chosen because it is hard. If the engine can render a full world with seamless travel from orbit to surface, with high-quality terrain and meshes, it can handle other scenarios.

Rule: every capability the demo needs is implemented in core or in a general extension (particles, vegetation, water), never as planetary-only code. The planetary extension supplies only what is truly planetary (cube-sphere/hex topology, dataset terrain source, planet atmosphere parameters). Each pillar below also names a second, non-planetary reference scenario that must pass the same capability test, so the demo cannot make the engine planetary-shaped.

### Acceptance criteria (targets are proposals; the frame-time numbers need user sign-off, Q14)

| # | Criterion (measurable) | Capability it proves | Second scenario proving generality |
|---|------------------------|----------------------|------------------------------------|
| AC1 | Continuous travel orbit to surface to orbit with no loading screen, no camera cut or teleport; automated flight replay (existing `flight.path` replay tooling) shows zero frames with a position discontinuity above one frame of travel | Frames and rebasing (ADR-0004), streaming LOD, atmosphere hiding swaps | Conventional scene: fly through a large level with sectors streaming in |
| AC2 | Frame-time budget: p95 at most 16.7 ms (60 fps) and p99 at most 25 ms at three checkpoints (orbit, 10 km altitude, ground level with props) on the stated hardware floor (Q7); GPU pass timings published by the profiler | GC12 timestamp profiler, A1 render graph, GC3 GPU-driven rendering | Strategy map: thousands of units and a globe/flat map at the same budget |
| AC3 | Streaming without hitches: no frame exceeds 2x the median frame time during a scripted descent (hitch count reported by the replay harness); cache-warm and cache-cold runs both pass | Async streaming (HLD 12.8), GC10 GPU-friendly tile decode, E3/E4 asset cache and streaming | Interior/city scene: walking through chunked content with cold cache |
| AC4 | Precision at all scales: no visible vertex jitter or z-fighting from 1 m to orbital distance; a property test asserts camera-relative f32 error below a stated bound at 1e7 m from origin | Camera-relative f64 pipeline, reversed-Z with far plane | Conventional scene scaled to 100 km world size |
| AC5 | High-quality terrain: dataset-backed real Earth (Phase 14) with normals, colour detail and no cracks or LOD pops (Phases 11-12, ADR-0010/0014) | Terrain streaming and LOD, GC8 GPU detail synthesis, D6 generalised heightfield terrain | Non-planetary heightfield terrain in a flat level |
| AC6 | Authored/instanced meshes at the surface: props, buildings, vehicles and vegetation loaded from glTF, with PBR materials, mesh LOD chains and instancing; at least 100k visible instances at the AC2 budget | E1 glTF, A4 PBR/IBL, A2 instancing, GC3 GPU culling, D1 mesh LOD, D7 foliage; A7 cluster geometry as the stretch goal for arbitrary dense meshes | Conventional scene and city/interior scene with the same assets |
| AC7 | Shadows at multiple scales: sun shadows from a prop contact (centimetres) out to mountains (kilometres) without visible cascade seams; shadow cost reported per pass | B1 cascaded shadows (later B2 virtual shadow maps), B3 contact shadows | Interior scene with point/spot lights (clustered lighting, GC5) |
| AC8 | Atmosphere and sky consistent from orbit to ground (scattering LUT, aerial perspective, sunset), no discontinuity at the space-atmosphere handoff | B7 atmosphere, B8 volumetrics, C1 HDR/tonemapping | Conventional outdoor scene with a time-of-day sky |
| AC9 | Determinism and parity: same seed and dataset give identical CPU terrain; GPU-synthesised detail stays within the tolerance table (GC8 rule) | Generator determinism (ADR-0008), parity harness | Any seeded procedural scene |

Second reference scenario per pillar (each pillar's items are accepted only when they also work in the named non-planetary scene): GC compute/GPU-driven: conventional scene with 100k instances; A rendering core: conventional glTF scene; B lighting: interior/city scene with many lights; C post: conventional scene; D geometry: conventional scene with skinned characters, flat heightfield terrain; E assets: city scene streamed from disk; F runtime: strategy map (units, picking, deterministic tick); G tooling: inspector on the conventional scene; H community: a template project that is not the planet app.

### How the existing work fits

- Terrain layer: Phase 14 (real-Earth dataset, colour sidecar ADR-0021) plus `planetary-terrain` (LOD, skirts, geomorph, uploader) plus `planetary-app` (flight example, scripted descent, replay) already cover AC1, AC4 and most of AC5. They are the terrain layer of the flagship demo; the demo is the integration milestone on top of them, not a separate engine path.
- Missing for "high-quality mesh at the surface" (verified: the render path has one lit/textured pipeline and static glTF import only; no instancing, shadows, mesh LOD, PBR or IBL): E1 glTF completeness, A4 PBR and IBL, A2/GC3 instancing and GPU culling, D1 mesh LOD, B1 cascaded shadows, C1 HDR/tonemap, A1 render graph and GC1 compute framework (prerequisites for the rest), D7 vegetation, and a placement system (spawning props on terrain, a general "scatter" service that takes any height/normal source, not only the planet).
- Placement rule: prop scatter, vehicles and buildings are data driven by a generic scene/instance API in core; only the rule "which instances belong on this terrain tile" lives in the planetary extension (and a second implementation exists for flat heightfields).

Because AC6 and AC7 are the largest gaps, the surface-mesh capabilities are placed near the front of the sequencing below (milestone v1.2b).

## 11. Recommended sequencing

Dependency graph (arrow = "needed by"):

```mermaid
graph LR
  GC13[Capability negotiation] --> GC1[Compute framework]
  A1[Render graph] --> GC1
  GC1 --> GC3[GPU culling + indirect + instancing]
  GC3 --> GC4[HZB occlusion]
  GC1 --> GC12[Timestamp profiler + parity harness]
  GC1 --> GC5[Light/cluster culling]
  GC3 --> A7[Cluster virtual geometry]
  GC5 --> A3[Clustered forward / visibility buffer]
  A1 --> C1[HDR + tonemap]
  C1 --> C3[TAA / upscaling]
  A1 --> B1[Cascaded shadows]
  B1 --> B2[Virtual shadow maps]
  GC1 --> GC10[GPU-friendly tile decode]
  GC10 --> E4[Streaming / virtual texturing]
  GC1 --> GC8[GPU terrain detail]
  GC12 --> GC8
  E1[glTF skins] --> D2[Animation] --> GC6[GPU skinning]
  F1[ECS benchmark] --> G1[Editor]
  H2[Contributor docs] --> H6[Example games]
```

Milestone proposal (gated on the user approving the scope wording, Q1-Q3):

1. Now: finish v1.1 (Phases 11-13) and Phase 14 real Earth. No scope change. Phase 14's on-disk tile cache is a shared prerequisite for E3, E4 and GC10.
2. v1.2 "GPU foundation and quick wins" (early compute commitment): GC13 capability negotiation, GC12 timestamp profiler (so everything after is measured), minimal A1 render graph, GC1 compute framework, GC3 GPU culling and indirect instancing (CPU instancing first), the parity harness, then a benchmarked GC8/GC10 spike aimed at the streaming hitch backlog. Quick wins in the same milestone: C1 HDR/tonemap, G4 hot shader reload, H2 contributor docs.
2b. v1.2b "Surface meshes for the flagship demo" (front of the queue, right after the GPU foundation, because AC6/AC7 are the biggest gaps): E1 glTF completeness, A4 PBR and IBL, A2 instancing (GPU path via GC3), D1 mesh LOD chains, B1 cascaded shadows, C1 HDR and tonemapping, a generic instance scatter service, D7 foliage. Each lands with its second-scenario test (conventional scene or city/interior), not only in the planet app.
3. v1.3 "Looks like a game": B6 GTAO, C2 bloom, C5 AA, GC5 light culling, A3 clustered forward, E2, start D2 skinning, B7 atmosphere upgrade (AC8), B3 contact shadows.
4. v1.4 "Usable by others": F1 ECS benchmark and decision, G1 runtime inspector, F4 input, H4-H7 stability, release and plugin API, G5 templates, G6 web CI, first-person and strategy-map examples.
5. v2 candidates (long poles): B4 GI staging, B7/B8 atmosphere and volumetrics upgrade, A7 virtualized geometry, B2 virtual shadow maps, E4 virtual texturing, D8 water, F7 scripting, G1 full editor.

Quick wins: GC13, GC12, C1, G4, H2, H1, A8, E1 completion. Long poles: A7, B2, B4, G1 editor, F10 retained UI, E4. Multi-year honest items: full dynamic GI, virtualized geometry with software micro-triangle raster, a production editor, a retained game UI.

## 12. What makes game developers adopt an engine

In rough order of importance for open-source engines: (1) a working path from zero to a playing prototype in an afternoon (templates, tutorial examples, clear docs); (2) API stability and a visible upgrade guide (wgpu churn must not leak to users); (3) an editor or at least a live inspector; (4) example games that look good and run on common hardware; (5) asset import that just works (glTF, KTX2, hot reload); (6) responsive maintainers and clear governance; (7) a distinctive strength, here planet-scale precision and streaming. Rendering techniques alone rarely win adoption; pillars D, E, G and H matter as much as A to C.

## 13. Not planned / explicitly deferred

| Item | Reason |
|------|--------|
| Hardware ray tracing as a required path | `EXPERIMENTAL_RAY_QUERY` is Vulkan-only and experimental; keep optional and late (B4 stage 5). |
| Mesh-shader-based renderer | Native-only and experimental in wgpu; compute-culled indirect draws give most of the benefit portably. |
| Required bindless | Binding arrays are native-only; keep a table/atlas fallback so web works. |
| Async compute queue | Not exposed by wgpu 30 (single queue). |
| Hair and cloth (D9), console ports, VR/XR | Scope and platform access; revisit after v2. |
| Own retained UI toolkit from scratch | Prefer adopting an existing open-source approach (F10). |
| Netcode, plugin marketplace | Hooks only; a marketplace is out of scope in PROJECT.md. |
| f64 on the GPU | Not in core WebGPU; keep f64 CPU-side with camera-relative f32 (stack decision). |

## 14. Open questions for the user

1. Scope wording. PROJECT.md "Key context" (line 25) says "No ECS, physics, scripting or editor work", and PROJECT.md line 71 plus the CLAUDE.md Constraints "Scope discipline" say "No premature ECS, physics, scripting, editor, plugin marketplace, geospatial ingestion, weather/day-night, or ray tracing commitments in P0 (HLD 22.4)". Recommended replacement: keep the P0 list intact and append "Post-P0 vision: these capabilities may be added by later milestones as optional extensions or tools, each behind an ADR and a benchmark or spike, and never as a dependency of the core. See `.planning/research/advanced-engine-roadmap.md`." Approve?
2. PROJECT.md Out of Scope (P0) entries ("Gameplay scripting / scripting VM", "Large-scale ECS commitment", lines ~48-53): recommend relabelling the section "Deferred to the post-P0 roadmap, not rejected". Approve?
3. Core Value wording: recommend adding the target statement "an open-source general-purpose 3D engine for game developers" and extending the independence clause to "independent of any specialised capability (planetary rendering, physics, scripting, a particular renderer feature set, etc.)". Approve? The Constraints "Rust only" line needs no change.
4. GPU priority: confirm that v1.2 should be the "GPU foundation" milestone ahead of lighting and shadows, and that streaming hitches are attempted first with CPU/threading fixes, with GC10 as the follow-up. Which backlog hitch items should be attributed to GPU work?
5. GPU generation tolerance: are cosmetic CPU/GPU differences acceptable for terrain detail and colour when collision and gameplay always use the CPU function (recommended), or must visible terrain match CPU output exactly?
6. Web (WebGPU) target: first-class (everything needs a portable fallback) or native-first with web best effort? This decides whether native-only features (multi-draw-count, bindless, subgroups) may be on the default path.
7. Hardware floor: discrete GPUs from about 2018 onward, integrated GPUs, or mobile? This drives GI, cluster-geometry and culling ambitions.
8. ECS: run the F1 benchmark on a game-shaped workload soon, or keep ADR-0017 until a game example demands it?
9. Editor: runtime inspector first (recommended) or a standalone editor application as a milestone goal?
10. Licence and governance: keep MIT OR Apache-2.0; DCO or CLA; who are maintainers; project name and the timing of a public repository?
11. Which example should be the first public showcase: planet flight, a first-person scene or the strategy map?
12. Virtualized geometry and full GI are multi-year. Keep them as long-term research spikes (recommended) or promote them to committed milestones?
13. Third-party code policy: may we reimplement published algorithms and link permissively licensed open-source libraries, subject to a `cargo deny` licence review?
14. Flagship demo acceptance numbers (section 10a): approve or change the frame-time targets (60 fps p95 at orbit, 10 km and ground), the 100k-instance surface target and the hitch rule (no frame above 2x median). Should the demo also run on web, or native only?
15. Should the flagship orbit-to-surface demo become a named milestone (an integration phase after v1.2b) with AC1-AC9 as its verification checklist?
