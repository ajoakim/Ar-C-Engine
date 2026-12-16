# ADR-0126: Parallax occlusion mapping: still not done

Status: accepted (Phase 118)

## Context

v1.21 listed parallax occlusion mapping of the cobbles as "if time permits".

## Decision

Not built. The reasons of ADR-0119 stand: it needs a height slot in `PbrMaterialDesc`, a ray march in the lit fragment shader with its CPU twin and a parity test for every material variant, the shadow and depth passes agreeing with the displaced surface, and a new texture binding in every lit pipeline, in the engine core's lit path that the planetary extension and the lab also use. Depth of field, the cloud layer and the wet gloss took the milestone's time first.

## Consequences

Cobbles and roofs still read flat in silhouette; the photographic normal map and the crevice dirt are the only relief.
