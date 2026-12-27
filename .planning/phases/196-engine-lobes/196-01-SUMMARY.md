# Plan 196-01 summary

- Done as planned (ADR-0156). Furnace within 0.03 on the CPU twin and on the GPU. `pbr_matrix_gpu`: every pixel at `n.v >= 0.15` within 3 levels of the twin, evaluated on the faceted mesh the rasteriser shades: at most 0.95 levels on the Arc B580 (3 075 741 channels), inside the bound on WARP. (An analytic-sphere version failed by 3 to 4 levels in the smooth highlights; a whole-sphere-mean compromise was rejected in review.)
- The first village render came out brighter, not darker: shadowed local lights shadowed their Lambert sum but not the specular, coat and (new) diffuse terms accumulated inside `pool_light`. `slot_term` now scales all of them; the old specular leak is gone too.
- Found: `pbr_gpu`'s quad faces away from its viewer, so that test checks the lobes at a degenerate `n.v`; `pbr_matrix_gpu` covers the view dependence.
