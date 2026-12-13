# ADR-0078: Pool table demonstration and the live window

- Status: accepted
- Date: 2026-12-12
- Requirement/Phase: POL-01..04, SOL-04 (live) / v1.11 Phase 62
- Related: ADR-0074 (demo render path), ADR-0076, ADR-0077, ADR-0007 and `cargo xtask check-deps` rule R4

## Context

The milestone's exit test is a pool table: balls, cushions, six pockets, a cue strike, materials, pictures and a window. Pool rules, a table and a rack are application content, not engine: `physics-core` must stay general, and extension families may not depend on each other (so the lab's renderer cannot be reused).

## Decision

- Application code lives in `physics-demo` (tier 7, `pool`, `pool_render`, `live`); `physics-core` gained one general API, `World::apply_impulse(body, impulse, point)` (linear and angular velocity change, wakes the body), which the cue strike uses. Nothing pool-specific entered the core.
- A table is RON (`Table`, every field optional, unknown fields rejected) of metres: playing half sizes, nose height 0.0363 m, cushion box half section, rail, six pockets. `Table::pieces` builds static boxes only: a cloth layer over a slate body with square pocket holes cut out (the shafts are 0.5 m deep and closed by a slate floor), six cushion segments as boxes turned 45 degrees about their long axis (exact `sin/cos(pi/8)` literals, so the poses do not depend on libm), twelve vertical rubber jaw walls, and wooden rails with the pocket cut-outs. The nose of a cushion is the edge of the turned box, which is the ADR-0077 construction (a 15.6 degree tilted normal at nose height 0.0363 against the ball centre at 0.0286). A ball is pocketed when its centre is inside a pocket hole and below the bed (`y < 0`); the world keeps simulating it in the shaft and the game records pocket and step.
- Materials (`assets/pool/materials.ron`): phenolic ball, cloth, rubber, wood, slate, with pair values of the right order (ball on cloth: kinetic 0.2, rolling resistance 0.011, spin 0.015; ball on rubber: restitution 0.92 slow to 0.62 fast; ball on ball 0.96 to 0.92 with friction 0.05). Tests assert the ordering, not the numbers' physical truth.
- A rack is the 15 slots of a triangle (apex on the foot spot, `gap` 0.2 mm) filled from a splitmix64 shuffle of the scene seed with the 8 in the middle and one solid and one stripe in the back corners; the cue ball is on the head spot. Ball identity (number) is not known to the physics, so the same positions with a different order hash alike; the order is part of what a replay records.
- A cue strike (`PoolGame::strike`, `Shot`) is an impulse `m * speed` along the aim at a point offset from the ball centre as fractions of the radius `(right, up)` seen from the cue, limited to half a radius (the miscue limit). `speed` is the ball-centre speed just after the strike. `elevation` is a slope, not an angle, so the strike needs no trigonometry and is bit-stable across platforms. No squirt and no cue mass: a recorded limit. A shot list is RON data (no scripting): after a strike the game steps until every ball is asleep or pocketed, or `settle_steps` pass; `settle_steps: 0` chains strikes at once (the spin scene).
- Pictures: `pool_render` is a second CPU ray tracer in `physics-demo` (the ADR-0074 one stays the `DebugDraw` debug view): numbered, striped balls painted in body space (so spin shows), one overhead lamp with four jittered lamp positions for a dithered soft shadow, analytic ambient occlusion under and between balls, green bounce light, a faint room reflection in the balls, pearl rail sights, rows on scoped threads (pixels are independent; the picture does not depend on the thread count).
- Live window (`--live`, ADR-0074 foretold it): `live::PhysicsLive` is an `engine-sdk` `App`: every body becomes one lit item per frame from two unit meshes, balls carry an equirectangular texture generated from the same `ball_color` the ray tracer uses, the sun shadow cascade and contact shadows ground them, and the world is advanced by the engine `Timeline` (`scene.timeline` configured by `World::timeline_config`, `fixed_ticks` per frame). Space plays the next scripted shot, Enter resets, Esc quits. The GPU path was chosen over uploading CPU frames because the SDK has no texture update or material removal (a texture and a material per frame would never be freed). `physics-demo` therefore depends on `engine-sdk` (tier 5, allowed) and, for tests, `engine-render-wgpu`; the window is tested headless on the software adapter. It serves SOL-04 (`physics_frames --live` shows the bouncing balls) and POL-04 (`pool_demo --live`).

## Alternatives Considered

1. Pocket as a cylinder test with no hole: the ball would roll over the pocket; POL-01 says below the bed, and holes make the ball truly fall and the jaws matter.
2. Cushions as the ADR-0077 test did but with 0.05 half section: the diamond would stand 11 cm tall; 0.02 gives a 6.5 cm profile that reads as a cushion under the 7 cm rail.
3. Put the table in `physics-core`: couples the core to one game.
4. Stream CPU frames to a window texture: no way to free the texture or replace the material (see above).

## Consequences

- Measured: a ball aimed along a corner diagonal is taken over a window of about 0.09 to 0.13 m of lateral offset at 1 m/s, 0.075 m at 3 m/s and none at 8 m/s (it hits the far edge of the hole and bounces out, as it does on a real table when struck too hard); side pockets take every straight shot tried from 0.8 to 9 m/s.
- The break (9 m/s, 7 seed) spreads the rack and pockets a ball; the spin scene shows follow, stun and draw side by side; the pocket scene shows a cut shot into the far corner.
- The window looks different from the PNGs (different renderer) but runs the same worlds and shot lists.

## Limits

No squirt, cue elevation only as an impulse direction (no jump or massé model), jaws are plain vertical walls without a nose, the cloth has no nap, the bed seam at `hz - 0.04` is a real contact edge (rolling over it loses nothing measurable: tested), rack order does not influence the physics, the live window has no aiming UI (shots are scripted), the room in the PNGs is a dark box.

## Evidence

`physics-demo/tests/pool.rs` (table validation, six cushions and materials, rack geometry and stability, strike closed forms, rejected strikes, every pocket taken, the pocket scene, follow/stun/draw outcomes, cushion restitution, the break), `tests/pool_render.rs` (painting, picture content, frames change, determinism), `tests/live.rs` (the window on the software adapter) and the inspected pictures under `docs/images/physics/pool/`.
