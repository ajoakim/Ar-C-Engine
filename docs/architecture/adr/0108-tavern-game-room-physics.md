# ADR-0108: Tavern game room: physics driven by a script

Status: accepted (Phase 93, VIL-08, VIL-09)

## Context

The demonstration should show physics, materials and scripting meeting in the scene: breakable tankards and a skittles game.

## Decision

- `apps/village-demo/src/physics.rs` runs `assets/tavern.rhai` on `scripted_demos::ScriptedSim` with the village's surface library (starter plus village surfaces). The world is in the tavern's frame; the script spawns the floor, a table, three ceramic tankards, nine wooden pins and a ball, pushes one tankard over the table edge at step 20 and rolls the ball at step 40. A tankard hitting the floor breaks through the ceramic `breakable` of `physics-materials`; its shards are ordinary bodies.
- The village drives the sim with scene time (the `Timeline` runs fixed 60 Hz ticks) and, each frame, replaces the dynamic render items: tankards and pins as the kit's lathe meshes standing on their bodies' bases, the ball as a sphere, shards as scaled cubes, all in the tavern's yaw and position. `--time` runs the game up to a start time first, so a picture can show the aftermath.
- Bodies are classified by spawn order (a documented promise of the script, tested), not by names.
- The run is deterministic: the state hashes of two runs are equal (the scripted-demos trace holds for it).

## Not done

- Pins and tankards are boxes in the physics (the engine has sphere, box and plane only), so a pin falls like a plank; no sound; no player input (a key to throw is Phase 95's tour only); shards are cubes without the tankard's texture; the physics frame is not rewound when the camera tour loops (Phase 95).

## Consequences

The script file is data: edit it with `--script` to change the game. A script error leaves the scene running with the last good state (reported by `Game::error`).
