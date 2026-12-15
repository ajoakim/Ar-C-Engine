# ADR-0109: Animated props from scene time

Status: accepted (Phase 94, VIL-10)

## Context

A still village looks dead. The mill wheel, the tavern sign and the chimneys should move, and a picture taken at a given time must be reproducible.

## Decision

- `anim.rs` holds pure functions of the scene time: `wheel_angle` (0.5 rad/s about the axle), `sign_angle` (two incommensurate sines, within 0.18 rad, about the bracket axis) and `puff` (eight puffs per chimney with a phase per chimney: rise, drift downwind, widen, fade, restart every 7 s).
- The wheel and the sign are `Mover`s (render items at their pivots with a rest rotation); every frame `Village::animate` sets their rotations. Smoke is a unit sphere scaled per puff with one of eight alpha materials (`MaterialTable` is append-only, so the levels are built once); `scene.oit.enabled` sends them through the weighted blended OIT pass.
- The dynamic items (game room bodies, smoke) are rebuilt after truncating `scene.items` to the static count each frame.

## Not done

- No volumetric smoke, no wind variation, no sound; puffs are spheres, not sprites; smoke does not react to the fire's strength; the wheel does not follow the water flow speed.
- On a hardware adapter two renders of the same smoke frame differ in a few silhouette pixels by one level (17 of 388 800 channels measured, none without smoke; the software adapter is bit exact). The cause is not found; the tests allow that difference on hardware only and require exact equality on the software adapter.

## Consequences

Animation costs about 100 small transparent draws and a handful of rotations per frame.
