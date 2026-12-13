# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-12
**Milestone:** v1.10 Material lab II: photographic materials
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: general crates and `extensions/conventional-3d` only, no planetary code; `engine-render` stays GPU-type-free; every GPU path has a CPU twin and is tested on software adapters (WARP, llvmpipe) with goldens per OS or tolerance-based, never from hardware; no workarounds for GPU adapter problems (find the root cause); every new flag or env var is named in `docs/sdk-usage.md`; no ECS, physics, scripting, editor. HOT-02 (console text entry) stays deferred. Archive of v1.9: `milestones/v1.9-REQUIREMENTS.md`.

Target look: a photographic PBR material-ball sheet (3x3 spheres on black, real scanned stone, brick, clay and gravel at 1K-2K, deep relief, bright rim light and a dark side).

## v1.10 Requirements

### TEX: CC0 texture import and starter set (Phase 52)
- [x] **TEX-01**: A documented tool (xtask subcommand or script) converts an ambientCG-style pack (Color, NormalGL, Roughness, AmbientOcclusion, Displacement, Metalness) into a `*.material.ron` plus PNG folder under `assets/materials/<name>/`, with map-to-slot mapping, 8 or 16 bit handling and a missing-map fallback
- [x] **TEX-02**: Size handling: 1K and 2K inputs accepted, a per-map dimension cap and a total memory cap give typed errors, an optional downscale to a target size; limits documented
- [x] **TEX-03**: Each imported material records source URL, licence (CC0) and attribution in a sidecar the loader and `assets/README.md` expose; a test fails if a material folder lacks it
- [x] **TEX-04**: A starter set of about 9 real CC0 materials (stone, brick, clay, gravel and others) is fetched with curl in the phase and checked in within a repository size budget; if the network blocks it the phase says so and records the exact commands instead
- [x] **TEX-05**: Flags and the tool are named in `docs/sdk-usage.md`; ADR records the pack mapping and the size policy

### SHT: Reference sheet and sheet features (Phase 53)
- [x] **SHT-01**: A 3x3 reference sheet RON on black with the nine real materials renders on CPU and GPU
- [x] **SHT-02**: Text labels (material name, optional source) drawn on the sheet by a small built-in bitmap font, identical on CPU and GPU path (composited after the sphere pass), off by default
- [x] **SHT-03**: Named camera and light presets (for example `photo-rim`: bright rim light, dark side) selectable in the sheet and by flag; documented
- [x] **SHT-04**: `--live` switches material, preset and sheet with `Vars` and keys; documented

### PERF: CPU renderer performance (Phase 54)
- [x] **PERF-01**: The CPU renderer splits work over `engine-jobs` threads with output byte-identical to the single-thread image, and a thread-count setting
- [x] **PERF-02**: GLB meshes use a BVH (build once per mesh, bounded memory) with the same pixels as the brute-force path on the sample model
- [x] **PERF-03**: A 2K nine-material sheet renders within a stated budget; timing is measured in a `*_bench.rs` file and recorded, not asserted in unit tests

### FID: Filtering, AO and environment lighting (Phase 55)
- [x] **FID-01**: Mip chains for every map with trilinear (or footprint-based) sampling on CPU and GPU so 2K maps do not alias on small spheres; sRGB-correct downsampling
- [x] **FID-02**: The AO map is used (ambient and specular occlusion) on CPU and GPU, switchable per material
- [x] **FID-03**: Image-based lighting from a small procedural or checked-in CC0 HDR environment: diffuse irradiance (SH or small map) and a specular prefilter or a documented cheap approximation, with a BRDF term, on both CPU twin and GPU
- [x] **FID-04**: The environment is selected by flag and sheet field, with a black default keeping old goldens unchanged; CPU/GPU parity test within a measured bound; ADR names the approximation and its limits

### DSP: Deep relief (Phase 56)
- [x] **DSP-01**: Better parallax (steeper, with relief-safe step count, optional self-shadowing from the height map) on CPU and GPU with parity
- [x] **DSP-02**: An opt-in true displacement mode (tessellated or ray-marched sphere) gives correct silhouettes at a documented cost and cap
- [x] **DSP-03**: Relief mode is a per-material and per-sheet selector; defaults leave existing goldens unchanged; ADR and docs

### REG: Visual regression gate (Phase 57)
- [ ] **REG-01**: A standing test renders the reference sheet on the software adapter and compares with a per-OS golden or a tolerance-based reference, with a negative control
- [ ] **REG-02**: A documented command regenerates goldens and writes a side-by-side contact sheet for human review
- [ ] **REG-03**: Full gate (fmt, clippy, check-deps, docs policy, affected tests) is recorded; milestone docs updated

## Out of Scope

| Feature | Reason |
|---------|--------|
| HOT-02 console text entry | Platform delivers no text input |
| Physics, animation, scripting | Later milestones |
| Realtime shadows from the environment, GI, ray tracing | Not needed for a material sheet |
| Texture compression (KTX2, BCn), virtual texturing | Later; PNG plus mips is enough here |
| Downloading anything at build or test time | Assets are checked in; the fetch step is a manual tool |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| TEX-01..05 | 52 | Complete (512 px set) |
| SHT-01..04 | 53 | Complete |
| PERF-01..03 | 54 | Complete |
| FID-01..04 | 55 | Complete |
| DSP-01..03 | 56 | Complete |
| REG-01..03 | 57 | Pending |

**Coverage:** 22 requirements, 22 mapped.
