# Ar-c_engine

A general-purpose 3D engine in Rust with a strictly layered core and pluggable extensions. The core stays independent of any specialised capability; two reference apps exercise it:

- **Conventional 3D** (`extensions/conventional-3d`): lit meshes, materials, glTF, fly camera. Builds and runs with every planetary crate removed (enforced in CI).
- **Planetary** (`extensions/planetary`): a streamed planet you can fly down to from orbit, with level-of-detail terrain on a hex-grid or cube-sphere topology. The planet is either procedurally generated or a real Earth baked from open datasets. The planetary work is the engine's stress test: it was chosen because it is hard, and every capability it needs lives in the core or a general extension, never in planetary-only code.

> **Status: early development.** The v1.0 milestone (Phases 1-8, including the hex-grid planet, descent performance and hardening) is complete; its audit found all 45 requirements satisfied, with remaining tech debt in `.planning/v1.0-MILESTONE-AUDIT.md`. Milestone v1.2 (seeded planet generator) is complete: a seed picks a rocky airless, desert or ice world. Milestone v1.1 (visual fidelity and flight) is nearly done: Phases 9 to 13, 15 (HDR atmosphere, lighting, clouds, real-time sun and moon) and 16 (GPU offload, with an experimental ray-tracing spike and its shadow cost options) are built; the real-Earth dataset planet (Phase 14) awaits a final data sign-off and a flight acceptance. A long-term roadmap of advanced engine capabilities (GPU-driven rendering, a surface mesh pipeline, shadows, animation, tooling) is in [.planning/research/advanced-engine-roadmap.md](.planning/research/advanced-engine-roadmap.md). APIs will change. Hosted CI for Linux, macOS and Windows is configured, but local verification has been Windows-first. See [.planning/ROADMAP.md](.planning/ROADMAP.md).

## Highlights

- Precision: f64 world positions, camera-relative f32 rendering, origin rebasing.
- Rendering behind an engine-owned backend boundary (wgpu 30 first, a null backend for headless tests), reverse-Z depth.
- Asynchronous streaming with priorities, cancellation, budgets and coarse-parent fallback; rendering never blocks on generation.
- Deterministic procedural generation (exact-arithmetic, golden-hash tested; see ADR-0008).
- Planet terrain: screen-space-error LOD with horizon and frustum culling, crack-free borders (skirts plus shared-border sampling), generic `Topology` trait with hex-grid and cube-sphere implementations.
- Geomorphing: a per-vertex morph target and per-piece factor make level-of-detail handovers smooth (ADR-0014).
- Scale and relief: mid-scale ridge terrain (generator v2), slope-based rock colouring, relief lighting and distance haze (ADR-0015).
- Present-mode control and a live window-title readout of altitude, speed, level and frame time (ADR-0016).
- Debug overlay: press F3 (build with `--features debug-overlay`) for the LOD histogram, selected/drawn counts, streaming queue, memory and upload budgets and frame/prepare times (ADR-0018).
- Minimal atmosphere: a sun-tinted sky plus an opaque limb-ring mesh around the planet for the non-HDR path; `--no-atmosphere` turns it off (ADR-0019). The HDR chain above replaces it with a physical atmosphere.
- Free-flight 6DOF camera: roll with Z/X, camera-relative strafe and vertical thrust, and F to toggle between free-flight and planet-aligned orientation; the scripted descent is unchanged.
- Terrain relief (in progress): generator v3 adds continents, mountain belts, plateaus, drainage valleys and a land-cover palette, selectable with `--generator 3` (v2 stays the default until the v3 flight approval; ADR-0020 is a draft).
- Real Earth (`--dataset <dir>`): a tile pyramid baked from open elevation, bathymetry and satellite colour data streams through the same LOD path as generated terrain. A separate bake tool (`planetary-bake`) downloads the source data from its publishers with resume and checksum checks, and reprojects it to the cube-face pyramid. Heights come from GEBCO, colour from NASA Blue Marble, with a water-class layer so land below sea level stays land and lakes sit flat in their basins; detail below the data resolution is synthesised and amplitude-capped. Baked packs are never committed, and the attribution for each source is written into the pack (ADR-0021).
- Photographic orbit look: an HDR render chain with ACES tone mapping, bloom and automatic exposure; a physically based atmosphere (Rayleigh, Mie and ozone, with precomputed tables) that is continuous from the ground to deep space, with aerial perspective and limb glow; surfaces lit through the atmosphere with sun extinction, sky ambient, ocean Fresnel reflection and sun glint; and a global cloud shell with weather structure and shadows. Each effect has a flag: `--no-post`, `--no-atmosphere`, `--no-clouds`, `--cloud-quality`, `--exposure`, `--sun` (ADR-0022 to ADR-0025).
- Real sun and moon: the default sky for the real Earth follows the system's current UTC (`--sun utc`, `--utc <ISO time>`, `--time-scale <x>`). The Sun's and Moon's positions, the Moon's phase and Earth's rotation angle come from published low-precision ephemeris formulas (about 0.01 degrees for the Sun, 0.1 to 0.3 degrees for the Moon), the Moon is drawn at its true direction and apparent size with phase shading, and the stars rotate with sidereal time. `--sun cycle:<minutes>` gives a day and night loop, and `--sun follow` keeps the old headlight sun, which is continuous over the poles (ADR-0027, ADR-0026 for the smooth shoreline field and cloud depth texel fix).
- Streaming that anticipates: a velocity lookahead selects and prefetches the cells the camera will need, at lower priority than the current view, and per-frame GPU uploads are capped by bytes (`--lookahead`, `--upload-kb`). Free-flight speed is smoothed so crossing ridges does not make it lurch.
- Generated planets (`--planet-seed <n>`, `--archetype rocky-airless|desert|ice`): a seed deterministically yields a planet profile (archetype, radius, terrain layers, atmosphere, clouds). Rocky airless worlds have grey palettes, craters, a black starry sky and a sharp terminator; desert worlds have an iron-oxide palette, dry basins and a thin butterscotch atmosphere; ice worlds have a bright palette, long ridge lines, few craters and a specular response. Combining the flags with `--dataset` or `--generator` is an error. See `docs/planetary-catalog.md` and `docs/planet-review-routine.md`.
- Regression and performance tests: image-diff goldens rendered on software adapters in CI, and criterion benches (non-blocking CI job).
- Telemetry: frame time, altitude, selection and streaming stats, per-scope prepare timings, morph and handover statistics, CSV log, and headless descent and streaming benchmarks.

