# Phase 38 review: Input actions

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-sdk/src/actions.rs, FlyCamera and FreeFlight action port.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 38-W1 | warning | actions.rs ActionMap derive(Deserialize) | Deserializing through serde (not from_ron) skipped validation: a NaN dead zone made held() true forever. | Hand-written Deserialize that validates like from_ron; test in ron_round_trip_and_typed_errors | fixed |
| 38-W2 | warning | actions.rs from_ron | No size cap on user-editable action-map text. | 1 MiB cap with a typed Invalid error; test in ron_round_trip_and_typed_errors | fixed |
| 38-I1 | info | fly_camera.rs vs free_flight.rs | FlyCamera and FreeFlight call end_frame at different points relative to the bad-dt check; the mode toggle fires only on a rising edge so a press can be swallowed if the binding is already down. | none | left (low, behaviour edge) |

## Examined and found clean

from_ron NaN handling for dead zone and scale; rebind leaves the map unchanged on error; FlyCamera/FreeFlight port is equal or better than the key-bit code (scripted trace bit-stable).

## Not examined

The reviewer did not compile or run anything. See Gaps in 38-VALIDATION.md for what the tests do not cover.
