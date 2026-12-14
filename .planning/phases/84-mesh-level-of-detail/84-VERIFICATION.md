# Phase 84 verification

- LOD-01: `mesh_lod::tests::simplify_*`, `error_is_measured_*`, `winding_survives_*`, `a_tree_loses_*`.
- LOD-02: `selection_goes_coarser_with_distance_and_holds_inside_the_band` (includes the control without hysteresis that flickers).
- LOD-03: `level_of_detail_draws_fewer_triangles_and_the_picture_stays_close` on hardware and on WARP; picture read.
