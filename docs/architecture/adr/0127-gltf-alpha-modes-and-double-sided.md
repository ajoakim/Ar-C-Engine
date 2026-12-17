# ADR-0127: glTF alpha modes and double-sided materials

Status: accepted (v1.22, model viewer)

## Context

The glTF importer ignored `alphaMode`, `alphaCutoff` and `doubleSided`. An external model therefore drew masked foliage and fences as solid cards, blended glass as opaque or as a blend only when the base colour factor alpha was below 1 (the transparent pass is chosen from that factor alone), and culled the back faces of thin double-sided shells. The viewer (`village --model`) exists to judge the renderer on models it was not tuned for, so these were gaps of the renderer, not of any one file.

## Decision

- `ImportedMaterial` carries `alpha_mode` (`Opaque`, `Mask(cutoff)`, `Blend`) and `double_sided`.
- Mask: the cutoff travels in the spare slot of the PBR factor uniform (`PbrMaterialDesc::alpha_cutoff`, 0 = no test) and `lit_textured.wgsl` discards a fragment whose base-colour alpha is below it, after the last derivative use. A masked material therefore always takes the PBR path. The factor alpha folds into the cutoff (`material_pbr::alpha_setup`) so a masked draw is never routed to the transparent pass. CPU twin: `engine_render::alpha_test_passes`; GPU check: `conventional-3d/tests/gpu_alpha.rs`.
- Blend: `Material::alpha_blend` becomes `DrawCommand::blend`, and the runtime sends a draw to the weighted OIT pass when `base_color[3] < 1` or `blend` is set (the alpha of a map is not known on the CPU). Opaque forces the factor alpha to 1.
- Double sided: `Material::double_sided` selects a cull-free twin of each lit pipeline (`PipelineDesc::double_sided`, `PipelineSet::insert_two_sided`), built by the runtime the first time a double-sided material is added, so scenes without one pay nothing. The fragment shader flips the normal of a back face (`front_facing`); CPU twin `engine_render::two_sided_normal`. Single-sided pipelines cull back faces, so they always see a front face and render as before.
- `TEXCOORD_1` and `KHR_materials_specular` are not imported (the vertex has one UV set; the specular lobe is the PBR path's fixed dielectric reflectance).

## Consequences

- Cut-out materials do not cut the shadow: the shadow pass samples no texture, so a masked card casts a solid shadow. A shadow alpha test needs the base-colour map bound in the shadow pipeline.
- Weighted blended OIT mixes overlapping layers by a depth weight, so a model whose every material is `BLEND` with an opaque map (some exporters write `BLEND` whenever the alpha socket is linked) shows its layers averaged and washes out. The file should say `OPAQUE` or `MASK`; the importer does not second-guess it.
- Without the HDR post chain or with `scene.oit.enabled` off, blended draws are drawn opaque, as a factor alpha below 1 always was.
- Double-sided draws on the morph colour layout are cull-free but not normal-flipped (that layout has its own fragment entry point).
- `village --model-metallic <0..1>` and `--model-exposure <stops>` let a bare model be judged fairly (glTF's default metallic factor is 1, which an exporter that omits it turns into a mirror); the viewer's ground is 18 percent grey.
