# planetary-app

Planetary reference app: an orbit-to-surface flight over streamed terrain, built only on the public engine SDK. The planet is the hexagonal icosahedral hierarchy by default (`--topology hex`, ADR-0011); the cube-sphere stays as the reference and fallback (`--topology cube`). It lives in the planetary extension; engine crates never depend on it.

## Running

Use `--release` for flights. Debug builds are several times slower (mesh generation and selection are CPU work).

```
cargo run --release -p planetary-app --example planetary_flight -- --descent --perf-log flight.csv
```

A release build reuses `target/release` and needs about 3 GB of free disk. Keep the drive with `target/` from filling up.

## Controls

| Keys | Action |
| --- | --- |
| W/S, Up/Down | forward / back |
| A/D, Left/Right | strafe left / right (camera right) |
| E/Space, Q/Ctrl | up / down (camera up in free-flight, planet up when planet-aligned) |
| Z/X roll | roll left / right about the view axis (free-flight) |
| F toggles | free-flight / planet-aligned |
| Shift | boost |
| Right mouse + move | look |
| P | pause / resume the simulation clock (flight, sky and clouds stop; streaming continues) |
| . (period) | while paused, advance exactly one frame step |
| Esc | quit |

### Lighting

On a dataset (real Earth) planet the sun and the moon are the real ones (`--sun utc`, the default): they
stand where they do in the sky at the current UTC time, advance with simulation time (`--time-scale`),
and `--utc <ISO-8601>` picks another instant (ADR-0027). The moon is drawn at its true direction, size
and phase, the stars turn with sidereal time and the night side gets a faint moonlight. The window title
shows the UTC time, the sun elevation at the camera and the moon phase. `--sun cycle[:minutes]` is a
simple day/night cycle, `--sun subsolar:lat,lon` a fixed sun. `--sun follow` is the headlight sun: the
light direction is recomputed every frame so the sun stands at the fixed 35 degree elevation over the
camera (no night side); it is continuous everywhere, and inside 20 degrees of a pole it rises smoothly
to the zenith (a fixed elevation with a continuous direction is impossible on a whole sphere). A
procedural planet without the HDR chain keeps `follow` as its default. Scripted `--descent` / `--ascent` flights and test pose overrides keep the
fixed sun so runs stay deterministic. The startup line prints the generator version, topology
and the sun elevation at the camera.

### Relief exaggeration (generator v3)

`--generator 3 --relief <scale>` multiplies the ridge, hills and mountains amplitudes of generator
v3 by `<scale>` (default 1.0, the calibrated Earth-like relief; base and detail are not scaled).
Values that are not finite or outside 0.1..=8.0 are usage errors; generators 1 and 2 ignore it. Generator 3 is the default; `--generator 2` selects v2.
In code: `AppSettings::set_relief_scale` (`TerrainParams::relief_scale`). The startup line prints
`relief scale`. At 1.0 the output is bit-identical to the v3 before the setting existed.
Supported range for the 8 ms descent gate: measured at 1, 2, 3 and 8 on hex and cube, the strict 8 ms p95 descent gate passes at all of them (worst band p95 3.3 to 4.2 ms), so the accepted range 0.1..=8.0 is supported; 1 to 3 is the intended range (ADR-0020).

### Record and replay a flight

Record: `cargo run --release -p planetary-app --example planetary_flight -- --generator 3 --record-path flight.path`
(fly, then Esc or close the window). Replay with the same camera every run:
`cargo run --release -p planetary-app --example planetary_flight -- --replay-path flight.path --perf-log replay.csv`
or paced like a window with `--bench-stream --frame-ms 33`. `--replay-step <s>` sets the sim step per frame
(default 1/30). The path header supplies the default `--generator`, `--relief` and `--topology`; explicit flags
override with a printed warning. `--dump-frames <dir> [--dump-every <n>]` prints the command that renders the
replay offscreen to PNGs (`ARC_REPLAY_PATH=flight.path ARC_DUMP_DIR=frames cargo test --release -p planetary-app
--test replay_dump -- --ignored --nocapture`); it awaits workers every frame, so it is for visual review, not timing.

### Flight modes

- default = free-flight: full 6DOF with quaternion orientation. Pitch, yaw and roll are all about
  the camera axes; strafe and vertical thrust follow the camera right and up axes.
