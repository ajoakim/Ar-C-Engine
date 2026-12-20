# Phase 153: crag rock

Goal: the castle crag stops reading as smooth grey from a distance. A baked procedural rock (strata, cracks, lichen, moss, colour drift) with a normal map and smooth roughness on the terrain triangles of the crag, shared by the boulders (ADR-0143).

## Starting point (v1.29)

- The bare-stone bucket of the terrain (`castle_rock` above 0.62) drew `Surface::CastleStone`: the `stone_old` photograph at the terrain's top-down 2 m UVs, so a steep face was a stretched smear and the whole face one grey.
- Boulders came out of `kit::boulder` as `Surface::CastleStone` and went through the wall-bake statics, so their steep faces took the plaster-style wall bake.
- Between the stone and the grass sat two smooth bands, dry earth and mud.

## Decisions taken here

- The bake is a texgen generator (like `weathered_stone`), not a shader: CPU is truth, the GPU samples it.
- Four tints share one texture so repeats read as different rock without four uploads.
- Per-triangle dominant-axis UVs instead of a shader triplanar blend: the lit shader is shared with every other app and a blend would be a shader change for one picture.
- The rock bucket starts at 0.5 so the smooth mud band shrinks.

## Not in scope

Displacement of the crag silhouette, rock on the castle's own footing (still the wall bake), physics for the boulders.
