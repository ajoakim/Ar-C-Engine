# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-12
**Milestone:** v1.9 Quality and material lab
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: general crates and `extensions/conventional-3d` only, no planetary code; `engine-render` stays GPU-type-free; every GPU path has a CPU twin and is tested on software adapters (WARP, llvmpipe) with goldens never from hardware; every new flag or env var is named in `docs/sdk-usage.md`; no ECS, physics, scripting, editor or new heavy dependency. Archive of v1.8: `milestones/v1.8-REQUIREMENTS.md`.

## v1.9 Requirements

### MAT: Material files and texture sets (Phase 45)
- [x] **MAT-01**: `Material` carries roughness, metallic, emissive and optional normal, roughness, metallic/AO and height texture ids; existing base-colour users and goldens are unchanged
- [x] **MAT-02**: A `*.material.ron` file plus a folder of PNG maps loads into a material; missing maps fall back to factors
- [x] **MAT-03**: Bad input (size, dimensions, unknown fields, wrong version) gives typed errors, never panics; sRGB versus linear handling per map is fixed and documented
- [x] **MAT-04**: A starter set (stone, brick, cobble, clay, gravel, plank) ships with licence notes; an ADR marks the format unstable

### LAB: Material sheet and CPU reference render (Phase 46)
- [x] **LAB-01**: A versioned RON sheet names materials, grid rows and columns, camera, light rig and resolution; invalid sheets give typed errors
- [x] **LAB-02**: A CPU renderer draws lit spheres (GGX, normal and height relief) on black to a deterministic image, using no banned float ops
- [x] **LAB-03**: The lab app renders PNG headlessly with no window and no GPU
- [x] **LAB-04**: CLI renders one material (`--material`) or a whole sheet (`--sheet`, `--out`); errors exit non-zero
- [x] **LAB-05**: The lab lives in `extensions/conventional-3d`, passes `check-deps`, flags named in `docs/sdk-usage.md`

### GPB: GPU PBR pass, goldens, live viewer (Phase 47)
- [x] **GPB-01**: A WGSL PBR pass renders the sheet offscreen via wgpu behind `--gpu`; CPU stays default
- [x] **GPB-02**: Per-OS goldens use the existing image-diff machinery on software adapters; a CPU-versus-GPU tolerance test skips on paravirtual adapters
- [x] **GPB-03**: `--live` shows the sheet in a window with material and sheet selection through `Vars`
- [x] **GPB-04**: An ADR and docs record the PBR model and its limits
- [x] **GPB-05**: The planetary detail-kernel parity test runs on WARP (skip removed) because the cause of the WARP divergence is found and fixed in the kernel (FXC folds the unsigned carry test), with a minimal repro kept and a regression test
- [x] **GPB-06**: The free-flight scripted-trace golden is one platform-independent value (quantised trace hash, drift bound measured), no `cfg(windows)`
- [x] **GPB-07**: The PBR pass and its CPU twin support tangent-space normal maps, bump mapping from a height map with a strength factor, and optional parallax mapping (per-material depth scale, off by default); an explicit `relief` selector lets one material be shown flat, normal-mapped, bumped and parallax-mapped in one sheet; CPU/GPU parity test, ADR note, docs

### IMP: glTF/GLB in the lab and assets convention (Phase 48)
- [x] **IMP-01**: A lab slot can hold a GLB mesh; glTF PBR factors and maps map onto the lab material
- [x] **IMP-02**: `assets/README.md` documents layout, Blender export settings, naming and licences
- [x] **IMP-03**: A small sample GLB is in a golden sheet; import errors are typed and shown by the CLI
- [x] **IMP-04**: Scene file asset references use the same paths

### WIR: Asset and scene wiring (Phase 49)
- [x] **WIR-01**: `AssetGraph` closure and release drive `ResidencyManager` (ADR-0059 gap)
- [x] **WIR-02**: Scene load can check asset references and reports all missing ids in one typed error (ADR-0058 gap)
- [x] **WIR-03**: The lab uses both; ADR amendments written

### HOT: Render pipeline reload and console input (Phase 50)
- [x] **HOT-01**: Shader hot reload covers render pipelines and keeps the old pipeline on error (ADR-0057 gap)
- [ ] **HOT-02**: Optional console text-entry widget in `debug-ui` runs `Vars` commands, off by default (deferred in Phase 50: the platform delivers no text input)
- [x] **HOT-03**: Flags and env vars documented; the watcher-to-overlay path is exercised in the live lab

### QA: Review and validation debt (Phase 51)
- [ ] **QA-01**: Code review of phases 36-44 with findings triaged; real bugs fixed with tests
- [ ] **QA-02**: VALIDATION.md for each of phases 36-44
- [ ] **QA-03**: fmt, clippy, check-deps and affected crate tests pass

## Out of scope for v1.9
Editor, material graph or node editor, ray tracing, IBL and environment lighting beyond the fixed rig, texture compression (ktx2), cook tool, Blender MCP integration code (assets only), physics, scripting.

## Traceability
| Phase | Requirements |
|-------|--------------|
| 45 | MAT-01..04 |
| 46 | LAB-01..05 |
| 47 | GPB-01..07 |
| 48 | IMP-01..04 |
| 49 | WIR-01..03 |
| 50 | HOT-01..03 |
| 51 | QA-01..03 |

Coverage: 31/31 mapped.
