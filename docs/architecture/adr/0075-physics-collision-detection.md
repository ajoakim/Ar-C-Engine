# ADR-0075: Physics collision detection, queries and time of impact

- Status: accepted
- Date: 2026-12-12
- Requirement/Phase: COL-01..04 / v1.11 Phase 59
- Related: ADR-0073 (in-house solver), ADR-0074 (demo render path), backlog 999.24

## Context

The solver of Phase 60 needs overlapping pairs, contact manifolds, ray and overlap queries and a way to stop fast balls (a 50 m/s cue ball moves 0.83 m per 1/60 s step; a cushion is 2 cm thick).

## Decision

- Broadphase: sorted sweep-and-prune on x (`broadphase_pairs`). Bounds are inclusive (touching counts), a plane is unbounded, static-static pairs are dropped, output is sorted `(low id, high id)` and so independent of anything but ids and positions. `brute_force_pairs` is the reference. Bench (`tests/broadphase_bench.rs`, release, Windows x86-64): 16 spheres in a 2 m cube 1.4 us against 0.6 us brute force; 1,000 spheres in a 30 m cube 223 us against 2,649 us (12x). Both are far below a frame at 16 bodies, so sweep-and-prune wins where it matters. A uniform grid was not built: planes have unbounded extent and the table scale favours the simpler structure.
- Narrow phase (`collide`): sphere-sphere, sphere-plane, sphere-box, box-plane and box-box, with `Manifold { normal (unit, A toward B), points (point, depth) }`. Touching shapes collide with depth 0. Box-plane returns every corner at or below the plane; box-box is a 15-axis separating-axis test whose face case clips the incident face against the reference face (up to eight points) and whose edge case uses the closest points of the two edges; faces win unless an edge axis is 5 percent shallower. Swapping the arguments flips the normal. Plane-plane never collides. Only `+ - * /` and `sqrt` are used.
- Queries: `ray_shape` and `World::raycast` (nearest hit, ties to the lowest id) over solid shapes (a ray starting inside hits at `t = 0` with normal `-dir`), `World::overlap(shape, pose)` using the narrow phase, ids ascending. This is the first slice of 999.24 and not a backend trait.
- Time of impact (`toi_sphere`, `World::sweep_sphere`): conservative advancement of a translating sphere against any shape (with an optional translating target, so sphere-sphere with both moving works). Distance to a convex shape is convex in time, so each step `gap / closing speed` cannot overshoot the first touch at any speed; it stops within 1e-9 m, returns `None` when the sphere recedes or the path ends, and reports `t = 0` if already overlapping. Sub-stepping by this time of impact is Phase 60.

## Alternatives Considered

1. Uniform-grid broadphase: needs a cell size and special handling of planes; not faster at these counts.
2. Speculative contacts instead of time of impact: simpler in the solver, but ghost collisions at cushion corners (a known billiards artefact).
3. Ray versus an inflated box for sphere-box time of impact: over-reports at corners and edges.

## Consequences

- Rotation during a step is not swept (only sphere translation): box time of impact is out of scope.
- Planes are half-spaces; thin static boxes (cushions) are the intended barrier.
- The manifold of a resting box is only as stable as a depth tolerance allows; Phase 60 adds margins and warm starting.

## Evidence

`tests/collision.rs` (20,000 random pairs: unit normals, swap symmetry, pushing B along the normal by the depth separates; touching cases with depth 0), `tests/broadphase.rs`, `tests/queries.rs` (ray against marching brute force, 600 random rays), `tests/toi.rs` (closed forms, 3,000 random sweeps touch at the reported time and never earlier, a 50 m/s ball tunnels through a 2 cm cushion in the discrete step and the sweep catches it), and the reviewed `docs/images/physics/collision_queries.png`.
