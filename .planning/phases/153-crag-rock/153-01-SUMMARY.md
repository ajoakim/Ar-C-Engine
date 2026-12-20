# Phase 153 summary: crag rock

`texgen::rock` bakes a periodic 6 m, 512 px albedo, normal and occlusion-roughness set (wavy beds, per-bed vertical joints, voronoi fractures, lichen, moss in wide cracks, rain streaks, roughness 0.76 to 0.98); `look::rock_maps` builds it once with four tints. Terrain triangles with a rock share go to per-tint meshes with dominant-axis UVs; boulders take the same material with a per-boulder offset. Two first bakes read as cobbles and masonry and were retuned from rendered pictures.

Short: no blend between projection axes (a seam can show where adjacent triangles disagree), and the mud band between rock and grass stays smooth.
