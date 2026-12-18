# ADR-0137: Meadow tones, wildflowers and forest crowns

Status: accepted (v1.25)

## Context

From a distance the meadow was one tiling photograph with one tint (a flat yellow-green sheet), the grass tufts were one palette at about 0.2 per square metre (invisible), there were no flowers, and the forests were one tint of one leaf or needle texture lit only by bent normals, so a hillside read as a flat dark mass. The lit path has no vertex colour, so a colour that varies over the ground or a crown has to come from the choice of material, the choice of UV or the choice of mesh.

## Decision

- Meadow: `world::meadow_tone(x, z)` is smooth value noise at 70, 23, 7.5 and 2.6 m, stretched to fill 0..1. The terrain is split by triangle (1.5 m cells) into `GROUND_TONES` (8) meshes by the tone under the triangle; each is a `Material` over the one ground texture with a tint from lush (darker, cooler green) to dry (yellower), so patches break the tiling and cost one draw each, with no new texture. Under snow the tones nearly vanish.
- Tufts: three grass palettes (dark and lush, plain, dry and yellow) are scattered where the meadow tone falls in their range, at about four times the earlier density (cell 0.8 m).
- Flowers: `foliage::wildflowers` (stems with a flat six-petal head and a centre, both faces, 32 triangles each) in white, yellow, violet and red, each colour in its own clumps (`world::flower_patch`, about 6 m patches) at low density, through the existing scatter path.
- Crowns: new surfaces `TreeLeaf` and `TreeNeedle` use the leaf and needle textures graded from dark (top row) to light (`texgen::graded_v`). A leaf card picks its band of the texture by its depth in the crown (centre and underside dark, rim and top light) and a needle card by the reach along its bough and its height, so the self-shadowing of a crown is in the card; leaf cards also vary more in size. The grading is only a multiplier on the lit result, so it stays consistent with the sun. The bush leaves of the town keep the ungraded `Leaf` surface.
- Tint variants: `TREE_TINTS` (4) materials per tree surface share the texture; `world::grove_tint` chooses one by position (groves of one tone, with a little per-cell scatter) and a species is drawn as one LOD batch per tint.

## Consequences

- No shader changed; no parity row.
- Tone edges follow triangle edges: patches are stepped on 1.5 m triangles, softened by eight close tints.
- The graded band is chosen per card, not per pixel: a card is as bright over its whole face, and cards at the same depth match. Conifers are still stacks of flat boughs; at a distance the forest is darker and hazier than the references.
- Flowers and tufts stay inside the 180 x 200 m scatter region around the town (as the tufts did); the hills beyond have the tone patches only. About 27 000 tufts and 5 000 flowers are drawn, instanced.
- Tree batches multiply by the tint count (4 per species and part).
