# ADR-0086: The prediction in the pool window

Status: accepted (Phase 70, PVW-01..04, GAT-06)

## Context

ADR-0085 gives the paths and interactions of a shot played ahead on a clone. The window has to show them, keep them current while the player aims and stay readable on the table.

## Decision

- Drawing: every leg is a polyline on the cloth, simplified to 0.6 mm (`predict::simplify`: a straight shot is one segment, a spin curve a few dozen), drawn as thin lit slabs 14 mm wide with overlapping ends, each leg at its own height a fraction of a millimetre above the cloth so legs that cross do not fight for depth. The first leg ends at the ghost ball centre. Colours: cue ball before the first contact white, cue ball after it blue, the first object ball orange, a second one magenta. A ring (a polygon of 28 slabs, the ball's radius) marks the ghost ball at a ball contact; a marker sits at each contact point; a dot marks where a path ends at rest, a red one a pocket. The straight dotted aim line of ADR-0082 is replaced while the prediction is on.
- Depth: 1 draws the legs before the first contact, 2 also the legs after it up to each ball's next contact. `F` shows or hides, `X` switches the depth, `--predict <0|1|2>` sets the start (0 hidden). The title shows the state.
- Currency: while aiming the window asks the predictor to `update` with the shot the cue would strike now (`PlaySession::next_shot`, including a pending ball-in-hand placement), the depth and the game's state hash; any change restarts it and each frame it simulates `SLICE_STEPS` steps, so the lines grow for a few frames after a change and a long shot never costs a frame more than the slice. The partial prediction is drawn as it grows.
- Gate: `tests/live.rs` checks in the window that the prediction shown for the aim is the shot played (every point bit for bit), that `F` and `X` work, and renders four pictures (straight, cut, bank, spin) to `ARC_PHYSICS_PNG_DIR`. No golden: the window's pictures are looked at, as ADR-0083 decided.

## Consequences

- Lines are lit geometry, so they are shadowed by balls and dimmed by the lamps like the cloth; a path under a ball is hidden by the ball.
- The draw cost is a few dozen items per frame for a typical prediction.
- Colours distinguish at most two object balls; further ones reuse magenta.
