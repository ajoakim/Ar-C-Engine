# ADR-0131: Parallax occlusion mapping

Status: accepted (v1.23)

## Context

The village's cobbles and stone carry normal maps, which light the relief but never move it: at a grazing view the joints stay flat paint. The photographic sets already ship a height map, and `Material::height_texture` had been declared "for relief" since v1.9 without a reader.

## Decision

- The height map rides in the alpha channel of the occlusion-roughness-metallic map (`PbrMaterialDesc::orm`, 1 = high): no new binding, the mip chain already averages it, and a material with no height has alpha 1. `PbrMaterialDesc::parallax` is the relief depth in uv units (0 off; it needs `orm`); it is the `w` of the third row of the factor uniform.
- `main_pbr` builds the tangent frame from screen derivatives once (`pbr_frame`, shared with the normal-map perturbation), turns the unit view vector into tangent space and marches 16 layers (`POM_STEPS`) along it, reading the height with `textureSampleGrad` and the derivatives of the unshifted uv, then interpolates the hit between the last two layers. `v.n` is floored at 0.12 (`POM_MIN_COS`). The shifted uv feeds the base, normal and orm samples.
- CPU twin `engine_render::parallax_uv` (closure over the height, no GPU types); the same constants. Parity test `parallax_occlusion_mapping_matches_the_twin` in `engine-render-wgpu/tests/pbr_gpu.rs` renders a ramped height and base and checks the red of 3 x 25 pixels against the twin at 3 levels of 255 (the pass shares `lit_textured.wgsl`, already in the parity table through the lit-path rows; no new shader file).
- The village: `--pom <0..4>`, default 1, scales the per-surface depth (paving 0.03, rough stone 0.02, ashlar 0.015 photo uv units, about 5 cm at a 2 m repeat).

## Consequences

- No silhouette displacement: the edge of a flat quad stays straight; the effect is on the face.
- Shadows and SSR read the unshifted geometry; contact shadows of the relief are not cast.
- A height map of another size than the orm map is ignored (the village checks).
