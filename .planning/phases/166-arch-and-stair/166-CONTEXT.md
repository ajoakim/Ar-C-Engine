# Phase 166: stone arch over a lane with a balustraded walk, and the exterior staircase

Goal: the architecture gap of the commercial baseline screenshots: a stone arch spanning a lane with a stone balustrade walk on top, and an exterior stone staircase with a landing and balustrades up to it (ADR-0146).

## Decisions

- New kit module `kit/structures.rs` (conventional-3d only; no engine or shader change, so no CPU twin or parity row is needed and planets are untouched).
- `lane_arch(span, depth)`: the kit's `arched_wall` (now `pub(super)`) for the opening, 0.5 m wings, a projecting course, a paved walk at `ARCH_DECK` (3.9 m) and a turned-baluster balustrade on both long edges. `balustrade(m, a, b)` is the shared generator (balusters every 0.3 m, plinth, handrail, capped newels); it follows a climbing run.
- `exterior_stair(rise, width)`: solid ashlar steps (riser at most 0.21 m, tread 0.29 m) in two flights with a 1.3 m landing, balustrades on both sides of both flights and round the landing; `stair_length(rise)`.
- Placement (`world::lane_features`): the arch over the lane to the mill at 10 percent of its second segment, turned to the lane; the stair on the arch's west side (the east side is the south road's houses, 3.5 m from the lane). Both are `Kind` entries of `world::buildings()`, so the footprint, overlap, camera-in-wall and "wall ahead" tests cover them with no new code.
- Cameras: the `lane` shot moved to (-14.6, 1.7, 16.8) (the old eye is now under the arch); new gallery shots `arch` and `stairs`.
