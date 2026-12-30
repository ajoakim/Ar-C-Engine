# ADR-0176: crater bowls meet the rim with zero slope; airless bounce floor

Status: accepted

Symptom: at the near-surface review pose a generated world showed a hard diagonal tone step across smooth
terrain, a pitch-black crater wall with a saw-toothed edge, and no cell or LOD boundary under the line.

Cause: the crater bowl was the parabola `-depth * (1 - t^2)` cut off at the crater radius (`t = 1`). Its slope
there is `2 * depth_ratio * k` (0.08 to 0.4, 5 to 22 degrees) and the rim term does not cancel it, so every
crater had a slope step on a circle. Under a low sun that is a visible N.L step (the line inverts when the sun
azimuth flips and vanishes under an overhead sun, so it is lighting, not albedo; the palette column varies by
under 0.01 across it, the debug-cell render shows no cell edge there, and `ARC_GEN_NOMORPH` does not change it).
The saw-tooth was the interpolated vertex normal crossing N.L = 0 along the same crease.

Decision:
- the bowl is `-depth * (1 - t^2)^2`: zero slope at the rim, steepest slope `1.54 * depth_ratio * k` (below the
  old `2 x`, so `residual_bound_m` still holds). Heights of every crater world (rocky airless, desert, ice)
  change; the non-generated planet has no craters and is unchanged. The rocky and desert CPU and image goldens
  were regenerated for this intended change.
- airless worlds get a small ground-bounce ambient (`AIRLESS_BOUNCE`, 0.05 of the sun on a white surface) that
  fades in over the first 12 degrees of sun elevation at the camera and is zero with the sun down, so the night
  side and the terminator stay black. App-side light setting only, no shader change.

Not done: the world-space regolith detail layer (albedo and normal grain with a distance fade). Palette cells
carry no world-fixed anchor (only the colour layout does), so it needs either per-vertex colours for generated
worlds (to reuse the colour layout detail) or a new anchor in the palette vertex or draw data, plus a CPU twin
and a parity entry.
