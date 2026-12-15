# Dependency Direction

Dependencies flow downward only: a crate may depend only on crates of a strictly lower tier. Extensions depend on the engine through `engine-sdk`, and nothing under `crates/` ever depends on `extensions/` (Core Value, HLD 5.1 / 22.4).

| Crate | Path | Tier | May depend on |
|-------|------|------|---------------|
| `engine-math` | crates/engine-math | 0 | none |
| `engine-diagnostics` | crates/engine-diagnostics | 0 | none |
| `engine-core` | crates/engine-core | 1 | `engine-math`, `engine-diagnostics` |
| `engine-jobs` | crates/engine-jobs | 1 | `engine-diagnostics` |
| `engine-procedural` | crates/engine-procedural | 1 | `engine-math`, `engine-diagnostics` (currently none) |
| `engine-platform` | crates/engine-platform | 2 | `engine-core` |
| `engine-assets` | crates/engine-assets | 2 | `engine-core`, `engine-jobs` |
| `engine-world` | crates/engine-world | 2 | `engine-core`, `engine-math`; external `serde`, `ron`, `uuid` for the scene file (ADR-0058) |
| `engine-spatial` | crates/engine-spatial | 3 | `engine-math`, `engine-world` |
| `engine-render` | crates/engine-render | 3 | `engine-core`, `engine-math`, `engine-world`, `engine-assets` |
| `engine-streaming` | crates/engine-streaming | 3 | `engine-jobs`, `engine-assets`; dev-only: `engine-procedural` |
| `engine-render-wgpu` | crates/engine-render-wgpu | 4 | `engine-render`, `engine-core` |
| `debug-ui` | crates/debug-ui | 4 | `engine-diagnostics`; external `egui` only (no wgpu, winit, egui-winit) |
| `engine-sdk` | crates/engine-sdk | 5 | all engine-* crates above |
| `conventional-3d` | extensions/conventional-3d | 6 | `engine-sdk` |
| `physics-core` | extensions/physics/physics-core | 6 | `engine-math`, `engine-core`; external `serde`, `thiserror` only; render-free and never depended on by the core (ADR-0073) |
| `physics-demo` | extensions/physics/physics-demo | 7 | `physics-core`, `engine-sdk` (the live window, ADR-0078); external `png`, `ron`, `serde`, `thiserror`; headless PNG rendering, the pool table demonstration (ADR-0074, ADR-0078); dev-only: `engine-render-wgpu` (the window test on the software adapter) |
| `physics-materials` | extensions/physics/physics-materials | 7 | `physics-core`, `engine-sdk` (the render `Material` type); external `ron`, `serde`, `thiserror`; one surface-material definition that drives both the physics pair table and the PBR look, with wetness, wear and heat state and breakable bodies (ADR-0091, ADR-0092) |
| `script-core` | extensions/scripting/script-core | 6 | none of the workspace; external `rhai` and `thiserror` only; the sandboxed, budgeted script layer, which knows no engine or physics type and reaches the application through the `Host` trait (ADR-0087) |
| `planetary-core` | extensions/planetary/planetary-core | 6 | `engine-sdk` (defines the `HeightProvider` trait of the dataset arm of `PlanetTerrain`; knows nothing of tile files, ADR-0021) |
| `planetary-dataset` | extensions/planetary/planetary-dataset | 7 | `engine-sdk`, `planetary-core`; external `lz4_flex` (the only crate allowed to use it, ADR-0021) |
| `planetary-terrain` | extensions/planetary/planetary-terrain | 7 | `engine-sdk`, `planetary-core` |
| `planetary-app` | extensions/planetary/planetary-app | 8 | `engine-sdk`, `planetary-core`, `planetary-dataset` (opens the baked pack for `--dataset`), `planetary-terrain`; the example converts `--target` latitude/longitude to a direction with libm trigonometry, a command-line camera placement outside the deterministic path; dev-only: `engine-render`, `engine-render-wgpu` (atmosphere image-scene test, ADR-0019) |
| `planetary-bake` | extensions/planetary/planetary-bake | 8 | `engine-sdk`, `planetary-core`, `planetary-dataset`; external `tiff` and `sha2`; the only crate allowed to use trigonometry on geographic coordinates (ADR-0021) |
| `scripted-demos` | apps/scripted-demos | host application (exempt from tiers) | `engine-sdk`, `physics-core`, `physics-demo`, `physics-materials`, `script-core`: the host layer that binds the script layer to the engine, the physics world and the pool game; the only place two extension families meet (ADR-0088); under `apps/`, which is not an extension family, and R7 forbids anything else from depending on it |
| `village-demo` | apps/village-demo | host application (exempt from tiers) | `engine-sdk`, `engine-render-wgpu`, `conventional-3d`, `physics-materials`, `scripted-demos`: the dusk village demonstration (ADR-0105); under `apps/`, so R7 forbids anything else from depending on it |
| `xtask` | xtask | tooling (exempt from tiers) | none (uses cargo_metadata) |
| `ecs-bench` | spikes/ecs-bench | tooling (exempt from tiers) | `engine-math`, `engine-world`; the only crate allowed to depend on `hecs` (ADR-0017) |
| `alloc-bench` | spikes/alloc-bench | tooling (exempt from tiers) | `engine-sdk` (dev: `physics-core`); owns the one counting `GlobalAlloc` (the only code in the repository allowed `unsafe`, ADR-0054) |

