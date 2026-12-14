# ADR-0092: Fracture, and scripts that read and set material state

Status: accepted (Phase 75, FRG-01..03)

## Context

Glass and ceramic are the standard example of a material that behaves: whole until hit too hard, then many pieces. The user also asked that scripts can read and set the state and spawn breakable bodies.

## Decision

- A surface with a `breakable` block (threshold in newton seconds, grid, minimum size, outward speed per impulse) breaks when `World::impact` of the body (the largest restitution impulse of the step, ADR-0089) passes the threshold. `MaterialSystem::advance` replaces it, after the step, by shards: a ball by its eight octants, a box by a `grid` of equal boxes. A body whose pieces would be smaller than `min_size` does not break (so shards do not cascade).
- The shards are ordinary bodies of the same surface and state. Each has the mass of its share (the sum is the original's), the original's linear velocity plus `omega x r`, plus an outward speed `kick * impact / mass` (at most `kick_max`) along its offset. The offsets are symmetric, so the kicks and the `omega x r` terms sum to zero: the momentum of the shards is the original's, tested to 1e-9 relative. The split uses `World::remove` and `add`, adds no randomness and reads only the world, so it replays.
- Script surface (in the `scripted-demos` host, which already joins scripting and physics): `density(surface)`, `surface_of`, `wetness`, `wear`, `heat`, `burnt`, `look(body)` (albedo, roughness, metallic, emissive as the render sees it), `set_wetness`, `set_wear`, `set_heat`, `add_zone` (a box of water and heat) and `fractures()` (what broke in the last step with the shard ids). Bodies spawned with a material that is a surface's name are tracked as that surface. The mutating calls are commands (buffered, applied after an `Ok` call, recorded in the trace); the reads see the world before the call. Calls on a body without a surface state, or without a library, are errors with a message.
- Trace: `SceneTrace` carries the surface library (optional); a replay without the script builds the same `SimHost`, applies the recorded commands and advances the material system after each step, so wetting, heating and fractures reproduce without any extra record. A test removes the library from a trace and sees the replay differ.
- Demo: `material_demo --scene slide|fracture|sheet` with `assets/scripts/materials_slide.rhai` (four blocks: dry wood, wet wood, felt through a puddle, red hot steel) and `materials_fracture.rhai` (glass balls set down, dropped 0.35 m and 1 m, a ceramic plate).

## Alternatives Considered

- Random Voronoi shards: not reproducible without a seeded generator and not testable for momentum; fixed patterns are.
- Fracture inside `physics-core`: the core would need the material vocabulary; `impact` is the only hook it needs.
- A fresh body id per shard and a parent link: ids are enough; the event has both.

## Consequences

- A fixed pattern looks regular; there is no stress propagation, no splintering across several levels (the minimum size stops it) and no fracture of planes.
- A shard that would still be large enough breaks again on a hard hit (the glass threshold is per body, not per mass).

## Evidence

`physics-materials/tests/materials.rs`: a ball set down does not break, one dropped from 1 m breaks into eight glass shards of the same mass, momentum is conserved and a second run is identical, a ceramic plate breaks into 3 x 1 x 3 shards that spread. `apps/scripted-demos/tests/materials.rs`: the slide and fracture scripts, golden hashes of both runs, replay from the trace without the script (and failing without the library or with an altered hash), reads and writes and the refusals.
