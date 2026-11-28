---
quick_id: 261127-upl
description: Add --record-path / --replay-path (and --dump-frames) to planetary_flight
---

# Goal
Let the user fly windowed with `--record-path flight.path`, then replay that exact path deterministically
(`--replay-path flight.path`) on the real GPU for timing and with offscreen frame dumps for visual review.

# Requirements
1. `--record-path <file>`: while flying windowed (free flight or scripted --descent/--ascent), append one sample per
   frame (sim time s, camera position f64 x3, orientation f64 quat x4, plus the generator/relief/topology header) and
   write the file on exit (also on window close). Plain text/CSV or RON; versioned header line; no new dependencies.
2. `--replay-path <file>`: drives the camera from the recorded poses at the recorded sim times with a fixed time step
   (deterministic regardless of real frame time). Works windowed, and with the existing headless/bench-stream style
   (workers paced like bench-stream with --frame-ms). Combines with --perf-log, --generator, --relief, --topology.
   Header values are defaults; explicit flags override with a printed warning on mismatch.
3. `--dump-frames <dir>` (with --replay-path, optional `--dump-every <n>` default 30): save PNGs of the rendered
   frame at intervals using the offscreen/software-adapter pattern from planetary-app/tests/atmosphere_ring.rs.
   If wiring this into the windowed path is heavy, implement it for a headless offscreen replay mode
   (`--replay-path ... --offscreen`) and say so clearly.
4. Camera pose must be applied through existing planetary-app APIs (FreeFlight / PlanetaryCamera pose holder). Do not
   change terrain.rs, LOD code, or generator behaviour. Do not change the default behaviour of any existing flag.
5. Unit tests: record/replay round trip (write then read gives identical samples), deterministic replay (two replays
   produce identical camera sequence), malformed/versioned file rejected with a clear error.
6. Docs: add `--record-path`, `--replay-path`, `--dump-frames`, `--dump-every` (and any extra flag) as literals in
   docs/sdk-usage.md (docs_policy requires them), the example's module docs, USAGE string, and README.md controls/flags.
7. Gates: cargo fmt --check, cargo clippy -p planetary-app --all-targets --locked -- -D warnings,
   cargo test -p planetary-app --locked, cargo test -p xtask --locked (docs_policy). All must pass.
8. Commit locally (atomic, conventional message). Do NOT push. Leave untracked HLD.md, flight.csv, .planning/config.json.
   Write SUMMARY.md in this directory including the exact record and replay commands.