## Gallery

Renders from the offscreen review harness on the real-Earth pack (GEBCO heights, NASA Blue Marble colour), with the physical atmosphere, clouds and the real-time sun. Work in progress: coastlines and ground detail are still coarse in places.

![Sunset over the ocean, flat water reflecting the low sun](docs/images/sunset-over-ocean.jpg)
*Sunset at sea level: atmosphere-lit sky, ocean Fresnel reflection and sun glint.*

![Sunrise over a coast at 03:05 UTC on the June solstice](docs/images/sunrise-over-coast.jpg)
*Sunrise over a coast near Reykjavik at 2026-06-21T03:05Z, with the sun placed from the ephemeris.*

![The horizon from orbit with a sun glint on the sea and clouds](docs/images/limb-with-sun-glint.jpg)
*The limb at 400 km: thin atmosphere band against black space, sun glint, cloud layer.*

![The Red Sea and desert from 400 km, with the curved horizon](docs/images/horizon-red-sea.jpg)
*The Red Sea from 400 km, with the horizon and shelf-water turquoise.*

![The Himalaya region from 120 km, clouds and haze toward the horizon](docs/images/horizon-himalaya.jpg)
*The Himalaya region from 120 km, with aerial perspective toward the horizon.*

![Antarctica at the terminator, from 7000 km](docs/images/terminator-antarctica.jpg)
*Antarctica at the day/night terminator from 7000 km, lit by the real sun.*

![Snow peaks above valley fog with a low sun, from 9 km over the Himalaya](docs/images/earth-himalaya-low-sun.jpg)
*Peaks above valley fog from about 9 km over the Himalaya (27 N, 86.9 E), sun 6 degrees above the horizon, at 1920x1080.*

![Sunrise at the limb from 400 km: the sun on the horizon behind a red and blue atmosphere line](docs/images/earth-limb-sunrise.jpg)
*Sunrise at the limb from 400 km over the Mediterranean region, with the atmosphere's red-to-blue line, at 1920x1080.*

### Generated planets

Offscreen renders of seeded worlds from the review routine.

![A rocky airless world at the terminator: craters, black starry sky, sharp shadows](docs/images/generated-rocky-airless.jpg)
*Rocky airless: craters under a raking sun, no atmosphere.*

