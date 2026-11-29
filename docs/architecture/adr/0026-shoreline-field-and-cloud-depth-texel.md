# ADR-0026: Shoreline field per vertex and the cloud pass depth texel

- Status: proposed (until the user has flown it)
- Date: 2026-11-29
- Requirement/Phase: quick task 16 (follow-up of Phase 14 plan 05b and Phase 15 plan 05)

## Context

Two defects were reported with screenshots.

1. Shores were a saw-tooth staircase of 15 to 25 pixels per tooth at 100 m altitude. The land/water selector was one byte per vertex (255 water, 0 land) interpolated across each triangle and thresholded at one half: the shore was the lattice of the mesh vertices, not the coast. The geometry is not the cause: water vertices are flat at the water level and land vertices carry the real height, so the surface is continuous.
2. The cloud layer showed a regular grid of vertical bars and rows of dashes at some window sizes (for example 1000x656, 1300x756 and, less visibly, 1920x1080). The half-resolution cloud pass read the full-resolution depth texel with `vec2<i32>(uv * screen)`, a float round trip that lands on the neighbouring row or column for many sizes, and unprojected it with the half-pixel centre ray. At a grazing angle one texel moves the surface distance by tens of kilometres, the march end jumped with it and whole rows or columns lost or kept their cloud. It was not a resize bug: a fresh window at such a size shows it, and a resize only reaches those sizes.

## Decision

1. **Shoreline field.** Each dataset vertex carries a 16-bit value, 0.5 at the shore, water above: the signed height of the surface read at the vertex above or below the level of the water it borders (the lake's level from the water class layer, else sea level), divided by a quarter of the vertex spacing and clamped to plus or minus one, plus a guarantee that a vertex stays on its own side. The high byte rides in colour A's alpha (where the mask was) and the low byte in colour B's alpha (previously unused); the geomorph target does the same. The vertex shader mixes the two as before and the fragment shader thresholds the interpolated field with a one pixel wide ramp (`fwidth`), so the shore is the iso-line of the data inside each triangle, smooth at every scale, anti-aliased, and the albedo, the normal and the material id follow the coverage. A wet-ground band on the land side and a thin pale line on the sea side fade out with the distance. Old payloads (mask 0 or 255, low byte 0) decode to the former binary behaviour; the payload gains version 7 (one byte per vertex). Packs without the water sidecar use the same field from the height rule; procedural planets do not use the colour layout and are untouched.
2. **Geometry is unchanged**, so no LOD bound changes. The drawn shore can sit up to `h d / (h + d)` above the water level on a slope (`h` the land vertex height, `d` the depth of the water vertex, both clamped to a quarter of the spacing): about a centimetre per metre of slope across a cell, never more than an eighth of the vertex spacing, a few metres at 100 m spacing on a cliff.
3. **Cloud depth texel.** The cloud pass takes the texel `2 * ip` of its footprint with integer arithmetic, unprojects it with that texel's own centre and projects the surface point on the pixel ray. The result is a function of the pixel only, smooth, and the same at every window size.

## Consequences

- No new cost to speak of: one extra `fwidth` and a few ALU operations per land and water fragment; the cloud pass reads the same single depth texel.
- Where the data has no information (a flat lake without bathymetry) the field is constant at both vertices and the shore is the midpoint of the edge, as before.
- Steep coasts: both vertex values saturate and the shore is the midpoint of the lattice edge, as before; the faceted slope under it is the mesh's own.
- Tests: field encoding properties (sides, monotone, bounded, iso-line position, payload round trip), a shoreline roughness measure at 300 m and an ignored GPU test that renders the orbit pose at eight window sizes, fresh and after live resizes, and bounds the row and column ripple of the clouds.
