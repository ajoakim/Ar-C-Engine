# Phase 59: Collision detection and queries - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; ROADMAP Phase 59, REQUIREMENTS COL-01..04, ADR-0073, ADR-0074, backlog 999.24.

<domain>
## Phase Boundary
`physics-core` broadphase, narrow phase, ray cast and overlap queries, time of impact; `World::contacts`, `raycast`, `overlap`, `sweep_sphere`; contact points in `DebugDraw`; a collision-queries picture in `physics-demo`; ADR-0075.
</domain>

<decisions>
- Sweep-and-prune only; the bench (16 and 1,000 bodies) is recorded in ADR-0075; a grid was not built because planes are unbounded.
- Property tests use a seeded splitmix generator in `tests/common` because proptest is not a workspace dependency (no new dependency, `Cargo.lock` unchanged by this phase).
- Time of impact by conservative advancement over a generic point-to-shape distance (one code path for plane, sphere and box targets); sphere translation only.
- Shapes are solid for queries; a ray starting inside hits at `t = 0`.
</decisions>

<deferred>
Swept boxes, solver-side sub-stepping by time of impact (Phase 60), rays through the broadphase, manifold reduction.
</deferred>