![A desert world at the terminator with a thin atmosphere glowing at the limb](docs/images/generated-desert.jpg)
*Desert (seed 2): iron-oxide palette, dry basins and craters, and a thin butterscotch atmosphere glowing along the limb.*

![Low over a desert world: dunes under a pale butterscotch sky](docs/images/generated-desert-surface.jpg)
*Desert near the surface: the thin atmosphere gives a pale sky at the horizon.*

![An ice world from orbit with ridge lines and a sun specular](docs/images/generated-ice.jpg)
*Ice (seed 1): bright surface with a sun specular, long ridge lines, few craters, no atmosphere.*

All images below were rendered at 1920x1080.

![Rocky airless world, seed 11, from orbit](docs/images/generated-rocky-orbit-seed11.jpg)
*Rocky airless (seed 11) from orbit: large basins with bright rims and many small craters.*

![Rocky airless world, seed 5, low over a cratered terminator](docs/images/generated-rocky-terminator-seed5.jpg)
*Rocky airless (seed 5) near the terminator: long shadows in the craters under a grazing sun.*

![Desert world, seed 11, from orbit](docs/images/generated-desert-orbit-seed11.jpg)
*Desert (seed 11) from orbit: pale-rimmed basins on an iron-oxide surface, with the atmosphere softening the terminator.*

![Desert world, seed 5, a large crater near the terminator with a hazy limb](docs/images/generated-desert-terminator-seed5.jpg)
*Desert (seed 5) near the terminator: a large crater and the thin atmosphere glowing along the limb.*

![Ice world, seed 8, from orbit](docs/images/generated-ice-orbit-seed8.jpg)
*Ice (seed 8) from orbit: a long brown ridge line, blue-white mottling and a sun specular.*

## How generator v3 builds terrain

Each step is a pure, deterministic function of the surface direction (exact arithmetic, golden-hash tested), so the same seed gives the same planet on every machine. Generators 1 and 2 stay bit-identical. Details and measurements are in [ADR-0020](docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md).

1. **Continents.** A base layer shifted so land covers about 28 percent of the sphere (Earth is about 29), leaving real oceans.
2. **Plate-boundary belts.** A jittered cellular partition at plate scale (about 3300 km cells) puts a mountain belt along cell borders. Each belt has a sharp front on one side, a crest and spurs on the other, and tapers to nothing at cell vertices. A quarter of the borders carry no belt, so plains and gaps remain.
3. **Irregular clustering.** A strong low-frequency domain warp bends the belts, and a plate-scale density field gates them into clusters, so ranges are not evenly spaced.
4. **Minor ridges and hot-spot chains.** Finer side ridges branch only inside an active belt, and hot-spot chains appear where a rare region field is high.
5. **Mountain hierarchy.** A ridged multifractal with creases gives dominant summits of different heights, with heights following a bell curve rather than uniform humps.
6. **Orogens on continents.** Mountains are multiplied by a continent factor and the belt density is biased toward margins, so ranges sit on land and are skipped in the deep ocean.
7. **Plateaus and drainage valleys** are carved into the result.
8. **Land-cover colour** from latitude, altitude, moisture and slope, with height-derived normals for relief lighting.

`--relief <scale>` scales ridge, hill and mountain amplitudes (0.1 to 8.0) without raising the land. The generated planets below (`--planet-seed`) use their own per-archetype layers; see `docs/planetary-catalog.md`.

## Building