## Checked rules

Enforced by `cargo xtask check-deps`; the IDs below are the exact rule IDs it reports.

- `core-depends-on-extension` (R1): no package under `crates/` may depend (normal, dev or build) on a package under `extensions/`.
- `wgpu-outside-allowed-crate` (R2): only `engine-render-wgpu` may declare a dependency on `wgpu` or on `egui-wgpu` (which links wgpu; ADR-0018). `debug-ui` has no GPU or window dependencies (pure `egui`).
- `winit-outside-allowed-crate` (R3): only `engine-platform` may declare a dependency on `winit`.
- `egui-in-core-crate`: crates in tiers 0-3 may not declare a dependency on `egui` (debug overlay stack stays in tier 4+: `debug-ui`, `engine-render-wgpu`, `engine-sdk`).
- `extension-cross-dependency` (R4): an extension family (`extensions/conventional-3d`, `extensions/physics/*`, `extensions/planetary/*`) may not depend on another family.
- `tier-violation` (R5): a workspace crate may only depend on workspace crates of a strictly lower tier.
- `unlisted-crate` (R6): every workspace package under `crates/` or `extensions/` must appear in the layer table (`xtask/src/layers.rs`).
- `app-depended-on` (R7): a package under `apps/` (a host application, ADR-0088) may depend on several extension families, which is the one place they meet; no package outside `apps/` may depend on one.

## Third-party isolation

`wgpu` is allowed only in `engine-render-wgpu`, and `winit` only in `engine-platform`. `gltf` is allowed only in `conventional-3d`, and `image` only in `conventional-3d` and `gltf` (ADR-0007). This is enforced directly by `cargo xtask check-deps` (declared dependencies) and transitively by cargo-deny `[bans]` `wrappers` (`deny.toml`).

## Canary (PLAN-01)

`cargo xtask check-canary` resolves the full (transitive) dependency graph of `conventional-3d` (normal, dev and build edges) and reports rule `canary-planetary-reachable` if any package named `planetary-*` or located under `extensions/planetary/` is reachable. The negative fixture `xtask/fixtures/canary-leak` (a transitive-only leak via `engine-sdk`) must fail. CI additionally deletes `extensions/planetary` and builds, tests and runs the app headless (ADR-0007).

Planetary crates depend on each other only inside the `extensions/planetary` family via path dependencies declared in their own manifests (never in root `[workspace.dependencies]`), so deleting the directory removes every reference.

`engine-streaming` and `engine-procedural` are general-purpose core crates (Phase 6, ADR-0008); planetary key and generator implementations live in `extensions/planetary` and reach them only through `engine-sdk`.

## How to add a crate

1. Add the member to the root `Cargo.toml`.
2. Add a row to `xtask/src/layers.rs` LAYERS with its tier.
3. Add a row to this document.
4. Run `cargo xtask check-deps` and `cargo test -p xtask`.

## Graph

```mermaid
graph TD
    engine-core --> engine-math
    engine-core --> engine-diagnostics
    engine-jobs --> engine-diagnostics
    engine-platform --> engine-core
    engine-assets --> engine-core
    engine-assets --> engine-jobs
    engine-world --> engine-core
    engine-world --> engine-math
    engine-spatial --> engine-math
    engine-spatial --> engine-world
    engine-render --> engine-core
    engine-render --> engine-math
    engine-render --> engine-world
    engine-render --> engine-assets
    engine-render-wgpu --> engine-render
    engine-render-wgpu --> engine-core
    engine-streaming --> engine-jobs
    engine-streaming --> engine-assets
    engine-streaming -.-> engine-procedural
    engine-sdk --> engine-streaming
    engine-sdk --> engine-procedural
    engine-sdk --> engine-platform
    engine-sdk --> engine-spatial
    engine-sdk --> engine-render
    engine-sdk --> engine-render-wgpu
    conventional-3d --> engine-sdk
    physics-core --> engine-math
    physics-core --> engine-core
    physics-demo --> physics-core
    physics-demo --> engine-sdk
    planetary-core --> engine-sdk
    planetary-terrain --> engine-sdk
    planetary-terrain --> planetary-core
    planetary-app --> engine-sdk
    planetary-app --> planetary-core
    planetary-app --> planetary-dataset
    planetary-app --> planetary-terrain
    planetary-dataset --> engine-sdk
    planetary-dataset --> planetary-core
    planetary-bake --> engine-sdk
    planetary-bake --> planetary-core
    planetary-bake --> planetary-dataset
```
