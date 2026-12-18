# Phase 133: wall mask weathering (context)

Goal: WTH-01 done as specified. v1.24 drew weathering as thin geometry patches (no mask, no orientation, no per-building albedo). References (3, 4, 5): facades have tonal variation per building, damp and algae at the foot, rain streaks, plaster loss showing brick, more green on shaded sides.

Facts that shape the design:
- Walls are textured with a tiling photographic plaster (`look.rs`, `age_plaster` is a tile-periodic ageing shared by every house); vertices are position, normal, uv only; all houses merge into one mesh per (surface, material variant); a PBR material is one texture set per surface. The lit shader has no per-vertex colour and no wall identity, so a shader mask cannot know the building, the ground height or the wall.
- The placement step (`build.rs::add`) does know the building (its `at`), its yaw (so the wall's world orientation) and the height of every vertex above the building's ground.
- A scene `Material` can share a texture id with another material and differ in `base_color`, so tone variants are free.

Decision: bake the weathering into a wall-sized lookup texture (`texgen::weathered_wall`, columns along the wall, rows the height above the ground) and map walls into it at placement time with wall-space UVs and a per-building offset; a shaded (north) wall takes a second bake; each building takes one of six hue/value tone materials. No shader changes, so no new parity row. Sill-aligned streaks and chimney soot need wall layout the bake cannot know: reported as not met.
