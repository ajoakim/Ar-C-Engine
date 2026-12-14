# ADR-0091: One surface definition for physics and look, with state

Status: accepted (Phase 74, MAT-01..03)

## Context

A pool table, a glass, a steel ball and a patch of ice have one thing in common for a player: what a thing is made of decides both how it moves and how it looks. The engine had two unrelated descriptions, the physics `MaterialTable` (pair friction, restitution, rolling resistance) and the render `Material` (colour, roughness, metallic). A wet cloth that is both slipperier and darker needs one cause for both.

## Decision

- `extensions/physics/physics-materials` (tier 7, depends on `physics-core`, `engine-sdk`, `ron`, `serde`, `thiserror`; nothing depends on it except apps) holds a `SurfaceLibrary` read from RON (`assets/surfaces.ron`: felt, rubber, wood, steel, ice, mud, glass, ceramic). One row per surface: density, appearance (albedo, roughness, metallic), contact (friction, static friction, restitution with a fast value and a speed, rolling resistance, spin friction), and the behaviours (wetting, wear, heat, breakable).
- The physics table comes from the rows: for every pair the geometric mean of the two frictions, the smaller restitution, the larger rolling and spin resistance (the softer surface rules), unless the file lists the pair. The surface index is the `MaterialId`. Mass of a body is `density * volume` (`SurfaceLibrary::mass`), so density is part of the same definition.
- `SurfaceState { wetness, wear, heat, burnt }` per body. `SurfaceState::step` advances it from what the world did in the step: exposure to a `Zone` (water, heating), the mechanical energy the body lost (a rolling ball on soft ground, a sliding block, a bounce: kinetic, rotational and potential energy before and after, never more than a loss), mass and specific heat (kelvin from joules), cooling that is faster when wet, and char that only grows. Rules use `+ - * /` only.
- One pair of functions reads the state: `Surface::grip(state)` (a product of wet, wear and char multipliers, written to the world through `World::set_grip`, ADR-0089) and `Surface::look(state)` (albedo darkened by water, wear and char, roughness lowered by water and raised by wear, emission from heat). A test sweeps wetness and checks both change together and monotonically.
- `MaterialSystem::advance(world)` runs after every `World::step`: it advances each tracked body and writes the grip. A script or a test can set the state (`set_state`).
- Picture: `render_spheres` shades lit spheres with the engine's CPU PBR reference (`pbr_shade`), so the sheet shows exactly what a material in a state looks like; `material_demo --scene sheet` writes eight surfaces by five states.

## Alternatives Considered

- Putting the combined definition into `physics-core` or `engine-sdk`: both must stay free of the other's vocabulary (core independence, HLD 5.1).
- A GPU material simulation: CPU is truth, and a state of a few numbers per body gains nothing from a GPU.
- Per-pair state (wet cloth against dry ball): one state per body, and a pair's grip is the product of the two bodies' grips, which is what the solver does.

## Consequences

- A world that does not install a library keeps its table and its hashes; `grip` enters the hash only when not 1.
- Limits: the default 60 Hz step lets a ball set down from less than a few millimetres gain a little energy on a speculative contact (an existing property of `physics-core`; bounces within a step count the approach speed with that step's gravity). The material tests therefore use set-down and drops of several centimetres. Heat has no conduction between bodies or to the ground, only the environment, friction and cooling.

## Evidence

`physics-materials/tests/materials.rs`: the starter library loads and round trips, pairs are combined, bad files are refused with a reason; state moves grip and look together; a wet block slides as far as Coulomb predicts (9 / (2 mu g) within 6 per cent, wet farther) and the same run is bit identical; rolling resistance orders ice, felt and mud and the wear equals rate times the lost energy; zones wet, heat and char; a source scan for clocks and libm calls. `tests/render.rs`: wet felt darker, hot steel red.
