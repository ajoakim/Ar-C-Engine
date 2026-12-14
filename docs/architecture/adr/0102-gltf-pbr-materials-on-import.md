# ADR-0102: glTF PBR materials on import

Status: accepted (Phase 86, MAT-01..03)

## Context

The importer already read a glTF material's base colour, metallic and roughness factors, emissive factor and its normal, metallic-roughness and occlusion maps (Phase 36 and 47), but `upload_model` dropped everything except the base colour and its texture: every imported model looked like a diffuse surface, whatever the file said. The lit shader has had a PBR branch since Phase 64 (ADR-0080) that `create_pbr_material` feeds.

## Decision

`upload_model` and `upload_registered` build engine PBR materials for the materials that have PBR content.

- **Which materials.** `material_pbr::needs_pbr`: any normal, metallic-roughness or occlusion map, a roughness or metallic factor other than glTF's default 1, or a non-zero emissive factor. A material with a base colour (and texture) only stays on the plain textured path exactly as before, so the checked-in fixture and every existing import render as they did. The glTF default (metallic 1, roughness 1) with nothing else would be a fully rough metal, which is black without an environment and almost never what a base-colour-only file means.
- **Repacking.** glTF stores occlusion in R of one texture and roughness (G) and metallic (B) in another; the engine reads one map (R occlusion, G roughness, B metallic). `repack_orm` builds it: the result has the larger width and larger height of the two, the smaller map is resampled bilinearly, a missing occlusion map is white and a missing metallic-roughness map is white so the factors alone decide. Maps are uploaded as linear, mipped, anisotropic (ADR-0080); the base colour map is sRGB; a material without a base map gets a 1 x 1 white one and `Material::base_color` carries the factor.
- **Factors.** Roughness, metallic, normal scale (as the normal strength, negative values clamp to 0) and the emissive factor go to `PbrMaterialDesc`; the occlusion strength is 1 (the importer does not read glTF's occlusion strength).
- **Emissive.** `PbrMaterialDesc::emissive` (linear, at least 0) is added to the shaded colour before the fog; the factor times `KHR_materials_emissive_strength` is what the importer returns (the gltf feature is enabled; it adds no dependency). The GPU adds it in `main_pbr`; the CPU twin adds it to `pbr_shade_ibl` and `ibl_gpu` checks it against the GPU. It is not scaled by exposure, occlusion or shadow: it is a colour that glows.
- **Texture memory.** Each PBR material uploads its own copies of its maps, so two materials that share a texture hold it twice; plain-path textures are uploaded once and only when a plain material samples them.
- **Tests.** Unit tests for the repack (channel positions, missing maps, mixed sizes) and `needs_pbr`; `tests/gpu_materials.rs` imports an in-memory glTF with all four maps and an emissive factor, checks the imported fields, and draws it: the picture equals the one built by handing the same maps to `create_pbr_material` (0 channels differ by more than 2) and differs from the same file with flat maps. It runs on the hardware and the software adapters. `docs/images/gltf-pbr-cube.png`.

## Not done

- **Alpha modes.** `alphaMode: MASK` (cut-out) is not supported: the lit shader has no `discard` and the shadow and depth passes would need the same cut-out; the cube draws opaque. `BLEND` works through the base colour alpha and the weighted-blended transparency pass (`SceneState::oit`, off by default). Double-sided materials draw single-sided (the lit pass culls back faces).
- **Emissive texture**, `KHR_texture_transform`, a texture coordinate set other than 0 (the map is ignored), `KHR_materials_clearcoat`, `_transmission`, `_ior`, `_specular`, vertex colours and glTF's occlusion strength.
- Sharing the maps of materials that reference one texture.

## Consequences

Importing a PBR model needs a backend that implements `create_pbr_material`: the GPU backend does, and so does the null backend (it records the material and draws nothing), so headless runs of PBR files keep working (`tests/pbr_import_headless.rs`). Materials with maps now cost four textures and mip chains each.
