# ADR-0128: Alpha-masked shadow casters

Status: accepted (v1.22)

## Context

The cascade and local-light shadow passes were depth-only with a position-only vertex stage, so a glTF `MASK` material (foliage, fences, lace) cast the shadow of its whole card although the lit pass discarded the transparent texels (ADR-0127). The shadow of a cut-out must have the cut-out's shape.

## Decision

- `shadow_mask.wgsl` is a second depth-only module with a fragment stage: it samples the base-colour map with the PBR sampler, multiplies by the draw's factor alpha (the same product the lit shader tests) and discards below `pbr.c.z`, the cutoff of the material. CPU twin: `engine_render::alpha_test_passes`; GPU check: `conventional-3d/tests/gpu_alpha.rs` (a masked quad over a ground plane, plain draw and instance bucket, with a solid twin as control).
- `CasterKind::Masked` and `MaskedInstanced` use the material bind group (group 2, the lit layout) and for buckets the batch uniform (group 1) and the instance models (group 3). A draw takes them when its texture is a PBR material whose `alpha_cutoff` is above 0 (`GpuTexture::alpha_cutoff`); every other caster keeps the position-only pipelines, so scenes without a mask pay nothing.
- One path serves the cascades and the local light atlas (`draw_casters`).

## Consequences

- Casters on the morph layouts do not sample the map (their vertex layouts carry a second UV set the mask shader does not read) and still cast solid shadows.
- Contact shadows read the scene depth and so follow the lit pass's discard already.
- The shadow texture fetch uses implicit derivatives, so the mip of the map is chosen from the light's view of the card (a minified map reads a blurred alpha near the cutoff edge, as the lit pass does from the camera).
