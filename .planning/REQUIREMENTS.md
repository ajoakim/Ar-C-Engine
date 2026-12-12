# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-11
**Milestone:** v1.8 Content and tooling
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below: general-purpose engine crates only (`engine-core`, `engine-assets`, `engine-world`, `engine-render-wgpu`, `engine-sdk`, `debug-ui`); `engine-core` names no planets, terrain or graphics API; no ECS, physics, scripting, editor, cook tool or new heavy dependency (HLD 22.4); simple measurable implementations with tests first-class; every new flag or environment variable is named in `docs/sdk-usage.md`; existing goldens and descent benchmarks stay unchanged. Archive of v1.7: `milestones/v1.7-REQUIREMENTS.md`.

Scope note: promoted from the architecture review backlog are 999.31 (Phase 41), 999.26 (Phase 42), 999.30 (Phase 43) and 999.27 (Phase 44). Deferred because they need external services, a consumer first or carry large design risk: 999.28 cook tool, 999.29 asset sources, 999.25 semver tooling, 999.24 collision trait, 999.36 GPU cells, 999.37 remainder.

## v1.8 Requirements

### VAR: Runtime variables and console commands (Phase 41, backlog 999.31)
- [x] **VAR-01**: A typed variable registry `Vars` in `engine-core` (bool, int, float, text) with name, documentation, default and an optional numeric range; registering a duplicate or an invalid default is a typed error; out-of-range and wrong-type sets are rejected, never clamped silently
- [x] **VAR-02**: Changes are observable: a change generation counter and a drained list of changed names, so a module reacts to a live edit without polling every value
- [x] **VAR-03**: Layers: a per-user file (ron, only non-default values, size capped) and an `ARC_VARS` environment override are applied over defaults; values for names not yet registered wait and are validated at registration; rejected entries are reported, not fatal
- [x] **VAR-04**: A text command interpreter (`help`, `list [prefix]`, `get`, `set`, `reset`) returns plain text lines; `SceneState` carries a `Vars`, `Runtime` applies `ARC_VARS` at construction, and overlay notes can list non-default values; ADR-0056 revisits the read-only overlay rule (ADR-0018) and records that text entry waits for text input events

### SHD: Shader hot reload with error overlay (Phase 42, backlog 999.26)
- [x] **SHD-01**: WGSL validation with naga returns the error text with line information without creating a GPU object
- [x] **SHD-02**: A reload keeps the previous pipeline when the new source fails and reports the error; on success the pipeline is swapped
- [x] **SHD-03**: An opt-in file watch (off by default) reloads edited shaders and the error appears in the overlay

### SCN: Scene description format and save/load (Phase 43, backlog 999.30)
- [x] **SCN-01**: A versioned serde scene file (entities, names, transforms, parent links, plain properties, asset references by `AssetId`) with a size cap and typed errors
- [x] **SCN-02**: `World` saves to and loads from the format; a round trip reproduces entities, hierarchy and transforms exactly
- [x] **SCN-03**: Unknown version, dangling parent, duplicate id and unknown fields give typed errors; the format is marked unstable in the docs
- [x] **SCN-04**: The property schema decision (plain values now, derive-based schema later) is recorded in an ADR

### AST: Asset dependencies and lifetime classes (Phase 44, backlog 999.27)
- [x] **AST-01**: A dependency graph over `AssetId` (add, remove, cycle rejection, transitive closure in a stable order)
- [x] **AST-02**: Lifetime classes (global, level, transient) with release by class; a composite releases only when no live dependent remains
- [x] **AST-03**: A post-load hook runs once after a load completes, in dependency order
- [x] **AST-04**: ADR records the composite resource model; docs and limitations updated

## Future Requirements

- Cook tool (999.28), asset sources (999.29), semver tooling (999.25), collision trait (999.24), console text entry once text input events exist, gamepad backend
- GPU debt carried from v1.6: 999.36, GRAPH-02, PROF-01, AO-01, VOL-02, sky-view table, hex kernels, 999.34

## Out of Scope

| Feature | Reason |
|---------|--------|
| ECS, scheduler framework, physics, scripting, editor | Remain out of scope; ADR-0017 |
| Cook tool, asset source abstraction, web target | Need external services or a consumer first |
| Derive-based reflection | Decide after the plain-value scene format has a consumer |
| Planetary-specific work | Core must stay general |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| VAR-01 to VAR-04 | Phase 41 | Complete |
| SHD-01 to SHD-03 | Phase 42 | Complete |
| SCN-01 to SCN-04 | Phase 43 | Complete |
| AST-01 to AST-04 | Phase 44 | Complete |

**Coverage:** 15 requirements, each mapped to exactly one phase.
