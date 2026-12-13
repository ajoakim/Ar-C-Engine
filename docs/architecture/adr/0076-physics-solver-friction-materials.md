# ADR-0076: Physics contact solver, friction, materials, sleeping and impact stepping

- Status: accepted
- Date: 2026-12-12
- Requirement/Phase: SOL-01..04 / v1.11 Phase 60
- Related: ADR-0073 (in-house solver), ADR-0075 (collision, time of impact)

## Context

Phase 59 finds contacts; Phase 60 must resolve them: stable stacks, Coulomb friction, per-pair restitution, deterministic results, no tunnelling of fast balls.

## Decision

- Solver (`solver.rs`): sequential impulses, 20 Gauss-Seidel iterations per substep (`WorldConfig::solver_iterations`), visited in `(low id, high id, point)` order and alternately forward and backward (symmetric sweep, so the statically indeterminate load share of a box face is not biased to its first corner). Warm starting uses a cache keyed `(a, b, point index)` kept in a sorted `Vec` (no hash map), stored per second so it survives a change of substep length; it is deterministic, so it is on.
- Restitution is a separate pass of sequential Newton impacts (up to 32 sweeps) before the iterations, so a row of touching balls passes momentum along (a cradle) instead of the clustered result plain sequential impulses give. The impulse of the pass counts toward the friction cone. e comes from `PairProps::restitution_at(speed) = e_fast + (e0 - e_fast) s / (s + speed)`; below `restitution_threshold` (0.25 m/s) contacts do not bounce.
- Friction: circular cone `|Jt| <= mu (Jn + J_impact)`. The two tangent axes are aligned with the pre-solve slip (a box corner resists unequally along arbitrary axes, which turned the impulse off the slip and cost 4 percent of friction on a slope). Static coefficient applies when the pair stuck last substep (all points slip below 5 mm/s) or, for a new contact, when the slip is below one substep of gravity; kinetic otherwise. Cone state alone is not used: single corners of a resting box sit at their limit while the pair holds.
- Spheres on a non-sphere get rolling resistance (angular impulse cap `c R N`, giving a deceleration of 5/7 c g for a rolling solid ball) and torsional resistance (about the normal, cap `s R N`). Neither is reacted on the surface: on a movable box the coupling kept a tower under a ball from settling; documented limit.
- Materials (`material.rs`): `MaterialTable` (names, a default `PairProps`, pair entries) loads from RON (`MaterialTable::from_ron`) and validates names, duplicates and ranges. `ron` was added to `physics-core` (already a workspace dependency; one `Cargo.lock` line). Lookup is symmetric.
- Position error is removed by moving bodies (fraction `correction` of the penetration beyond `contact_slop`), not by velocity bias, so projection never adds kinetic energy. The energy test shows the total never exceeds its start; single steps can gain the lifted height because the projection happens a substep after the impact that dissipated the energy.
- Speculative contacts (`collide_margin`, margin 5 mm): box-plane and box-box points up to the margin away join the manifold with negative depth and the solver only limits the closing speed to `gap / h`. Without them a tilted box rocked on two corners and a stack with a load never settled. Spheres get them only against planes: against a curved partner the closest-point normal changes before the touch and a gap constraint deflects grazing balls (ghost contact; observed as an 8 percent speed loss at a cushion nose), so sphere-sphere and sphere-box use a 1e-8 touch slack only.
- No tunnelling and exact impacts: each step is cut into `ceil(max displacement / (size / 2))` substeps (cap 64) whenever a fast body could reach another. For a new contact of a sphere that moved more than 2 percent of its radius, the normal is replaced by the one at the first touch of the previous substep's straight path (`toi_sphere`), so a cushion nose or an oblique ball-ball hit uses the touching normal and not the one found after sinking in. The solver also takes a sphere's lever arm as `n R` (force through the centre). A 150 m/s ball at a 2 cm cushion bounces. Limits: boxes are not swept, rotation is not swept; a sphere hitting a moving box treats the box as translating.
- Sleeping: a body whose speed stays under 0.02 m/s and 0.2 rad/s for 0.5 s sleeps together with its contact island (union-find over the last substep's dynamic-dynamic contacts); an awake dynamic body touching it wakes it (`World::wake` also). The flag is part of `state_hash`.
- Determinism: only `+ - * /`, `sqrt`, `ceil`; fixed visiting order; no hash map; no clock. 200 bodies for 2,000 steps give a pinned golden (`tests/solver.rs`, `GOLDEN_CROWD`). Insertion order is not made irrelevant: Gauss-Seidel order follows body ids, so a shuffled insertion gives a different but equivalent trajectory (tested: hashes differ, bounded energy, everything inside the walls). Replays must therefore reproduce insertion order.

## Consequences

- A stack of five boxes settles and sleeps within 2 s, lateral drift below 2 cm and tilt below 0.3 degrees. A ball on top of such a stack keeps the tower rocking for many seconds (not settled after 10 s): known limit, recorded in `docs/limitations.md`.
- A tilted resting box has contact only to the margin; larger tilts behave as normal contacts.
- The live window (`--live`) of SOL-04 is moved to Phase 62 with the pool table (ADR-0074 already defers the window).

## Evidence

`tests/solver.rs` (stack sleeps, wake on contact, no jitter, restitution curve to 1e-9, equal-ball impact law, slope stick/slide, energy envelope, momentum, tunnelling at 10, 50, 150 m/s, 200-body golden, shuffle detection), `tests/materials.rs`, `physics-demo/tests/frames.rs` (rebound apex within 8 percent of `e^2` times the drop), `docs/images/physics/bouncing_sheet.png` and `bouncing/frame_*.png`, viewed.
