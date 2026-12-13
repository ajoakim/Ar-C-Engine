# Phase 58: Physics extension, stepping and shapes - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; ROADMAP Phase 58, REQUIREMENTS PHY-01..04, ADR-0073, ADR-0030 (timeline).

<domain>
## Phase Boundary
New family `extensions/physics` with `physics-core` (world, bodies, shapes, integration, debug draw data) and `physics-demo` (headless PNG), layer table and docs, ADR-0073 accepted, ADR-0074.
</domain>

<decisions>
- `physics-core` depends on `engine-math`, `engine-core`, `serde`, `thiserror` only; `glam` gains its `serde` feature at the workspace level so `DVec3` and `DQuat` serialise (needed for replay in Phase 63).
- The world takes its steps from `FrameTime::fixed_ticks`; the step cap is the Timeline's `max_fixed_per_frame`. `World::timeline_config` keeps the two step lengths equal.
- Planes are static half-spaces whose normal is body `+Y`; a plane is its own `DebugPlane`.
- Plain property tests use no new dependency (proptest is not a workspace dependency); seeded splitmix loops are used in Phase 59.
- Render path: ADR-0074 (CPU ray tracer over `DebugDraw` in `physics-demo`).
</decisions>

<deferred>
Collision, solver, sleeping, a live window, implicit gyroscopic integration.
</deferred>
