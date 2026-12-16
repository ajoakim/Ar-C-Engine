# Ar-c_engine

A general-purpose 3D engine in Rust: a strictly layered core, and specialised capabilities that live in extensions. The core never assumes planets, physics or any one application. Reference applications prove that claim by being demanding.

**The core-value rule.** The engine core stays general-purpose and independent of every specialised capability (planetary rendering, physics, scripting, an editor). Extensions depend on the core through `engine-sdk`; the core never names an extension. `cargo xtask check-deps` and a CI canary that deletes the planetary crates and still builds the conventional app enforce this.

> **Status: early development, APIs will change.** Milestones v1.0 to v1.17 are shipped (see [status](#status-by-milestone)). Local verification has been Windows-first; hosted CI covers Linux, macOS and Windows.

The long-form documentation is the **[project wiki](https://github.com/ajoakim/Ar-C-Engine/wiki)**; its source is [docs/wiki/](docs/wiki/Home.md) and is published with `scripts/sync-wiki.sh`.

## Gallery

Planetary reference app (real Earth baked from GEBCO and Blue Marble, and seeded generated worlds):

| | | |
|---|---|---|
| ![Sunset over the ocean](docs/images/sunset-over-ocean.jpg) | ![Limb of the Earth from 400 km with sun glint](docs/images/limb-with-sun-glint.jpg) | ![Antarctica at the terminator](docs/images/terminator-antarctica.jpg) |
| Sunset at sea level | The limb from 400 km | Terminator over Antarctica |
| ![Himalaya from 120 km](docs/images/horizon-himalaya.jpg) | ![A desert world at the terminator](docs/images/generated-desert.jpg) | ![An ice world from orbit](docs/images/generated-ice.jpg) |
| Himalaya from 120 km | Generated desert world | Generated ice world |

Material lab (nine real CC0 scans, rendered identically by a CPU reference and a GPU pass) and the physics pool demo:

![Material lab reference sheet: nine scanned materials on spheres](docs/images/material-sheet-reference.png)

| | |
|---|---|
| ![The pool window with the cue aimed at the rack](docs/images/physics/pool/live_aim.png) | ![A break, twelve frames](docs/images/physics/pool/break/sheet.png) |
| `pool_demo --scene break --aim`: the cue, aim line and rack in the engine's lit PBR path | `pool_demo --scene break`: ray-traced frames of the break |

Scripting and materials (v1.14): a pool game whose rules are a Rhai script, and surfaces that wet, wear, heat and break:

| | |
|---|---|
| ![Eight surfaces dry, wet, worn, hot and burnt](docs/images/materials/material_sheet.png) | ![Glass and ceramic breaking](docs/images/materials/materials_fracture.png) |
| `material_demo --scene sheet` | `material_demo --scene fracture` |

In-scene text (v1.15): the pool window shows the power as percent and m/s on the meter and numbers and names the contacts of the shot prediction (built-in 5x7 font, CPU twin and GPU pass equal byte for byte). A backquote opens a console that types commands such as `set render.exposure 2`.

Demonstration foundations (v1.16): what a conventional showcase scene needs. Seeded instance scatter and foliage with mesh level of detail, image-based lighting (SH irradiance and prefiltered specular, CPU twin and GPU equal), glTF materials that keep their PBR maps and emissive on import, and a water plane in the post chain (CPU twin, pond with a foam rim); asset sidecars record each file's licence ([content pipeline](docs/content-pipeline.md)).

| | |
|---|---|
| ![A meadow of scattered trees and grass](docs/images/meadow-scatter.png) | ![A pond with a foam rim](docs/images/water-pond.png) |
| `gpu_scatter`: 8879 instances in four batches | `gpu_water`: the pond basin filled by `PostSettings::water` |

German village demonstration (v1.17, overhauled in v1.18, drawn with scanned CC0 photographic textures in v1.19, blue-hour light and real window openings in v1.20, clouds, depth of field, a castle, a ruined abbey and a curved street in v1.21): an old town of half-timbered houses around cobbled streets built from a procedural Rust building kit, real trees, photographic PBR maps from Poly Haven (`assets/photo`, procedural maps with `--procedural-textures`), film grain and chromatic aberration in the grade pass, the v1.16 foundations, firelit tavern interior, wet, snow and char material states, a script-driven tankard-and-skittles game room, animated wheel, sign and smoke, and a camera tour (`apps/village-demo`, [wiki](docs/wiki/German-Village.md)).

| | |
|---|---|
| ![A cobbled street at dusk](docs/images/village/street.png) | ![Four times of day](docs/images/village/times-of-day.png) |
| `village --shot street` | `--sun` and `--azimuth`: sunrise, noon, golden hour, blue hour |

More pictures are on the wiki: [Home](docs/wiki/Home.md), [Scripting-and-Materials](docs/wiki/Scripting-and-Materials.md), [Planetary](docs/wiki/Planetary.md), [Material-Lab](docs/wiki/Material-Lab.md), [Physics-and-Pool](docs/wiki/Physics-and-Pool.md).

## Quick start

Requires [rustup](https://rustup.rs); `rust-toolchain.toml` pins the toolchain (1.99.0) and rustup installs it. Use `--release` for anything you run, and allow a few GB for `target/`.

| What | Command |
|------|---------|
| Build and test everything | `cargo build --workspace` then `cargo test --workspace --locked` |
| Conventional 3D scene (glTF, lights, fly camera) | `cargo run --release -p conventional-3d --example basic_scene` |
| Planet, free flight | `cargo run --release -p planetary-app --example planetary_flight` |
| Generated planet from a seed | `cargo run --release -p planetary-app --example planetary_flight -- --planet-seed 7` (or `--archetype desert\|ice\|rocky-airless`) |
| Scripted orbit-to-surface descent | `cargo run --release -p planetary-app --example planetary_flight -- --descent --perf-log flight.csv` |
| Material lab, CPU image of the reference sheet | `cargo run --release -p conventional-3d --example material_lab -- --sheet extensions/conventional-3d/assets/sheets/reference.sheet.ron --out target/lab.png` |
| Same, on the GPU pass | add `--gpu` (fails if no adapter can run compute; it never falls back to the CPU) |
| Material lab in a window | `cargo run --release -p conventional-3d --example material_lab -- --live --sheet extensions/conventional-3d/assets/sheets/reference.sheet.ron` (add `--gpu`) |
| Physics sheets (CPU ray traced PNGs) | `cargo run --release -p physics-demo --example physics_frames -- --out target/physics` |
| Physics scene in a window | `cargo run --release -p physics-demo --example physics_frames -- --live` |
| Pool break, pictures | `cargo run --release -p physics-demo --example pool_demo -- --scene break --out target/pool` |
| Pool break, window | `cargo run --release -p physics-demo --example pool_demo -- --scene break --live` |
| Pool, play with a cue | `cargo run --release -p physics-demo --example pool_demo -- --scene break --aim --save-session session.replay.ron` |
| Replay a trace bit for bit | `cargo run --release -p physics-demo --example pool_demo -- --verify session.replay.ron` |
| Scripted pool (rules as a script), window | `cargo run --release -p scripted-demos --example scripted_pool -- --live` |
| Scripted pool, pictures and trace | `cargo run --release -p scripted-demos --example scripted_pool -- --shots 4 --record pool.replay.ron` |
| Materials: sheet, slide, fracture | `cargo run --release -p scripted-demos --example material_demo -- --scene fracture` |
| Layer and canary rules | `cargo xtask check-deps` and `cargo xtask check-canary`; licences with `cargo deny check` |

Every flag of every example, the `App` API and the settings menu are in [docs/sdk-usage.md](docs/sdk-usage.md). Real-Earth packs are baked locally with `planetary-bake` and are never committed; see the [wiki](docs/wiki/Planetary.md) and [ADR-0021](docs/architecture/adr/0021-dataset-backed-planets.md).

## Crates and extensions

Dependencies point down only; a crate may depend on crates of a strictly lower tier.

| Tier | Crates |
|------|--------|
| 0 | `engine-math`, `engine-diagnostics` |
| 1 | `engine-core`, `engine-jobs`, `engine-procedural` |
| 2 | `engine-platform` (only `winit` user), `engine-assets`, `engine-world` |
| 3 | `engine-spatial`, `engine-render`, `engine-streaming` |
| 4 | `engine-render-wgpu` (only `wgpu` user), `debug-ui` |
| 5 | `engine-sdk`, the public facade |
| Extensions | `extensions/conventional-3d` (meshes, lights, materials, material lab); `extensions/planetary/*` (`planetary-core`, `-dataset`, `-terrain`, `-app`, `-bake`); `extensions/physics/*` (`physics-core`, `physics-demo`, `physics-materials`); `extensions/scripting/script-core`; `apps/scripted-demos` (the host where scripting meets physics) |

Detail and the machine-checked table: [docs/architecture-overview.md](docs/architecture-overview.md) and [docs/architecture/dependency-direction.md](docs/architecture/dependency-direction.md).

## Status by milestone

Truth source: [.planning/MILESTONES.md](.planning/MILESTONES.md).

| Milestone | Shipped | What it delivered |
|-----------|---------|-------------------|
| v1.0 Engine prototype | 2026-11-27 | Layered core, conventional and planetary reference apps, hex-grid planet from orbit to surface |
| v1.1 Visual fidelity and flight | 2026-12-05 | Real Earth from baked datasets, 6DOF flight, HDR atmosphere, optional ray tracing |
| v1.2 Planet generator | 2026-12-06 | Seeded rocky, desert and ice worlds |
| v1.3 Renderer foundations | 2026-12-06 | Render graph, capability negotiation, GPU-culled instancing |
| v1.4 Lighting and atmosphere | 2026-12-06 | Lights, cascaded and local shadows, AO, TAA, OIT, grading, generic atmosphere and fog |
| v1.5 GPU generation and streaming | 2026-12-08 | Parity-tested GPU terrain compute paths, all off by default after measurement |
| v1.6 GPU cell completion | 2026-12-10 | GPU colour and cells reach the draw path; verdict: defaults stay CPU |
| v1.7 Engine foundations | 2026-12-11 | Job counters, typed events, input actions, crash report, profiler panel |
| v1.8 Content and tooling | 2026-12-11 | Runtime variables and console, shader hot reload, scene file, asset graph |
| v1.9 Quality and material lab | 2026-12-12 | PBR material files, headless material lab, GLB models, review of phases 36-44 |
| v1.10 Material lab II | 2026-12-12 | Nine CC0 scans, threaded CPU renderer, mips, AO, IBL, relief, visual regression gate |
| v1.11 Physics foundations | 2026-12-12 | Deterministic rigid-body extension, pool table, replay traces and picture gate |
| v1.12 Pool game: look and play | 2026-12-13 | PBR in the lit path, pool window look, cue aiming and replayable played sessions |
| v1.13 Force control and prediction | 2026-12-13 | Pull-back force control, a shot predicted on a clone of the game and drawn in the window |
| v1.14 Scripting and material simulation | 2026-12-13 | Sandboxed Rhai scripts with hot reload, a scripted pool game, surfaces that wet, wear, heat and break |
| v1.15 Debt paydown and in-scene text | 2026-12-13 | Corrected contact rebound, first-contact fouls, in-scene text, a typed console, software-adapter tests enforced and a WARP crash fixed |
| v1.16 Demonstration foundations | 2026-12-14 | Instance scatter and foliage, mesh LOD, image-based lighting, glTF PBR materials, water, asset sidecars with licences |
| v1.17 German village demonstration | 2026-12-14 | Procedural building kit, dusk village with a firelit tavern, wet/snow/char states, scripted tavern physics, animated props, camera tour |

Known gaps are recorded per milestone in `.planning/milestones/` and in [docs/limitations.md](docs/limitations.md). Direction after v1.17: [docs/game-engine-roadmap.md](docs/game-engine-roadmap.md).

## Testing and CI gates

- **The CPU is the truth.** Every GPU path has a CPU twin or reference. GPU output must match it within a measured bound (for the material lab 2 levels on the software adapter, bit-identical in practice); a parity failure is root-caused, never a reason to loosen a bound or regenerate a golden.
- **Image-diff goldens** run on software adapters (WARP on Windows, lavapipe on Linux; macOS has none, so no GPU goldens there). `ARC_REQUIRE_ADAPTER=1` and `ARC_REQUIRE_GOLDENS=1` turn skips into failures; `ARC_UPDATE_GOLDENS=1` rewrites goldens deliberately.
- **Visual regression gates with negative controls**: the material lab ([docs/visual-regression-gate.md](docs/visual-regression-gate.md)) and the pool scenes ([docs/physics-visual-gate.md](docs/physics-visual-gate.md)) each list changes that must fail the gate, so the gate cannot go slack unnoticed.
- **Golden regeneration with review**: `scripts/update-lab-goldens.sh` and `scripts/update-physics-goldens.sh` rewrite goldens and write a contact sheet (old, new, difference x 8) to look at before committing.
- **Determinism**: procedural generation and the physics world are golden-hash and replay-trace tested bit for bit.
- **Dependency gates**: `check-deps`, `check-canary` and `cargo deny` in CI; policy tests in `xtask/tests/docs_policy.rs` keep docs and the layer table in step with the workspace.

## Documentation

- [Wiki source](docs/wiki/Home.md): getting started, architecture, rendering, material lab, planetary, physics and pool, assets, testing, ADR index, roadmap, contributing
- [Architecture overview](docs/architecture-overview.md): layers, crates, extension model, decision index
- [SDK usage guide](docs/sdk-usage.md): building and running the examples, the `App` API, tests and benchmarks
- [Assumptions](docs/assumptions.md) and [limitations](docs/limitations.md)
- [Architecture Decision Records](docs/architecture/adr/README.md) (ADR-0001 to ADR-0083)
- [Planetary catalogue](docs/planetary-catalog.md) and the [planetary-app README](extensions/planetary/planetary-app/README.md) (full flag list, CSV columns)

Planning artifacts (requirements, roadmap, phase plans, research) are in [.planning/](.planning/).

## Data credits

Real-Earth packs are built from GEBCO 2026 (credit: GEBCO Compilation Group (2026) GEBCO 2026 Grid) and NASA Earth Observatory Blue Marble imagery (data courtesy Reto Stockli, NASA/GSFC). No dataset is distributed in this repository. The nine material-lab scans are CC0 from ambientCG; see [THIRD_PARTY_DATA.md](THIRD_PARTY_DATA.md).

## License

Dual-licensed under MIT OR Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
