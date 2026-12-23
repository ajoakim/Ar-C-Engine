# Phase 169: a street that climbs in steps

Goal: a street segment that climbs with stepped kerbs between houses (ADR-0147).

## Decisions

- `kit::stepped_street(ground, cell)`: broad shallow steps (riser 0.16 m) over a sampled ground profile; each cell is paved at the next multiple of the riser above the higher of its two samples (never under the ground, so the step shows as an ashlar riser and the paving lies above the street ribbon), equal levels merge into one tread, stone kerbs on both sides, the block reaches 0.6 m under the lowest ground.
- Placement by terrain query, not coordinates: `world::step_street()` walks the mill lane over `height()` and takes the head (last point on the terrace) and foot (first point on the mill's ground) of the fall; the street is a `Kind::SteppedStreet(len)` so the overlap, lens and vegetation tests cover it. Cached in a `OnceLock` because `buildings()` is called per query.
- The lane's last point moved from (-28, 53) to (-25, 52.5): the old line cut the corner of the last south-west house (the new footprint test found it); the lane list is now one constant, `MILL_LANE_FULL`.
- Gallery shot `steps`.
