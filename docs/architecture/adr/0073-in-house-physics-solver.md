# ADR-0073: In-house deterministic rigid-body solver in a physics extension

- Status: accepted (Phase 58, 2026-12-12)
- Date: 2026-12-12
- Requirement/Phase: PHY-01..04 / v1.11 Phase 58
- Related: ADR-0030 (timeline and fixed step), ADR-0006 (spatial backends), backlog 999.13 and 999.24

## Context

The chosen build order is renderer, then physics (animation emerges from it), then scripting and material simulation. The first test game is a pool game: a cue, 16 balls, a table with cushions and pockets, several materials, physics-driven motion. CLAUDE.md forbids a physics engine in the core and any assumption of one (HLD 5.1), so physics lives in an extension family `extensions/physics`. The open question is whether to write a small solver or wrap rapier.

## Options

1. Wrap rapier (rapier3d). Mature, complete (CCD, joints, sleeping). But: floating-point determinism is only guaranteed with its `enhanced-determinism` feature, which disables SIMD and parallelism, and only on one platform and compiler; its contact model is a general one, so billiard behaviour (sliding versus rolling friction, spin, throw, cushion height contact, per-pair restitution that depends on impact speed) needs custom hooks that fight the engine; it adds a large dependency tree (parry, nalgebra) against the "no heavy deps" and "CPU is truth" rules and a second math library next to glam; its API churns.
2. Write a small in-house solver: spheres, planes, boxes (plus static triangle-free convex tables built from boxes), fixed timestep, sequential impulses, material pairs. Costs more work now, but the pool game needs exactly the model the in-house code can express directly, determinism is under our control (f64, fixed iteration order, no threads in the step, no libm-dependent transcendental calls in the step), and it adds no dependency.

## Decision

Option 2. A new family `extensions/physics` with crates `physics-core` (shapes, bodies, broadphase, narrow phase, solver, materials, no rendering) and later `physics-demo` (apps). `physics-core` depends on `engine-math` (glam f64) and `engine-core` (the fixed-step `Timeline`, ADR-0030), `serde` and `thiserror` only. Nothing in the core depends on it; `cargo xtask check-deps` enforces this.

- Scalars are f64; state is advanced by a fixed step supplied by the caller (never a wall clock); a body list is processed in insertion order; the broadphase output is sorted by body-id pair before solving. The step is single threaded in v1.11 and byte-identical for the same input sequence, tested as a hash of the state after N steps.
- Banned in the step (as for CPU twins): `powi`, `log2`, `sin`, `cos`, `exp` from libm where results can differ across platforms; only `+ - * /` and `sqrt` (correctly rounded). Rotation uses quaternion integration with a normalisation by `sqrt`.
- Contact model: sequential impulses with warm starting, Coulomb friction (static and kinetic), restitution per material pair (a table `MaterialPair`, with a speed-dependent restitution curve), rolling resistance and spin (torsional) friction for spheres. Continuous collision for sphere versus static geometry and sphere versus sphere (sub-stepping by time of impact) so fast cue strikes do not tunnel.
- The collision query trait of backlog 999.24 is delivered as a first slice: ray cast and overlap over `physics-core` shapes; it is not a general backend trait.
- Rendering of the physics scene is not a dependency of `physics-core`; a `DebugDraw` list of lines and spheres is the only output. Where the demo gets its renderer is decided in Phase 62 (see Consequences).

## Consequences

- More code than wrapping rapier, no joints, no convex hulls beyond boxes, no soft bodies or fluids: stated out of scope. If a later game needs general convex or mesh collision, a backend trait (999.24) lets rapier be added as an optional second backend without touching callers; the in-house solver stays the reference for the pool game.
- Extension families may not depend on each other (xtask rule R4), and the lab renderer is in `conventional-3d`. The pool demo therefore cannot use the lab renderer directly. ADR-0074 decides the route: `physics-demo` renders the `DebugDraw` data with a small CPU ray tracer; a live window is Phase 62's question.
- Determinism holds on one binary and platform class; cross-platform bit equality is a goal checked by a golden hash, not a promise, until a CI run on Linux confirms it.

## Evidence (Phase 58)

- `physics-core` builds with `engine-math`, `engine-core`, `serde` and `thiserror` only (pinned by `tests/deps_only.rs`, which also bans clocks, hash maps, threads and libm transcendentals in `src/`); `cargo xtask check-deps` passes and nothing depends on it.
- Determinism: the state hash after 1,000 steps of a mixed scene is a pinned constant (`golden_hash_after_1000_steps`), valid on any target because the step uses only IEEE `+ - * /` and `sqrt`. `glam` is used for `DVec3` and `DQuat` arithmetic, which is scalar for `f64`; if a future glam SIMD path changed rounding, this test would catch it.
- Integration: semi-implicit Euler. Free fall equals the discrete closed form to 1e-9 and the continuous one within `g t dt / 2`; a quaternion spin about a principal axis is within `(w dt)^3 / 12` per step.
- Known limit: the gyroscopic term of a tumbling box is explicit, so angular momentum drifts for long tumbles (within 2 percent over one second in the test). The pool game spins spheres, whose term is zero.
