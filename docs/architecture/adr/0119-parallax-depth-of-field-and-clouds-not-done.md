# ADR-0119: Parallax occlusion, depth of field and the cloud layer: judged out of reach in v1.20

Status: accepted (Phase 110)

## Context

v1.20 asked, if feasible, for parallax occlusion mapping of the cobbles and for depth of field.

## Decision

Neither was built.

- Parallax occlusion needs a height slot in `PbrMaterialDesc`, a ray-march in the lit fragment shader (with its CPU twin, a GPU parity test for every material variant, and the shadow and depth passes agreeing with the displaced surface, or the cobbles shadow themselves wrongly), and a new texture binding in every lit pipeline. It touches the engine core's lit path, which the planetary extension and the lab also use, for one surface of one app. The cobbles keep the photographic normal map; the height maps of the sets still only drive the crevice blend.
- Depth of field needs the depth buffer inside the finishing chain and a gather blur sized by the circle of confusion: a new pass with its own targets (ADR-0115 already recorded this).
- The cloud layer of the atmosphere (`CloudSettings::earth_like`, on above 6 degrees of sun) draws nothing in the village at any coverage the validator allows (2). The cover map is mapped on the planet with its pole along world Y and the village camera stands at that pole (the planet centre is straight below it), so the sky above it is a latitude band with no structure; a likely cause, not confirmed. Fixing it needs an engine change to orient the planet or the map, not village code.

## Consequences

Cobbles and roofs read flat in silhouette, shots have no focal blur, and the noon pictures have a clear blue sky without the white clouds of the references. All three are in the audit and `docs/limitations.md`.
