# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-12
**Milestone:** v1.11 Physics foundations
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: physics lives only in the new `extensions/physics` family (ADR-0073); no engine core crate depends on it and `cargo xtask check-deps` must pass; no planetary code; extension families do not depend on each other; the step is deterministic (f64, fixed order, no wall clock, no threads, only `+ - * /` and `sqrt` in the step); no new third-party dependency in `physics-core` beyond `serde` and `thiserror`; every new flag or env var is named in `docs/sdk-usage.md`; visual results are rendered to PNG and inspected before they are called done; no ECS, scripting, editor. Archive of v1.10: `milestones/v1.10-REQUIREMENTS.md`.

Reference application: a pool (billiards) table, 15 object balls and a cue ball, cushions, six pockets, a cue strike, cloth, wood and phenolic-resin materials.

## v1.11 Requirements

### PHY: Extension crate, stepping and shapes (Phase 58)
- [x] **PHY-01**: `extensions/physics/physics-core` exists, depends only on `engine-math`, `engine-core`, `serde` and `thiserror`, and passes `cargo xtask check-deps`; ADR-0073 is accepted
- [x] **PHY-02**: A `World` of rigid bodies (static, dynamic) with ids, mass properties and shapes (sphere, plane, box) is advanced by a fixed step fed from the engine `Timeline` accumulator with a step cap; the same input sequence gives a bit-identical state hash
- [x] **PHY-03**: Semi-implicit integration of linear and angular motion with gravity, damping and a quaternion normalised by `sqrt`; free-fall and spin-of-a-free-body tests match closed forms within a stated bound
- [x] **PHY-04**: A `DebugDraw` output (lines, spheres, boxes, contact points) and a headless PNG of a ball dropping through a sequence of frames, inspected by the executor

### COL: Collision detection and queries (Phase 59)
- [x] **COL-01**: Broadphase (sorted sweep-and-prune or a uniform grid, chosen by a bench against the 16-ball case and a 1,000-body case) with pair output sorted by id, independent of insertion hash order
- [x] **COL-02**: Narrow phase for sphere-sphere, sphere-plane, sphere-box, box-plane and box-box (separating axis) with contact points, normals and penetration depth; property tests that normals are unit, symmetric under swap and depth is zero at touching
- [x] **COL-03**: Ray cast and overlap queries over world shapes, a first slice of backlog 999.24; ray versus sphere, plane and box with proptest against brute force
- [x] **COL-04**: Time-of-impact for sphere versus sphere and sphere versus static shapes so fast bodies do not tunnel; a test fires a ball at 50 m/s at a thin cushion box

### SOL: Solver, friction and materials (Phase 60)
- [x] **SOL-01**: Sequential-impulse solver with warm starting, fixed iteration count, stable stacking of boxes and resting spheres, and sleeping with a wake-on-contact rule
- [x] **SOL-02**: Coulomb friction (static and kinetic), per-material-pair friction and restitution in a `MaterialTable` (ron-loadable), including a speed-dependent restitution curve; an energy test that no step adds energy in an elastic-free setting
- [x] **SOL-03**: Determinism gate: a scene of 200 bodies for 2,000 steps gives the same state hash on repeated runs and in a recorded golden; shuffling body insertion order of equivalent scenes is detected, documented and either made equal or stated
- [x] **SOL-04**: Visual scene: balls of different materials bouncing on a table of boxes, rendered headlessly to a PNG sequence and a contact sheet and viewed live behind `--live` (live window moved to Phase 62 and shipped there, ADR-0076, ADR-0078), flags documented

### BAL: Ball dynamics (Phase 61)
- [x] **BAL-01**: Sphere contact with a surface models sliding then rolling: kinetic friction while the contact point slips, transition to pure rolling when slip reaches zero, then rolling resistance; closed-form checks of the transition time and speed (5/7 v for a ball struck at its centre)
- [x] **BAL-02**: Spin: side spin, top spin and back spin (draw and follow) from an off-centre strike, spin decay on cloth (torsional friction), and throw and swerve emerging from friction, checked against a draw-shot test where the cue ball reverses after impact
- [x] **BAL-03**: Ball-ball collisions with per-pair restitution, friction between balls (throw) and an equal-mass head-on stop (the stun shot); Newton's cradle row of balls transfers momentum within a stated bound
- [x] **BAL-04**: Cushion contact at cushion height (the contact normal is tilted by the cushion nose height versus the ball centre), with restitution that depends on speed, and rail-first and corner cases checked by test

### POL: Pool table demonstration (Phase 62)
- [x] **POL-01**: A table description (ron): playing surface, six cushion segments with angled pocket jaws, six pockets as capture volumes (a ball is pocketed when its centre is inside and below the bed), standard ball set and rack triangle
- [x] **POL-02**: A cue strike as a body-free impulse (point on the ball, direction, speed) with a scripted shot list; no scripting language
- [x] **POL-03**: Different materials visible: cloth, cushion rubber, wood rails, phenolic-resin balls with distinct friction and restitution, and shaded in the render path chosen in ADR-0074
- [x] **POL-04**: A headless PNG sequence and contact sheet of a break and a pocketed ball, inspected by the executor; a live window that plays the same scene; the demo and its flags are in `docs/sdk-usage.md`

### GAT: Determinism, regression and milestone gate (Phase 63)
- [x] **GAT-01**: Replay: a recorded shot list and seed reproduce the full ball-state trace bit for bit; a golden trace file with a negative control (one changed parameter must fail)
- [x] **GAT-02**: A visual regression gate for the pool scene like ADR-0072: golden PNG per scene and nine or more negative controls
- [x] **GAT-03**: Performance: a measured step time for 16 balls and for 1,000 bodies in a `*_bench.rs` file, recorded not asserted; steps stay allocation-stable after warm-up
- [x] **GAT-04**: `docs/limitations.md`, `docs/assumptions.md` and ADRs updated; full `check-deps`, fmt, clippy and tests pass; the milestone is audited and closed

## Future Requirements (not in v1.11)
- General convex hulls and triangle meshes, joints and constraints, vehicles, character controllers (FPS, racing), ragdolls (needs a physics-driven animation milestone)
- Optional rapier backend behind the collision trait (999.24), multithreaded and SIMD step, cross-platform bit-equality CI
- Scripting, material simulation (soft or fluid), audio from contacts, network replication

## Out of Scope
| Feature | Reason |
|---------|--------|
| Scripting language | later milestone in the chosen order; shots are a data list |
| Soft bodies, cloth, fluids, fracture | material-simulation milestone, not needed for rigid pool |
| Skeletal or keyframed animation | animation emerges from physics; skeletal is a later milestone |
| Joints, ragdolls, vehicles, characters | not needed by the first test game |
| Wrapping rapier | decided against in ADR-0073; revisit via the collision trait |
| Multithreaded or SIMD step | determinism first; measure before parallelising |
| Physics in the engine core or ECS | CLAUDE.md core rule; no ECS in this milestone |
| Sound, rules of a pool game (turns, fouls, scoring) | game logic, not engine |

## Traceability
| Requirement | Phase | Status |
|-------------|-------|--------|
| PHY-01..04 | 58 | Complete |
| COL-01..04 | 59 | Complete |
| SOL-01..04 | 60 (live window: 62) | Complete |
| BAL-01..04 | 61 | Complete |
| POL-01..04 | 62 | Complete |
| GAT-01..04 | 63 | Complete |

**Coverage:** 24 requirements, 24 mapped, 0 unmapped.
