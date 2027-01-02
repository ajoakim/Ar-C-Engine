# ADR-0177: airless crater size law, neutral grey palette, seeded variety; boulder options

Status: accepted (boulders: implemented later, see ADR-0179)

Symptoms from a review of generated rocky airless worlds: beige palette, seeds that look alike, mid-size craters
in equal-diameter pairs and rows, a lumpy orbit silhouette, dark faceted blobs and no boulders near the
terminator.

Decisions (CPU terrain and palette only; the non-generated planet, desert and ice do not change):
- palette: red = green = blue (the old 1 : 0.99 : 0.97 bias read as beige); a seeded brightness of 0.85..1.15.
- craters: `craters::crater_airless` draws radii from a power law (cumulative count ~ r^-1, inverse CDF, only
  `+ - * /` and `sqrt`) down to 0.15 of the lattice cell, so each size bin runs on into the next. The old uniform
  0.25..0.6 range left one common radius per bin (equal pairs and rows) and a gap between bins. The seed scales
  crater density (0.7..1.3) and the maria albedo contrast (0.8..1.2 of the base).
- silhouette: depth and rim of a crater are divided by `1 + r / 0.2` (r in planet radii), so basins hundreds of
  kilometres wide are shallower, as on real worlds, instead of tens of kilometres deep on the limb. The slope
  bound of `residual_bound_m` still holds (the factor is at most 1).

Boulders and rock scatter, not done. The palette draw has no world-fixed anchor in the shader, so scattered
detail would be tied to the screen or to the tile, and would swim. Options:
1. Instanced boulder meshes placed on the CPU per tile from the crater seed (a hash of the cell), only inside a
   few hundred metres of the camera. Needs an instanced draw path next to the terrain draw, a CPU placement
   twin and a parity entry; no shader change to the terrain.
2. Per-vertex albedo and normal grain from a world-direction hash, evaluated in a new WGSL colour term with a CPU
   twin (`parity_table.rs`). Cheap, but at 2 km altitude the vertex spacing is metres, so it cannot make
   boulders, only grain.
3. A finer near-camera height layer (the detail compute path of ADR-0045) with a boulder bump function. It
   needs a grid under a metre to resolve a boulder, which the detail path only reaches in the last metres.
Recommended: option 1, as its own phase.
