# Quick 261127-upl: record / replay flight paths in planetary_flight

## What was built
- `planetary-app/src/flight_path.rs`: versioned plain-text path format (`arc-flight-path v1`, header
  generator/relief/topology/sun, then `t,x,y,z,qx,qy,qz,qw` rows, shortest round-trip floats, no new
  dependencies), strict parser (version, missing/unknown keys, non-finite numbers, non-unit quaternions,
  non-increasing times), `pose_at` (lerp position, slerp orientation), `Replay` (path plus fixed step).
- `AppSettings::record_path` / `AppSettings::replay`. The app records the camera pose each `update` and writes
  the file on exit (Esc, window close, `--frames`, `shutdown`). Replay overrides the camera through the
  existing `camera.set_pose` / `free.set_pose` (priority: pose override, replay, script, free flight), steps a
  fixed sim step per frame regardless of real dt, restores the recorded sun (follow or fixed), and exits after
  the last sample.
- Example flags: `--record-path`, `--replay-path`, `--replay-step <s>` (default 1/30), `--dump-frames`,
  `--dump-every` (default 30). Header values are defaults for `--generator`, `--relief`, `--topology`;
  explicit flags override with a printed warning. `--replay-path` works windowed, headless, and with
  `--bench-stream` (paced by `--frame-ms`, frame count defaults to the path length), and combines with
  `--perf-log` / `--out`.
- Tests: `flight_path` unit tests (round trip identical, deterministic replay, interpolation, malformed and
  wrong-version files rejected), `tests/flight_path_app.rs` (record a scripted descent, replay twice: identical
  and equal to the flown sequence), ignored `tests/replay_dump.rs`.
- Docs: docs/sdk-usage.md, example module docs and USAGE, README.md, planetary-app README.
- terrain.rs, LOD and generators untouched.

## Not supported
- `--dump-frames` is NOT done inside the example: the SDK-only guard (`tests/sdk_only.rs`) forbids the example
  from touching the GPU backend. The example prints the exact command; rendering lives in the ignored test
  `replay_dump` (offscreen, real adapter via `WgpuBackend::new_offscreen`, workers settled every frame, so the
  PNGs show fully streamed terrain; not a timing run). Size via `ARC_DUMP_SIZE=WxH` (default 960x540).
- A windowed replay advances one step per rendered frame, so playback speed is step x fps (deterministic camera
  sequence, not real-time speed). Use `--replay-step` to adjust.
- `--record-path` with `--replay-path` is rejected. Input events during replay do not move the camera.
- Header mismatch for cells/atmosphere/haze flags is not recorded (only generator, relief, topology, sun).
- STATE.md has no Quick Tasks table, so no row was added.

## Commands
Record (fly, then Esc or close the window; also works with `--descent` / `--ascent`):

    cargo run --release -p planetary-app --example planetary_flight -- --generator 3 --record-path flight.path

Replay (windowed, deterministic, with timing log):

    cargo run --release -p planetary-app --example planetary_flight -- --replay-path flight.path --perf-log replay.csv

Replay paced like a window, headless (workers get 33 ms per frame):

    cargo run --release -p planetary-app --example planetary_flight -- --replay-path flight.path --bench-stream --frame-ms 33 --out replay_stream.csv

Frame dumps for visual review (every 30th frame plus the last):

    ARC_REPLAY_PATH=flight.path ARC_DUMP_DIR=frames ARC_DUMP_EVERY=30 cargo test --release -p planetary-app --locked --test replay_dump -- --ignored --nocapture

## Gates
cargo fmt --check, cargo clippy -p planetary-app --all-targets --locked -- -D warnings, cargo test -p planetary-app
--locked, cargo test -p xtask --locked: see final report. Manual check: recorded a 90-frame headless descent,
replayed with `--bench-stream` and rendered 3 PNGs on the Intel Arc B580 (planet limb and terrain visible).

## Deviations
None beyond the dump placement above (allowed by the plan).
