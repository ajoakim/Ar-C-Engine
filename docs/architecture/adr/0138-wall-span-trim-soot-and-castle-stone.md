# ADR-0138: Wall span, trim, soot and castle stone

Status: accepted (v1.26)

## Context

ADR-0136 left a long wall repeating its 9.144 m bake, string courses taking the wall's streaks, no chimney soot, no streaks from the eaves, and the castle on its hill a pale flat block (the one rough-stone surface was a tinted photograph with no variation at a distance).

## Decision

- `texgen::WALL_SPAN` (2): the wall bake is two periods wide (18.3 m) and one tall; every lattice noise of the mask has twice the cells along the wall, so a feature keeps its size in metres and nothing repeats within the span. `build.rs::split_walls` maps `u` over the span (per-building offset over the span too). The source photograph is capped at 384 px (it was 512), so the bake is 1536 x 768, about 84 texels per metre along the wall (it was 112), and GPU memory for the bakes stays near the earlier 96 MB.
- `Surface::Trim` (new): the string course of plain plaster walls is plaster that is not in `is_wall_plaster`, so a thin band no longer carries a wall's streaks, damp or brick.
- `Surface::Soot` (new): the flue end of each chimney stack is black (0.45 m band, 1 cm proud) with a tongue 0.2 m wide down the front. Eaves: plain plaster walls get rain streaks (`PlasterDamp`) hanging from the roof edge at some rafter ends, in the kit like the sill streaks of v1.23, so they stand where the wall's geometry is known.
- `Surface::CastleStone` (new) is the castle's curtain wall, towers, keep and gatehouse. It is a wall surface: `texgen::weathered_stone` bakes the `stone_old` photograph like `weathered_wall` but with no fallen plaster, a stronger and larger tone variation (courses from different beds), heavier damp and darker streaks. Castle walls take wall-space UVs at placement like the houses. Its tint is darker and greyer than `Stone`.

## Consequences

- No shader changed by this ADR; no parity row.
- A wall longer than 18.3 m still repeats the bake; the tall-gable mirror above 9.144 m is unchanged (the mask above 4 m is only tone and streaks, so the mirror is not visible in the pictures looked at).
- Sill streaks are geometry under about half the plastered windows; timbered walls have none. Eave streaks and soot are geometry and cost a few triangles per house.
- Round towers take per-triangle wall UVs, so the stone's seam between triangle facets is not continuous (not visible at the distance of the pictures).
