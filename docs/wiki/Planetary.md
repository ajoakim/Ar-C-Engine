# Planetary extension

`extensions/planetary` is the engine's stress test: a streamed planet you fly from orbit to the surface. Its code lives only in the extension (`planetary-core`, `planetary-dataset`, `planetary-terrain`, `planetary-app`, `planetary-bake`); the general crates never depend on it, and a CI canary proves it.

| | |
|---|---|
| ![Sunset over the ocean](images/sunset-over-ocean.jpg) | ![Terminator over Antarctica](images/terminator-antarctica.jpg) |
| ![Himalaya from 120 km](images/horizon-himalaya.jpg) | ![Peaks above valley fog](images/earth-himalaya-low-sun.jpg) |
| ![Sunrise at the limb](images/earth-limb-sunrise.jpg) | ![Rocky airless world](images/generated-rocky-airless.jpg) |

## What it does

- Terrain on a generic `Topology` trait with a hex-grid (default) and a cube-sphere; screen-space-error LOD, horizon and frustum culling, skirts and shared-border sampling for crack-free borders, geomorphing (ADR-0010 to ADR-0014).
- Deterministic generators (v1, v2, v3 with continents, mountain belts, plateaus, valleys), golden-hash tested (ADR-0008, ADR-0015, ADR-0020).
- Real Earth: `--dataset <pack>` streams a baked pyramid (GEBCO heights, NASA Blue Marble colour, water classes) through the same LOD path. Packs are built locally with `planetary-bake` and never committed (ADR-0021).
- Look: HDR chain with ACES, bloom and auto exposure; physical atmosphere (Rayleigh, Mie, ozone) from ground to space; ocean Fresnel and sun glint; a cloud shell with shadows (ADR-0022 to ADR-0026).
- Real sun and moon from published low-precision ephemerides: `--sun utc`, `--utc <ISO time>`, `--time-scale <x>` (ADR-0027).
- Generated worlds: `--planet-seed <n>` and `--archetype rocky-airless|desert|ice` (ADR-0033, [planetary catalogue](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/planetary-catalog.md)).
- Free 6DOF flight, a scripted descent, path record and replay, a CSV telemetry log and headless benchmarks.
- Optional GPU generation paths and experimental ray-traced shadows (`--features raytracing`, `ARC_RT=1`, `--rt shadows,...`), all off by default (ADR-0029, ADR-0050).

## Generated worlds

| | |
|---|---|
| ![Desert world](images/generated-desert.jpg) | ![Ice world](images/generated-ice.jpg) |
| ![Desert from orbit, seed 10](images/generated-desert-orbit-seed10.jpg) | ![Rocky airless](images/generated-rocky-airless.jpg) |

## Commands

```sh
cargo run --release -p planetary-app --example planetary_flight
cargo run --release -p planetary-app --example planetary_flight -- --planet-seed 7
cargo run --release -p planetary-app --example planetary_flight -- --archetype desert --planet-seed 3
cargo run --release -p planetary-app --example planetary_flight -- --descent --perf-log flight.csv
cargo run --release -p planetary-app --example planetary_flight -- --record-path flight.path
cargo run --release -p planetary-app --example planetary_flight -- --replay-path flight.path --perf-log replay.csv
cargo run --release -p planetary-app --example planetary_flight -- --bench-descent
cargo run --release -p planetary-app --example planetary_flight -- --dataset target/earth/gebco-l6s --target 46.5,10 --utc 2026-06-21T05:00:00Z --time-scale 3600
```

The F3 overlay needs `--features debug-overlay`; with it F1 opens a settings menu that writes `planetary_flight.ron`. Every flag is in [docs/sdk-usage.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/sdk-usage.md) and the [planetary-app README](https://github.com/ajoakim/Ar-C-Engine/blob/master/extensions/planetary/planetary-app/README.md).

## Baking the real Earth

The bake tool downloads source data from the publishers (large, resumable), so run each step deliberately; sizes, licences and the catalogue are in ADR-0021.

```sh
cargo run --release -p planetary-bake -- fetch --dataset gebco2026-ice --cache target/earth-cache
cargo run --release -p planetary-bake -- bake --out target/earth/gebco-l5 --finest-level 5 --dataset gebco2026-ice --source <tile.tif> ...
cargo run --release -p planetary-bake -- bake-colour --pack target/earth/gebco-l5 --source <colour image>
cargo run --release -p planetary-bake -- bake-water --pack target/earth/gebco-l5
cargo run --release -p planetary-bake -- verify target/earth/gebco-l5
```

Credits: GEBCO 2026 Grid (GEBCO Compilation Group) and NASA Earth Observatory Blue Marble (Reto Stockli, NASA/GSFC). No dataset is in the repository. Image review routine for generated worlds: [planet-review-routine.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/planet-review-routine.md).
