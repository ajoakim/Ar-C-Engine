# Architecture

## The rule

The engine core is general-purpose and independent of any specialised capability. Planetary topology, terrain, datasets, physics and the like live in extensions that depend on `engine-sdk`; nothing under `crates/` depends on `extensions/`. Decisions are recorded as ADRs ([index](ADR-Index)).

## Tiers

A crate may depend only on workspace crates of a strictly lower tier (ADR-0002, ADR-0003).

| Tier | Crates | Role |
|------|--------|------|
| 0 | `engine-math`, `engine-diagnostics` | f64 `WorldPos`, frames, conventions; logging, spans, frame stats |
| 1 | `engine-core`, `engine-jobs`, `engine-procedural` | lifecycle, `Vars`, timeline, events; prioritised cancellable jobs; deterministic seeded generators |
| 2 | `engine-platform`, `engine-assets`, `engine-world` | windowing and input (only `winit` user); resource ids, residency, asset graph; entities, transforms, scene file |
| 3 | `engine-spatial`, `engine-render`, `engine-streaming` | spatial queries; backend-agnostic render scene, render graph and backend trait; generic keyed streaming |
| 4 | `engine-render-wgpu`, `debug-ui` | the wgpu 30 backend (only `wgpu` user); egui debug panel |
| 5 | `engine-sdk` | public facade: `App`, `Runtime`, `run_app` |
| 6 and up | extensions | `conventional-3d`, `physics-core`, `physics-demo`, `planetary-core`, `-dataset`, `-terrain`, `-app`, `-bake` |

Tooling crates: `xtask` (checker and policy tests), `spikes/ecs-bench`, `spikes/alloc-bench`. The authoritative table is [dependency-direction.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture/dependency-direction.md) and `xtask/src/layers.rs`; a docs policy test keeps them equal to the workspace.

## Enforced rules

`cargo xtask check-deps` reports these rule ids: `core-depends-on-extension`, `wgpu-outside-allowed-crate`, `winit-outside-allowed-crate`, `egui-in-core-crate`, `extension-cross-dependency`, `tier-violation`, `unlisted-crate`. CI also runs the checker against fixtures in `xtask/fixtures/` that must fail. `cargo xtask check-canary` fails with `canary-planetary-reachable` if the conventional app's dependency graph reaches a planetary crate, and a CI job builds, tests and runs the conventional app with `extensions/planetary` deleted. `cargo deny` enforces licences and bans.

## Conventions

Meters, right-handed, Y-up, -Z forward, reversed-Z with `Depth32Float` (ADR-0001). World positions are f64 and rendered camera-relative in f32 with origin rebasing (ADR-0004).

## Choices worth knowing

- wgpu sits behind an engine-owned `RenderBackend` trait; `NullBackend` records frames for headless tests (ADR-0005).
- No ECS: `engine_world::World` with generational ids stays; a spike against `hecs` set the criteria for revisiting (ADR-0017).
- Streaming never blocks rendering: priorities, budgets, cancellation, coarse-parent fallback (ADR-0008).
- Physics is an extension with no dependency from the core (ADR-0073).

More: [architecture overview](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/architecture-overview.md), [assumptions](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/assumptions.md), [limitations](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/limitations.md).
