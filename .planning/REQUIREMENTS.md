# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-13
**Milestone:** v1.13 Pool game: force and prediction
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: everything stays in `extensions/physics` (physics-core gets one observation hook, the contact log; physics-demo gets the rest); no new dependency; extension families do not depend on each other and `cargo xtask check-deps` must pass; CPU is truth (the prediction runs the real solver on a clone, there is no second model); `engine-render` stays GPU-type-free; visual results are rendered to PNG and inspected before they are called done; no `Instant` outside `telemetry.rs` and `*_bench.rs`; every new flag, key and env var is named in `docs/sdk-usage.md`; the game found in `local-research/` is never named. Archive of v1.12: `milestones/v1.12-REQUIREMENTS.md`.

Reference application: `pool_demo --aim`.

## v1.13 Requirements

### FRC: Force control (Phase 68)
- [x] **FRC-01**: The power can be set coarsely (Up and Down held, the wheel) and finely (Shift with either), the title shows the power as a percent and the cue-ball speed in m/s, and a unit test pins the speed-power inverse and the rates
- [x] **FRC-02**: Holding the left button and pulling the cursor back along the cue line sets the power (full power at 0.6 m of pull on the cloth), releasing shoots, a click without a pull still shoots, the right button or letting the pull back under 1 cm cancels; the aim does not move during a pull; unit tests and a window test with events
- [x] **FRC-03**: A power meter (track, quarter ticks, green, amber and red fill) is drawn on the near rail in the scene and follows the power; pictures at three powers were rendered and inspected

### PRD: Shot prediction (Phase 69)
- [x] **PRD-01**: `physics-core` can log, per substep, the contacts the solver used (`World::set_contact_log`), off by default, without changing the state hash; a test shows it sees a collision that is over inside one step
- [x] **PRD-02**: `Predictor` clones the game, strikes the same `Shot` through `PoolGame::strike`, steps the clone with `PoolGame::step` and records the paths of the struck ball and the balls it touches: path to the first contact, then the struck ball and each ball it touched to their next contact, then stop; contacts with a ball or a cushion; pockets and rest end a path; tests for a straight hit, a cut, a bank and a pocket
- [x] **PRD-03**: With spin and squirt the predicted positions equal the played shot's positions bit for bit, step by step through both interactions, and the interaction step is the step in which the real world's own contact log has the pair (test)
- [x] **PRD-04**: Work is done in slices of `SLICE_STEPS` steps with reused buffers; the cost per step and the worst slice are measured in `tests/pool_bench.rs` (recorded, not asserted); a changed shot, depth or game state restarts it

### PVW: Prediction in the window (Phase 70)
- [ ] **PVW-01**: `pool_demo --aim` draws the cue ball path to its first contact, a ghost ring at the touch, a marker at each contact point, and after the first contact the struck object ball's path and the cue ball's deflected path each to their next contact, in distinct colours, on the cloth, with simplified polylines
- [ ] **PVW-02**: `F` shows or hides the prediction, `X` switches the depth between 1 and 2, `--predict <0|1|2>` sets the starting depth (0 off, default 2); recomputed whenever aim, power, spin, elevation or the game changes, without a hitch
- [ ] **PVW-03**: Offscreen pictures of a straight hit, a cut, a bank and a shot with spin were rendered and inspected, the flaws found (line thickness, hidden lines, clutter, z-fighting) were fixed, and representative pictures are in `docs/images/physics/pool/`
- [ ] **PVW-04**: A window test checks that the prediction drawn for the aim in the window equals the shot then played

### GAT: Gates (Phase 70)
- [ ] **GAT-06**: Docs name every new flag and key, ADR-0084 to ADR-0086 are accepted, goldens and traces are unchanged, and the milestone audit, archive, tag and retrospective are written