Requires [rustup](https://rustup.rs). The repo pins Rust 1.99.0 via `rust-toolchain.toml`; rustup installs and selects it automatically.

```sh
cargo build --workspace
cargo test --workspace
cargo xtask check-deps      # layer / dependency-direction rules
cargo xtask check-canary    # conventional app must not reach planetary crates
cargo deny check            # licenses, bans, wrappers
```

Release builds are strongly recommended for anything you run: debug builds are several times slower. Allow a few GB of free disk for `target/`.

## Running

```sh
# Conventional scene
cargo run --release -p conventional-3d --example basic_scene

# Planet: free flight (WASD/arrows, E/Space up, Q/Ctrl down, Shift boost, right mouse to look, P pause, . single-step while paused)
cargo run --release -p planetary-app --example planetary_flight

# Real Earth from a baked pack (see "Baking the real Earth" below); --target picks a start, --sun places the sun
cargo run --release -p planetary-app --example planetary_flight -- --dataset target/earth/gebco-l6s --target 46.5,10 --sun subsolar:10,-5

# The sky at a chosen UTC instant, with time running an hour per second
cargo run --release -p planetary-app --example planetary_flight -- --dataset target/earth/gebco-l6s --utc 2026-06-21T05:00:00Z --time-scale 3600

# Generated planet from a seed, or a chosen archetype (rocky-airless, desert, ice)
cargo run --release -p planetary-app --example planetary_flight -- --planet-seed 7
cargo run --release -p planetary-app --example planetary_flight -- --archetype desert --planet-seed 3

# Scripted orbit-to-surface descent, with a per-frame CSV log
cargo run --release -p planetary-app --example planetary_flight -- --descent --perf-log flight.csv

# Record a flown path (Esc or close the window to save), then replay it deterministically
cargo run --release -p planetary-app --example planetary_flight -- --generator 3 --record-path flight.path
cargo run --release -p planetary-app --example planetary_flight -- --replay-path flight.path --perf-log replay.csv

# Headless descent benchmark with per-altitude-band frame-time statistics
cargo run --release -p planetary-app --example planetary_flight -- --bench-descent

# Free flight: roll Z/X, F toggles free-flight and planet-aligned; try the v3 relief generator
cargo run --release -p planetary-app --example planetary_flight -- --generator 3

# Debug overlay (F3) and atmosphere flag
cargo run --release -p planetary-app --example planetary_flight --features debug-overlay
cargo run --release -p planetary-app --example planetary_flight -- --no-atmosphere

# Image-diff regression tests (software adapter) and benchmarks
cargo test -p engine-render-wgpu --locked --test image_diff -- --nocapture
cargo bench --workspace --bench spatial --bench select --bench mesh --bench stream --bench ecs --locked -- --noplot --quick

# Choose the topology, present mode and haze (Immediate is a diagnostic mode and can tear)
cargo run --release -p planetary-app --example planetary_flight -- --descent --fast --topology cube --present-mode immediate --no-haze
```

The full list of flags and the CSV columns is in [extensions/planetary/planetary-app/README.md](extensions/planetary/planetary-app/README.md).

### Baking the real Earth

The real-Earth planet reads a baked tile pyramid that is built locally and never committed. The bake tool downloads the source data from the original publishers (the downloads are large and resume if interrupted), so run each step deliberately. Heights first, then colour and water as optional layers beside the same pack; see [extensions/planetary/planetary-bake](extensions/planetary/planetary-bake) and [ADR-0021](docs/architecture/adr/0021-dataset-backed-planets.md) for the dataset catalogue, licences, expected sizes and times.

```sh
cargo run --release -p planetary-bake -- fetch --dataset gebco2026-ice --cache target/earth-cache   # dry run; add --download to fetch
cargo run --release -p planetary-bake -- bake --out target/earth/gebco-l5 --finest-level 5 --dataset gebco2026-ice --source <tile.tif> ...   # heights
cargo run --release -p planetary-bake -- bake-colour --pack target/earth/gebco-l5 --source <colour image>   # satellite colour
cargo run --release -p planetary-bake -- bake-water --pack target/earth/gebco-l5   # water class layer
cargo run --release -p planetary-bake -- verify target/earth/gebco-l5
```

A level-5 height pack (about 1.2 km) is about 750 MB; level 6 (about 0.6 km, sparse) is about 1.5 GB, and the colour layers add more.

## Earth simulation options

Fly the baked Earth with `--dataset <pack>`. The full flag table is in [docs/sdk-usage.md](docs/sdk-usage.md); the ones you will use most:

```sh
# A good starting point: Earth from orbit, post chain, atmosphere, clouds and auto exposure on
cargo run --release -p planetary-app --features debug-overlay --example planetary_flight -- --dataset target/earth/gebco-l6s

# Start over a place and time (UTC), with time running faster (3600 = one hour per second)
... -- --dataset target/earth/gebco-l6s --target 46.5,10 --utc 2026-06-21T05:00:00Z --time-scale 3600
```

| Area | Options |
|------|---------|
| Place and sun | `--target <lat,lon>` start; `--sun <auto\|utc\|follow\|fixed:x,y,z\|subsolar:lat,lon\|cycle[:minutes]>`, or `--utc` / `--time-scale` for the real sun and moon (default for a dataset planet) |
| Surface | `--relief <scale>` (generator 3 only), `--bathymetry-scale <0.1-10>` sea-floor relief, `--no-orbit-detail`, `--workers <n>` |
| Atmosphere and light | `--no-post`, `--no-atmosphere`, `--no-haze`, `--no-clouds`, `--cloud-quality <low\|medium\|high>`, `--cloud-map <file.pgm>`, `--exposure <ev>`, `--no-auto-exposure`, `--sun-glare`, `--sun-size`, `--sun-streaks` |
| Flight | free flight by default; `--record-path` / `--replay-path <file>` record and replay a path, `--descent` scripted descent |
| Performance | `--present-mode`, `--gpu-cull` (experimental), `--lookahead <s>` |

### Ray-traced shadows (experimental)

Needs a build with `--features raytracing`, a GPU with ray query support and `ARC_RT=1` in the environment. Otherwise `--rt` is ignored with a warning.

```sh
$env:ARC_RT="1"    # PowerShell; use `export ARC_RT=1` in a POSIX shell
cargo run --release -p planetary-app --features raytracing,debug-overlay --example planetary_flight -- --dataset target/earth/gebco-l6s --rt shadows,denoise,shadow_half
```

`--rt` takes a comma list: `shadows`, `ao`, `reflections` or `all`, plus modifiers. `denoise` filters the noisy rays over time. `--rt-casters` keeps frustum culling on and is the recommended CPU saving. Three opt-in options make shadows cheaper (measured on the review poses at 1080p; the look with none of them set is unchanged):

| Token | Effect | Measured saving |
|-------|--------|-----------------|
| `shadow_half` | trace at half resolution, depth- and normal-aware upsample | about 64 % of the trace |
| `shadow_rays=<1..16>` | sun rays per pixel (default 4) | `=2` about 48 %, `=1` about 71 % |
| `shadow_km=<km>` | no shadow rays beyond this distance | about 27 % at 100 km |

### Settings menu and settings file

Build with `--features debug-overlay` and press **F1** in flight for a game-style settings window: switch the post chain, atmosphere, haze, clouds, exposure, sun, orbit detail, lookahead and the ray tracing options live, with greyed rows saying why they are unavailable (`needs post`, `needs ARC_RT=1`, `restart needed`). F3 shows the diagnostics overlay. The menu saves what you changed to `planetary_flight.ron` (git-ignored) when it closes, and the next run reads it, so you do not need long command lines. Precedence is defaults, then the file, then the command line. Scripted and benchmark runs (`--headless`, `--bench-*`, `--replay-path`) ignore the file. Details and the full precedence table: [docs/sdk-usage.md](docs/sdk-usage.md#settings-menu-f1-and-settings-file).

## Documentation

- [Architecture overview](docs/architecture-overview.md): layers, crates, extension model, decision index
- [SDK usage guide](docs/sdk-usage.md): building and running the examples, the `App` API, present mode, the F3 overlay, tests and benchmarks
- [Assumptions](docs/assumptions.md) and [limitations](docs/limitations.md)
- [Architecture Decision Records](docs/architecture/adr/README.md)

## Architecture

- [Dependency direction](docs/architecture/dependency-direction.md)
- [Architecture Decision Records](docs/architecture/adr/README.md), including hex topology (ADR-0011), terrain LOD selection (ADR-0012), index-range draws (ADR-0013), vertex-morph geomorphing (ADR-0014), scale, contrast and haze (ADR-0015), present mode and window readout (ADR-0016), generator v3 relief (ADR-0020), dataset-backed planets (ADR-0021), the HDR post chain and physical atmosphere (ADR-0022), deferred surface lighting and ocean shading (ADR-0023), the cloud shell (ADR-0024) cloud weather, the half-resolution pass and auto exposure (ADR-0025), the shoreline field and cloud depth texel (ADR-0026) and the real-time sun and moon ephemeris (ADR-0027)

The workspace is split into coarse crates (`crates/engine-*`) and extensions. The engine core never depends on an extension, and `wgpu` and `winit` are confined to their own crates, both checked by `cargo xtask check-deps` and `cargo deny`.

## Project planning

Requirements, roadmap and phase plans live in [.planning/](.planning/). Research notes, including the real-Earth data survey and the advanced engine capability roadmap, are in [.planning/research/](.planning/research/).

## Data credits

Real-Earth packs are built from GEBCO 2026 (credit: GEBCO Compilation Group (2026) GEBCO 2026 Grid) and NASA Earth Observatory Blue Marble imagery (data courtesy Reto Stockli, NASA/GSFC). No dataset is distributed in this repository.

## License

Dual-licensed under MIT OR Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