- F toggles to planet-aligned: the horizon is levelled (view direction kept), yaw is about planet
  up, vertical thrust follows planet up and pitch is clamped near the surface. F again returns to
  free-flight. The change is printed as `flight mode: <name>` and logged.
- The scripted `--descent` / `--ascent` flights stay planet-aligned and ignore these keys, so
  the descent behaviour is unchanged (CAM-05).
- The controller lives in `planetary-app` (`src/free_flight.rs`); no generic crate (engine-sdk,
  planetary-terrain camera, conventional-3d) was changed (CAM-06).

## Flags

| Flag | Meaning |
|---|---|
| `--topology <hex\|cube>` | Planet topology. `hex` is the default (16 cells per edge); `cube` is the reference / fallback (32 cells per edge). Other values are a usage error |
| `--debug-cells` | Colour every cell by level and id so hexes visibly give way to their parts (and the cube patches to their children) while descending |
| `--headless <frames>` | Run on the null backend (deterministic, workers awaited each frame) and print draw/mesh counts |
| `--descent` | Scripted orbit-to-surface descent (8 s simulated path) instead of the interactive camera |
| `--ascent` | Scripted surface-to-orbit ascent starting where the descent ends |
| `--frames <n>` | Exit by itself after n frames |
| `--perf-log <file.csv>` | Write one telemetry CSV row per frame |
| `--no-console` | Suppress the console telemetry summary |
| `--bench-descent` | Headless scripted descent at production defaults; prints a per-altitude-band table |
| `--budget-ms <ms>` | Per-band p95 budget for the bench (default 16.7) |
| `--strict` | Make a bench budget miss exit non-zero |
| `--bench-stream` | Windowed-realistic streaming harness (headless, free-running workers, simulated 1/30 s frames); prints lag at the camera, frames-to-detail and upload throughput |
| `--fast` | Fast free-flight descent (orbit to 10 m in 8/3 s); selects the script for `--bench-stream` and for `--descent` |
| `--settle` | `--bench-stream` control: workers awaited every frame (what the descent tests do) |
| `--no-adaptive` | Fixed per-frame streaming caps instead of the cost-adaptive ones (default adaptive for wall-clock runs) |
| `--frame-ms <ms>` | Real time spun per frame in `--bench-stream` so workers get a window-like slice (default 33) |
| `--present-mode <fifo\|mailbox\|immediate\|auto>` | Surface present mode (default `fifo`). An unsupported mode falls back to fifo with a warning; other values are a usage error. See ADR-0016 |
| `--frame-latency <1\|2\|3>` | Maximum frames in flight (default 2); other values are a usage error |
| `--no-haze` | Turn the altitude haze and sky colour off |
| `--no-atmosphere` | Keep the plain haze but drop the sun-tinted sky and the limb ring (ADR-0019) |
| `--no-post` | Turn the HDR post chain off (default on for windowed flights): the scene otherwise renders into an Rgba16Float target, space is black with a procedural star field, bloom is added and ACES filmic tone mapping applied (plan 15-01) |
| `--no-clouds` | Turn the cloud layer off (default on with the physical atmosphere, plan 15-04): a global cloud shell between 1 and 6.5 km plus a cirrus slab at 9.5 km, procedural weather (narrow equatorial band, dry subtropics, storm-track vortices and fronts, trade cumulus and stratocumulus decks) rendered at half resolution and casting shadows on the ground and sea |
| `--cloud-quality <low\|medium\|high>` | Cloud march quality (default medium; about 0.16, 0.3 and 0.54 ms added at 1080p on the measured GPU when the planet fills the frame, 1.6 ms for medium looking straight down from 400 km) |
| `--no-auto-exposure` | Turn the automatic exposure off (default on with the post chain, plan 15-05: the mean log luminance of the lit part of the frame is moved towards a key of 0.14 by 15 percent per frame, clamped to -1..+4 stops around `--exposure`, so a terminator or night view is not black and a bright disc not clipped) |
| `--no-orbit-detail` | Keep the configured terrain refinement threshold at every altitude (default on for `--dataset` planets, plan 15-05: the threshold falls smoothly to 0.35 of its value between 500 and 3000 km altitude so coasts and land colour from orbit are not whole hexagons; about 4 times more cells on the disc at 9000 km) |
| `--gpu-cull` | Cull the drawn cells (horizon and view frustum) in a compute pass on the GPU and draw them with indirect draws, instead of on the CPU (plan 16-02, ADR-0028; default off: it must win its benchmark first). Needs compute shaders and indirect execution on the adapter (Vulkan, DX12 and Metal; most GL adapters lack them); without them the CPU test runs unchanged and the flag has no effect. The GPU test is conservative (it keeps every cell the exact CPU test keeps; at most a few cells at the horizon edge are drawn that the CPU would have skipped) and never feeds back: selection, streaming and collision stay on the CPU. Measured result in `.planning/phases/16-gpu-offload/16-02-SUMMARY.md` |
| `--cloud-map <file.pgm>` | Use a real cloud cover map (8-bit binary PGM, equirectangular, 0 clear to 255 overcast, north at the top, longitude -180 to 180 left to right) instead of the procedural one |
| `--exposure <ev>` | Exposure of the post chain in stops (default -0.7, range -12 to 12) |
| `--sun-glare <scale>` | Strength of the veiling glare around the sun in the post chain (default 1, range 0 to 8; 0 disables the glare passes). The sun disc is drawn at its true radiance (tens of thousands of times a lit white surface) and saturates after exposure; pixels above 8 times the display white feed a six-level blur pyramid (a quarter of the screen size and below) whose level weights follow a power-law point-spread function (tail exponent 2.5, a little flatter than the 3 of Spencer et al. 1995, so the halo reads at screen sizes). The source strength is the logarithm of the exposed luminance (a perceptual saturation, not radiometric), so a low sunset sun blows out about as much as a noon sun and a sun emerging over the limb grows with the visible part of its disc. The result is added before the bloom, so a soft halo of a few degrees surrounds the sun. The passes are skipped when the sun is behind the camera or well outside the frame, and find no source at night (the Moon never reaches the threshold and gets no glare). Measured about 0.18 ms at 1080p on the measured GPU (budget 0.3 ms; the ignored GPU test asserts the best of six frames) |
| `--sun-size <scale>` | Multiplier of the sun disc's angular size (default 1, the true radius of 0.267 degrees, range 0.1 to 16). Values above 1 are an artistic choice: the disc keeps its radiance, so it only gets wider; the sun's light on surfaces and the penumbra are unchanged |
| `--sun-streaks` | Add faint lens diffraction streaks (a six-bladed aperture) and three ghosts along the line through the screen centre, scaled by the flux the glare pyramid holds at the sun (default off, needs the glare) |
| `--sun <auto\|utc\|follow\|fixed:x,y,z\|subsolar:lat,lon\|cycle[:minutes]>` | Sun placement. `auto` (default): a dataset (real Earth) planet gets the real-time sky, a procedural planet with the HDR chain a fixed sun at the subsolar point 10 N, 5 W, and a procedural planet without it the headlight sun. `utc`: the sun and the moon stand where they do at the current UTC time and move with simulation time (ADR-0027). `follow` is a headlight sun with no night side (continuous over the poles, rising to the zenith inside 20 degrees of a pole); `fixed:x,y,z` is the direction towards the sun in world axes; `subsolar:lat,lon` puts the sun overhead at that point (degrees), giving a day side, a terminator and a night side; `cycle[:minutes]` turns the planet once every that many real minutes (default 24) from the subsolar point 10 N, 5 W |
| `--utc <YYYY-MM-DDThh:mm:ssZ>` | Start instant (UTC, ISO-8601) of the real-time sky instead of the current time; selects `--sun utc` unless another sun is given. Recorded paths store the sun mode, the start instant and the time scale, so replays reproduce the same sun and moon |
| `--time-scale <x>` | Sky seconds per second of simulation time for `--sun utc` (default 1; 3600 is one hour per second, 0 pauses the sky); selects `--sun utc` unless another sun is given |
| `--always-reselect` | Run the LOD selection every frame. By default a selection is reused while the previous one was a fixed point of the hysteresis, hit no budget, no mesh was uploaded or destroyed since, and the eye and frustum moved less than the recorded margins (07.1-27); the result is identical either way (`tests/reselect_equality.rs`). The `reselect_skipped` CSV column and the per-scope `prep_*_ms` columns show the effect |
| `--lookahead <seconds>` | Velocity lookahead (default 3 s longest horizon, 0 = off; off for `--bench-descent` and `--headless`). The camera motion is smoothed (velocity, acceleration, turn rate); the terrain also selects for the pose `H` seconds ahead, `H` = 1.5 s at constant speed, up to 2x while accelerating and down to 0.5x while braking, capped at the flag. Cells only that pose needs are requested at the lowest priority with leftover capacity (at most 4 per frame, 24 outstanding), kept while predicted (8 frames of grace), raised to normal when the current view needs them and cancelled when the prediction drops them. Rendering is unchanged: only resident cells are drawn. `tests/lookahead.rs` |
| `--upload-kb <kib>` | Per-frame GPU upload byte cap (default 384 for flights, 0 = unlimited; unlimited for `--bench-descent` and `--headless`; the library default `TerrainConfig::upload_bytes_per_frame` is 0). Cells of the base levels are never held back. The first upload of a frame is always admitted; the rest wait in request order (current-view cells before predicted ones), so a burst of finished cells is spread over frames |
| `--out <file.csv>` | `--bench-stream` per-frame CSV (wanted/drawn level at the camera, caps, cost, uploads) |
| `--planet-seed <n>` | Start a generated planet from a seed; without `--archetype` the seed picks one of `rocky-airless`, `desert`, `ice`. Cannot be combined with `--dataset` or `--generator` |
| `--archetype <name>` | Force the archetype (`rocky-airless`, `desert`, `ice`); unknown names exit with an error listing the valid ones. Airless worlds switch atmosphere and clouds off, desert switches clouds off |
| `--dataset <dir>` | Load a baked dataset pack (`index.bin`, `tiles.pack`, and the optional colour layer added by `planetary-bake bake-colour`; see `planetary-bake`) instead of the procedural terrain (ADR-0021, plan 14-02). Heights come from the pack at the pyramid level of the mesh level (never of residency), water is flat at sea level with a depth tint, the same pack serves `--topology hex` and `cube`. Cannot be combined with `--generator`; `--relief` scales land only. Scripted descents default to ending over the Himalaya |
| `--dataset-detail <metres>` | Invented zero-mean fine detail below the native data resolution, hard-capped at that many metres, damped over water and flat ground (default 0 = off) |
| `--target <lat,lon>` | Degrees: where a scripted descent ends or an ascent starts (the path runs along the meridian of the point) |

