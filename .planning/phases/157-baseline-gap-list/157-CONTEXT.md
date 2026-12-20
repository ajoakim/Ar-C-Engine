# Phase 157: matching framings and the gap list

Goal: five private commercial baseline screenshots (a street at eye height, a corner with a tinted wall and roses, a courtyard with a wildflower patch, an ivy house, a mossy wall and water, a hilltop with stairs and tall grass, a tower with scaffolding over a forest valley and a snow mountain) and the older references 3 to 8 are viewed, the village is rendered at matching framings, and an honest list of what separates them is written. The baseline pictures stay outside the repository and are never named in it.

## Matching framings

`street-eye` (north street at 1.7 m), `corner` (west street, a rose creeper on the south row, a blue wall opposite), `courtyard` (the lane to the mill, grass and flowers in the foreground, ivy on the house), `hilltop` (slope with wildflowers and tall grass), `tower` (the castle crag high over the valley looking south-east) and `meadow` (a close shot of the lawn for the wind test). All are in `SHOTS`, `scene::shot` and the gallery.

## Gap list (before this milestone, measured on renders at sun 38)

1. Ground cover: lawns were flat green. The tufts of v1.17 stood only outside the town's terrace (the placement mask `occupied` included the whole terrace), were 0.32 m tall and 1 per 1.5 m, so they were invisible; no flower clumps, no taller meadow, no climbers, no wind on any of it. Baseline: knee-high grass in dense banks, red, violet and white flowers in clumps, ivy and roses on every wall. ENGINE capability gap (vertex wind weight was tied to a 12 m tree).
2. Cobbles: one blue-grey photograph, uniform. Baseline: stone by stone orange, rust and grey with worn pale rims and dirt between. Material gap (no per-stone colour).
3. Plaster: desaturated (0.85 x 0.95) and, found while measuring, the weathered-wall bake never ran with the photographic sets (the albedo and orm are 1024 px, the normal 512; averaging each to at most 384 px left unequal sizes and `wall_bake` returned `None`), so no wall had chipped plaster. Baseline: saturated blue, orange and red paint with large chipped patches showing stone.
4. Sky and grade: pale, hazy blue and a neutral grade (saturation 1.05, contrast 1). Baseline: saturated cyan-blue, strong sun contrast.
5. Distance: the terrain ends at 260 m and beyond it the atmosphere's ground plane shows as a flat repeating grey sea. Baseline: layered haze ridges and a snow mountain.
6. Not addressed: sloped streets (the town is a flat terrace), scaffolding and ladders on the tower, hanging planters and trellis arches, moss as geometry on stone walls (only the bake's moss), alpha-cut ivy cards (they are opaque diamonds), shadows from the grass, reflections in the canal.
