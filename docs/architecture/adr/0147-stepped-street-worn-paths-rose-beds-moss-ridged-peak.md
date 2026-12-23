# ADR-0147: Stepped street, worn footpaths, rose beds, wall-foot moss, ridged peak, cleaner lime

Status: accepted (v1.34)

## Context

The commercial baseline screenshots show streets that climb in steps between houses, dirt paths worn into grass, rose beds, moss at the foot of stone walls, a peak with crests and gullies, and clean lime plaster. ADR-0146 left them open.

## Decision

- Only kit geometry, the village demo and a texture bake change: no engine, renderer or shader file, so no CPU twin or parity row applies and planets are untouched.
- `kit::stepped_street(ground, cell)` turns a sampled ground profile into shallow steps (riser 0.16 m) with kerbs; each tread is above the ground, so it never hides under the terrain mesh nor under the street ribbon. `world::step_street()` finds where the mill lane falls from the terrace to the mill's ground by walking it over `height()`, so the placement follows the terrain; it is a `Kind` and the overlap and lens tests cover it. The lane's end moved to clear a house corner.
- `kit::worn_path`: edges wander by smooth noise; laid as dirt over a wider dry verge (two scene items, existing materials). `footpaths()` feed `built()`, so nothing grows on them.
- `rose_bed` and `wall_moss` are kit parts of existing surfaces (Stone, Bark, Leaf, Flower).
- The peak: two scales of crease, both coarser than the far ring's cell (about 400 m), because a finer one is below the mesh.
- Plaster wear: tone spread and chip thresholds, for all painted walls.

## Consequences

- `MILL_LANE_FULL` is the one list of the lane's points: street ribbon, arch placement and the stepped street read it.
- The footpath points are fixed coordinates in the meadow (checked against buildings by a test); only the stepped street is found by a terrain query.
- Not done: landings and handrail on the stepped street, sand colour for the path, a continuous moss band, snow by face direction, scaffolding, reed tint, ripple banding.
