# ADR-0089: Host bindings: engine variables, scene, input and the physics world

Status: accepted (Phase 72, HST-02..04)

## Context

ADR-0087 gives a closed `Host` trait; ADR-0088 gives the place (`apps/scripted-demos`) where the physics family and the script family meet. This ADR fixes what a script can do in the engine and the physics world, and how that stays deterministic and replayable.

## Decision

- Surface (`scripted_demos::HOST_FNS`): spawn a sphere or box (mass 0 makes a static body) with a named material, set a velocity, apply an impulse at the centre, remove a body, set a body's grip; read position, velocity, removed flag, body count, contacts, ray casts (`ray_cast` returns a map: `hit`, `body`, `t`, `point`, `normal`), sphere overlaps, step count and simulated time; read and write engine `Vars` by name; spawn, move, read and despawn scene entities (`engine_world::World`, handles are small integers); ask whether a key is held. The script's entry points are `on_init()`, `on_tick(step)` (each fixed tick of the engine `Timeline`, before the world steps), `on_input(kind, name)` and `on_reload()`; all are optional.
- Buffered changes: every call that changes something is a `Cmd` queued by the host and applied in order after the script call returned `Ok`; any error drops the queue (ADR-0087). Reads see the world as it was when the call began, so a body spawned in a call can be named (the id is allocated at once, as the number of bodies plus the number spawned so far) but not read until the call returns. Arguments are validated when the script calls (finite numbers, positive sizes, known bodies, materials and variables), so a commit does not fail half way.
- Trace: the physical commands, each with the physics step it was applied before, and the state hash after every step form a `SceneTrace` (RON). `SceneTrace::verify` replays the commands on a fresh world without the script and compares every hash, so a scripted session replays bit for bit, as the pool replays do (ADR-0079). Scene entity and variable commands do not touch the physics world and are not recorded.
- Physics additions (`physics-core`, ADR-0073 stays in force): `World::remove` (a tombstone: the body stops colliding and being queried or drawn, its id is never reused), `World::set_grip` (a per-body friction multiplier, 1 by default) and `World::impact` (the largest normal impulse of an impact on the body in the last step, from the solver's restitution pass; 0 at rest). All three enter the state hash only when used (a removed body adds a marker, a grip other than 1 adds its bits), so every existing hash, golden trace and picture is unchanged: the 200-body golden, `tests/replay.rs`, `tests/pool_gate.rs` and the pool tests pass untouched.
- A failing script does not stop the game: the simulation keeps stepping, the error is kept (`ScriptedSim::last_error`) until a hot reload succeeds, and the failed call changed nothing.
- Time: `ScriptedSim::frame(dt)` advances an engine `Timeline` configured with the world's fixed step and ticks the script and the world once per fixed tick; headless runs call `tick()`. There is no wall clock in the host.

## Alternatives Considered

- Applying changes immediately: a script that fails half way would leave a half applied tick, and a replay could not tell what happened.
- Exposing the whole `World` to Rhai as an object: a large unreviewed surface; a closed list of named functions is small enough to read and to document.
- Recording the script's source in the trace: the trace would then depend on the interpreter; recording its effects keeps the replay independent of it.

## Consequences

- One tick of script cost is bounded by the budget and does not grow the world step.
- `set_velocity` is applied as an impulse of the velocity change, so it is exact up to one rounding.
- Entities are scene data: nothing draws them yet, they are what an application would mirror into render items.

## Evidence

`apps/scripted-demos/tests/scene.rs`: the 600-tick scene script (twenty balls and five thrown ones, removed when they leave the floor, an entity follows the first) gives the same hashes on repeat and the golden `0xee1ea7a17883f974`; its trace replays without the script, through RON, and a changed command or hash is found at a step; queries, variables, entities and input reach the script; a runaway script is stopped by the budget, the world keeps stepping, nothing it asked for was applied, and a fixed file is hot reloaded; refusals. `physics-core/tests/surface_state.rs`: unused state leaves the hash alone, a removed body is gone from every query, grip scales sliding distance (ratio 2.0 for half the grip), impact is the collision impulse and zero at rest.
