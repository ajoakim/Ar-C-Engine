# ADR-0142: Cloud shadows on the ground, a ragged crag, contour vine chains

Status: accepted (v1.29)

## Context

v1.28 left the village without cloud shadows (its forward lit shader has no cloud mask), the crag's earth bands stepping at the 1.5 m triangle size and its boulders alike, and the vineyard with one row per terrace and the west terraces empty.

## Decision

- Cloud shadows: a new frame-graph pass `cloud-shadow` (before the scene) renders an R8 mask, 256 x 256, an orthographic window `CloudSettings::ground_shadow_km` across, looking along the sun in the camera-relative frame. Each texel marches the sun ray through the cumulus layer (`cloud_ground_shadow` in `clouds.wgsl`, the same density function as the sky, 4 + 16 samples without detail) and the altocumulus upper deck. The lit shader (`lit_textured.wgsl`, bindings 12 and 13) multiplies the sun term of `main_pbr` and `main_lit` by `0.18 + 0.82 * exp(-0.5 * tau)`; outside the window the factor fades to 1. The shared maths is `cloud_shadow.wgsl` (embedded verbatim in the lit shader, a test checks it) with CPU twins in `engine-render::atmosphere` and a `CORE_KERNEL_PARITY` row (worst difference 9.5e-7). The window uniform is zero when the field is 0 (default): the pass is removed from the graph and the lit shader reads 1. The village sets 6 km (`--cloud-shadow <km 0..20>`). The planetary `fs_color` path is untouched; a replayed flight is byte-identical before and after.
- Crag: the terrain bucket is chosen by `castle_rock` plus a 1.7 m noise term, so the earth and grass borders are ragged patches and not triangle steps. `kit::boulder` has three shape classes (squat, flat slab, tall outcrop).
- Vineyard: `vine_rows` walks chains of 2.5 m pieces along the contour of one tread (re-seated on the tread height at each step, so rows curve with the hill), up to several rows 1.7 m apart per tread, seeded on three sections; the vineyard mask reaches x = -46 so the west terraces are planted.

## Consequences

- The shadow is a window, not the whole valley, and has no detail erosion; at the village's default sun azimuth (157) the sun ray crosses little cloud so the effect is weak there; it shows at azimuths near 60 to 100 (see `cloud-shadow-off-on.png`).
- The crag still has no rock texture or normal map: its face is the smooth castle stone at the 2 m UV. Not done this milestone.
- The vineyard is about 3 times the triangle count of v1.28 (2.5 m pieces, more rows).
