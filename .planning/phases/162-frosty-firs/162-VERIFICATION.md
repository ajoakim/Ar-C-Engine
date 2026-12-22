# Phase 162 verification

- Root cause by single-switch measurement (CONTEXT table): needle roughness 0.7 reflects the sky at grazing angles. Aerial, fog, sky tint ruled out.
- Fix: `look::canopy` makes Leaf, Needle, CrownLeaf, CrownNeedle maps fully matt. Test `foliage_maps_are_fully_matt` passes.
- Pictures: hilltop, aerial, castle, vineyard, tower, stream, meadow viewed at full size; conifers green at every distance.
- Full workspace test run on the final tree: EXIT 0, 318 result lines ok, 0 failed.
