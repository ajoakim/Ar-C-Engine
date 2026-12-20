# Phase 154 verification

- Phase sweep on the aerial view (cells under 0.85 of the unshadowed value): phase 0 and up to 250000 give 0 percent; 450000 gives 57 percent, darkest cell 0.72.
- GPU test `cloud_shadows_darken_the_valley_at_the_default_sun_and_wind_moves_the_crowns` passes (ground darker with the window than without).
- Planet replay: 106 of 106 frames byte-identical to before, run on the final engine tree.
- Picture `cloud-shadow-off-on` viewed at full size: the shaded half is visibly darker over the town and the foreground; the hill and castle stay lit.