Startup line and title. A windowed run prints one line at startup: `gpu: <adapter> | present: requested <mode>, active <mode>, supported [..], frame latency <n> | refresh: <x.xxx> Hz` (or `unknown`). The window title shows `alt 12.3 km | 1.2 km/s | hex L14` (altitude above the surface, speed, topology and the level of the drawn piece under the camera), refreshed every 15th frame. If the 31 ms frames appear, compare `frame_ms` with `prepare_ms + gpu_frame_ms` in the `--perf-log` CSV: a large gap means the frame waits for the present; try `--present-mode immediate` (may tear) or `mailbox` where supported.

Fly with `--release`. Example: `cargo run --release -p planetary-app --example planetary_flight -- --bench-stream --fast --out stream.csv`. Tests use the same harness through `planetary_app::stream_bench` (`tests/streaming_lag.rs`), paced with `PlanetaryApp::wait_for_workers` instead of a clock.

## Telemetry CSV columns

```
frame,sim_time_s,frame_ms,prepare_ms,gpu_frame_ms,altitude_m,nominal_altitude_m,center_distance_m,nodes_visited,leaves,wanted_leaves,drawn_leaves,held_meshes,pending,in_flight,awaiting_upload,started,completions,uploads,uploaded_bytes,evicted,cancelled,destroyed,upload_rejects,pending_requests,draw_items,culled_draws,tau_eff,forced_splits,trimmed_splits,culled_horizon,culled_frustum,node_budget_hit,leaf_budget_hit
```

## Reading the bench table

`--bench-descent` prints one row per altitude band: frames, avg / p95 / max frame ms, fps, stalls (frames over 100 ms), and maxima of nodes visited, wanted leaves, drawn leaves, held meshes and pending requests. The budget is p95 <= 16.7 ms in every band. The bench is headless and measures CPU time only (selection, streaming, draw building); GPU time is not included.
