# ADR-0082: Cue, aiming, ball in hand and played-session replay

Status: accepted (Phase 66, AIM-01..06)

## Context

The pool window only played scripted shots. A game needs aiming, power, spin, a cue drawn in the scene, ball in hand after a scratch, and the shots a person plays must be replayable like the scripted ones.

## Decision

- `cue::CueState` is plain data (aim, power, strike offset, elevation, phase). `shot()` makes the same `Shot` the scripted scenes use; speed is `0.15 + 7.85 * power^2` m/s so the soft end is easy to hit, the offset is limited to 0.45 radii (the physics refuses more than 0.5, so no reachable state is a miscue).
- `CueState::pose` computes the strike point with the formula `PoolGame::strike` uses; a test checks the angular velocity the physics gives against the lever arm of the drawn cue.
- Ball in hand is data too: `Shot.place: Option<(x, z)>` (skipped when absent, so the golden traces are byte-identical). `PoolGame::place_ball` validates (inside the nose lines, clear of pockets and balls) and `World::teleport` moves a dynamic body with zero velocity. A scratch puts the cue ball in hand at the head spot; P does it by choice.
- `play::PlaySession` owns game, cue and the record. It steps with the same stop rule as `play_shot`, so after every finished shot `replay()` is a trace that `Replay::verify` reproduces bit for bit; the window writes it (`--save-session`) and `--scene` accepts it.
- Squirt: `SceneDesc::squirt` (default 0, off). With it a side strike's launch direction turns away from the side struck by `squirt * side` as a slope; the speed is unchanged. Closed form, tested. It is a scene parameter, not a model of cue deflection by shaft mass.
- The window (`live.rs`) only turns input into calls on `PlaySession` and draws the cue (four lathe segments: chalk, ferrule, maple, walnut), a dotted aim line to the first contact (`cue::aim_line`), a ring where the cue ball would stop, and a ring at the ball in hand (red when the spot is refused). The HUD is the window title; the egui overlay is a read-only snapshot and not used for input.

## Consequences

- No new dependency; `physics-demo` still depends only on `physics-core` and `engine-sdk`.
- The aim line is a straight sweep; it ignores pockets and does not predict the object ball's path.
- Mouse aiming is a ray to the ball-centre plane for the fixed window camera; there is no camera control in the aiming window.
