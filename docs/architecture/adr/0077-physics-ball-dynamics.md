# ADR-0077: Physics ball dynamics (sliding, rolling, spin, throw, cushions)

- Status: accepted
- Date: 2026-12-12
- Requirement/Phase: BAL-01..04 / v1.11 Phase 61
- Related: ADR-0076

## Context

Billiard behaviour must come out of the general contact model, not a special-case ball class: sliding turns into rolling, spin matters, balls throw each other, the cushion nose is above the ball centre.

## Decision

No new solver code beyond ADR-0076's rolling and torsional resistance: the behaviour is the Coulomb cone on sphere contacts with the exact tangent effective mass (`1/m + R^2/I` per ball). Pool constants live in the tests (R 0.028575 m, m 0.17 kg). A cushion is a static box; its nose is a box edge (a box turned 45 degrees about the rail axis puts the edge at nose height), so the tilt of the contact normal is whatever the sphere-box closest point gives. Pool-table assets are Phase 62.

## Evidence (tests/ball.rs, tolerances as written there)

- Sliding ends after `2 v0 / (7 mu g)` (within one step) at `5/7 v0` to 1e-9 m/s; during sliding `v = v0 - mu g t` and `w R = 2.5 mu g t` to 1e-9. General law `v_f = (5 v0 + 2 R w0) / 7` for draw, stun and follow, including reversal.
- Rolling resistance stops a rolling ball at `v0^2 / 2a`, `a = 5/7 c g`, within 1 percent and 2 steps in time. Side spin on cloth decays at `s R m g / I` within 1e-6 relative and ends at the closed-form time.
- Draw shot: equal balls, e = 1: the cue ball stops, keeps its back spin and returns at `(v_c + 0.4 R w) / 1.4` to 1e-9 (about `2/7 R w`, within the one step of friction during the impact).
- Cut shot throw: object-ball velocity equals `Jn n + Jt t` with `Jn = m vn (1+e)/2`, `Jt = min(mu Jn, m slip / 7)` to 1e-9, sliding for `tan f > 7 mu`, sticking otherwise; momentum conserved. Stun shot leaves the cue ball at < 1e-9; a five-ball row with e = 1 leaves only the last ball moving (1e-9); with e = 0.8 momentum is conserved to 1e-9 and energy falls.
- Cushion: reflected speed `e(v) v` from the speed curve to 1e-9; friction at a vertical cushion changes tangential velocity and side spin by `Jt = min(mu Jn, m slip/3.5)` to 1e-9 / 1e-6; a nose 0.032 to 0.046 m high reflects along the tilted normal to 1e-9 (up to 45 degrees of tilt, beyond which the ball meets a face of the turned box); a diagonal hit into a 90 degree corner returns along its path; a rail-first shot sends the object ball along the line of centres (1e-6).

## Limits

Spin and rolling resistance do not react on movable surfaces; ball-ball contact has no torsion; the sliding slip uses the contact point of the sphere (no squirt, no cue elevation, no cloth nap); nose height above 45 degrees of tilt needs a different cushion shape (Phase 62).
