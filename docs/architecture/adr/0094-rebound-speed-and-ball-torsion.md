# ADR-0094: Rebound from the impact speed, and torsion between two balls

Status: accepted (Phase 77, PHX-01..03)

## Context

ADR-0091 recorded a limit: at the default 60 Hz step a ball released a few millimetres above the floor hops higher than it fell. `physics-core/tests/hop.rs` reproduces it in the bare engine: with restitution 0.95 a ball dropped 3 mm rose 58 mm (restitution 0.8: 25 mm). It is not a penetration-slop effect. The restitution pass read the closing speed after the substep's gravity had been added. That speed is not the impact speed. For a speculative contact the touch comes before the end of the substep, after a fall over the remaining gap; for a contact that already touches, the impact came at the start of the substep. The pass reflected the overstated speed (about twice the real one for a 3 mm drop), and the integrator then moved the body at the rebound speed for the whole substep, from where the substep began instead of from where it touched.

## Decision

- When gravity has a component along the contact normal (a floor, a slope; `Con::accel`, the rate at which gravity closes the pair, zero for two bodies that fall alike and for a horizontal normal) the restitution pass computes the impact speed: `s0 = closing speed - accel * h` at the start of the substep, and for a speculative point `sqrt(s0^2 + 2 accel gap)` at the touch, which comes `tc = (s - s0) / accel` into the substep. A speculative point that cannot reach the surface within the substep (`s0 h + accel h^2 / 2 <= gap`) does not bounce.
- The rebound is `e * s` less half of the gravity of the rest of the substep (`accel (h - tc) / 2`, not below zero: a slower rebound falls back and rests). The half is what the integrator's end-of-step velocity needs for the flight to peak at `e^2` of the drop; the full term made a 1.58 m drop rebound 11 % low (`physics-demo/tests/frames.rs`, bound 8 %).
- A speculative bounce also moves the body to where it would be had it rebounded from the touch (once per body per substep). A touching contact needs no move.
- The gate (closing speed above `restitution_threshold` and, for speculative points, the closing distance) is unchanged, and the contact is unchanged where there is no gravity along the normal. Cushions with a horizontal normal and ball-ball contacts keep their bits.
- Torsion between two balls (`PairProps::spin_friction`, which only acted on a ball against a box or plane): the spin about the line of centres is shared so that the contact patch does not turn against itself, up to `spin_friction * min(r1, r2) * N`; the total spin about the line is conserved. Pairs with `spin_friction = 0` skip the code. The shipped pool material table keeps its ball-ball value at 0, so pool traces are not changed by it (set the value in `materials.ron` to turn it on).
- Insertion order stays part of the input. Making a step independent of it would need a body key that the solve order follows instead of the index (broadphase, solver order, island roots and the replay format all use the index); no consumer needs it, the trace records the order, and a shuffled insertion is still a bounded-energy, in-bounds, equivalent solution (tested). Not done.

## Alternatives Considered

- Raise the restitution threshold or skip the bounce below a height: hides the symptom and still overstates every impact on a floor.
- Time-of-impact substeps for floor contacts: the closed form above is exact for constant acceleration and keeps the substep count (the golden hashes and benches) alone.
- Apply the correction to all normals: cushion hits would change bits with no energy to gain; a gravity-free normal has nothing to correct.

## Consequences

- `tests/hop.rs`: no drop of 0.5 to 50 mm at restitution 0.3, 0.8 or 0.95 rises above its start, a 0.5 m drop still rebounds. The 200-body crowd, the 1000-step scene and the three pool scenes changed (a ball that bounces on a floor or off a tilted cushion nose now rebounds a few per cent slower); their goldens were regenerated and the pictures looked at (`docs/physics-visual-gate.md` routine). Goldens of scenes without a floor bounce are unchanged.
- The step at 60 Hz still loses some of the rebound energy to its own discretisation (a 50 mm drop returns 73 % of its height at restitution 0.95 (e^2 is 90 %)): it never gains.
- Inside a substep a box that lands on a floor shifts by its first speculative point only.
