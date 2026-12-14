# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-13
**Milestone:** v1.15 Debt paydown and in-scene text
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: no workarounds, every cause is found (a skipped test or a loosened tolerance is not a fix); CPU is truth with parity tests for every GPU path; GPU tests skip without an adapter unless `ARC_REQUIRE_ADAPTER=1` and CI enforces them where an adapter exists (lavapipe Linux, WARP Windows); `engine-render` stays GPU-type-free and `cargo xtask check-deps` passes; hashes that depend on libm are not pinned across platforms; `Instant` only in `telemetry.rs` and `*_bench.rs`; every new flag, env var and key is named in `docs/sdk-usage.md`; the game found in `local-research/` is never named; pictures are rendered and looked at before a feature is called done; nothing is pushed in this run (CI on v1.14 was still running). Archive of v1.14: `milestones/v1.14-REQUIREMENTS.md`.

## v1.15 Requirements

### PHX: Contact rebound and solver debt (Phase 77)
- [x] **PHX-01**: A ball set down 0.5 to 50 mm above a floor at the default 60 Hz step never rises above where it started, for restitution 0.3, 0.8 and 0.95 (root cause: the rebound used the closing speed after the substep's gravity); a drop from half a metre still rebounds; a test reproduces the old failure shape
- [x] **PHX-02**: Contacts without gravity along the normal (cushions, ball-ball) keep their bits; goldens that contain floor or tilted-nose bounces are regenerated with the pictures looked at and the cause written down (ADR-0094)
- [x] **PHX-03**: Torsion between two balls (`spin_friction` for a ball-ball pair) shares the spin about the line of centres, conserves its total and is skipped at 0; insertion-order independence is judged and recorded (not done, with the reason)

### FST: First contact and fouls (Phase 78)
- [x] **FST-01**: `physics-core` records the first dynamic body each body touched (observation only, off by default, not in the state hash), with a test that it changes neither state nor hash
- [x] **FST-02**: `PlaySession` exposes the cue ball's first hit; the shot report carries `first_hit`; `pool.rhai` calls a foul for no contact or a wrong first ball and gives ball in hand
- [x] **FST-03**: Tests for right ball, wrong group, the eight first and a miss; the golden traces of existing scenes are not changed by the record (ADR-0095)

### TXT: In-scene text (Phase 79)
- [ ] **TXT-01**: `engine-render` has a built-in 5x7 font, glyph layout, a CPU rasteriser and screen and world-anchored labels (no GPU types); the lab's label font is the same table
- [ ] **TXT-02**: A GPU text pass in `engine-render-wgpu` equals the CPU rasteriser byte for byte on the hardware and the software adapters (all 256 grey levels, clipping, shadows, a growing batch)
- [ ] **TXT-03**: `SceneState::labels` is exposed through `engine-sdk` and drawn every frame by the runtime
- [ ] **TXT-04**: The pool window shows the power as percent and m/s on the meter and labels the contact points of the prediction; pictures rendered and looked at
- [ ] **TXT-05**: docs, ADR-0096, tests in CI

### TIN: Console text entry (Phase 80)
- [ ] **TIN-01**: `engine-platform` turns winit text and IME events into `InputEvent::Text` and `Ime` events
- [ ] **TIN-02**: The debug console (HOT-02) can type a command that sets a `Var`, with injected-event tests
- [ ] **TIN-03**: docs name the keys and the command syntax; ADR-0097

### GPD: Stale software-adapter debt (Phase 81)
- [ ] **GPD-01**: Every stale "WARP crashes" comment and skip in `desert_golden`, `frame_baseline_planet`, `gpu_cull`, `post_gpu` and `gpu_colour_*` is audited by running the test on the software adapter; passing tests are enforced with `ARC_REQUIRE_ADAPTER`, failing ones are root-caused
- [ ] **GPD-02**: The `terrain_relief` access violation in `d3d10warp.dll` is shrunk to a repro and its cause found (a fix, or an upstream-ready repro with the fix path) with no skip

### GAT: Milestone gate (Phase 82)
- [ ] **GAT-10**: README, `docs/limitations.md`, `docs/sdk-usage.md`, wiki pages and the ADR index updated; the gates pass
- [ ] **GAT-11**: Milestone audit, archive, MILESTONES and RETROSPECTIVE entries, annotated tag `v1.15` (nothing pushed)
