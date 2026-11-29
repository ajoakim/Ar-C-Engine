# Quick: smooth shorelines and cloud stripes

Reports with screenshots: (A) at 104 m over a gentle beach the water's edge is a saw-tooth of 15 to
25 pixel teeth; (B) at 2218 km the cloud layer carries a regular grid of vertical bars and rows of
dashes, noticed after resizing the window; (C) the 96 km sunrise limb looks good and must not change.

Root causes found
- A: the land/water selector is one byte per vertex (0 or 255) interpolated and thresholded at one
  half, so the shore is the vertex lattice. Geometry is continuous (water flat at its level, land at
  the real height), it is not the cause.
- B: `fs_clouds` read the full-resolution depth texel through `vec2<i32>(uv * screen)`; the float
  round trip picks a neighbouring row or column at many window sizes (also 1080p), and the texel was
  unprojected with the half-pixel centre ray, so at a grazing angle the march end jumps by a pixel
  footprint (tens of km). Reproduced offscreen at fixed sizes (1000x656, 1300x756, 1000x700,
  1920x1080); not a resize bug as such, a resize only reaches those sizes.

Design
1. Shoreline field: per vertex a signed height above the level of the bordering water (lake level
   from the class layer, else sea level), normalised by a quarter of the vertex spacing, clamped,
   16 bits, 0.5 at the shore. High byte in colour A alpha, low byte in colour B alpha (was unused);
   same for the geomorph target. Payload v7 (+1 byte per vertex), v5 and v6 still decode. Fragment:
   thresholded with a one pixel wide `fwidth` ramp; albedo, normal and material id follow the
   coverage; wet ground band and a pale line on the water side fade with distance. Geometry is not
   changed (no LOD bound changes).
2. Cloud pass: integer texel `2 * ip`, unprojected with that texel's own centre, projected on the
   pixel ray.
3. Harness (`orbit_review.rs`): `ARC_ORBIT_SIZE`, `_ALT`, `_TOPO`, `_POSE`, `_SUFFIX`, `_RESIZE`,
   `_EACH`, `_CLOUDMAP`; coast poses; `Runtime::backend_mut`; example `--replay-path` can be
   combined with `--dataset`.

Tests: field encoding (sides kept, monotone, bounded, iso position, payload round trip); ignored GPU
tests for shoreline roughness (hex, cube) and cloud ripple at eight sizes fresh and after resizes.

Gates: fmt, clippy -D warnings, tests of the touched crates, `cargo test -p xtask --locked`,
`cargo deny check`, check-deps, check-canary, mesh ratio, strict descent (procedural and dataset).
