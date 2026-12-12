# ADR-0063: GLB models in the material lab and the assets convention

- Status: accepted (format unstable)
- Date: 2026-12-12
- Requirement/Phase: IMP-01 to IMP-04 / v1.9 Phase 48
- Related: ADR-0061, ADR-0062 (lab renderers), ADR-0060 (materials), ADR-0058 (scene file), ADR-0059 (asset ids)

## Context

The lab showed analytic spheres only. Models authored in Blender should be viewable with their glTF material through the same two renderers, with the same CPU/GPU parity, and the repository needed one place and one set of rules for authored assets.

## Decision

1. **A slot can hold a mesh (IMP-01).** A sheet gains `models: [None, Some((file: "x.glb", file_material: true))]` (parallel to `materials`, shorter lists mean spheres) and `models_dir` (relative to the sheet; default the repository's `assets/models`). The slot's mesh and material travel in `MaterialData` (`mesh: Option<Arc<LabMesh>>`), so `render_sheet` and `GpuSheet::new` keep their signatures. `load_sheet_slots` loads them; `load_sheet_materials` stays for sphere sheets. With `file_material` (the default) the glTF material is used and the named material is only a label; with `false`, or when the file has no material, the named material applies, so one mesh can wear any lab material.
2. **Import.** `import.rs` now also reads emissive, roughness and metallic factors, the normal, metallic-roughness and occlusion maps (TEXCOORD_0) and the `TANGENT` attribute, all within the existing limits and URI policy. `lab_mesh::load_model` bakes node transforms into one triangle soup, fits the bounding sphere (centre of the box, farthest vertex) to the unit sphere so the sheet camera frames it like a sphere, and maps the glTF material onto the lab model: roughness from the green and metallic from the blue channel of the metallic-roughness map (copied to red, which is where the lab reads maps), occlusion red, normal and albedo as is. Missing tangents are computed per vertex from positions, normals and UVs (`compute_tangents`, glTF convention: `w` is the handedness, `n x t * w` points to decreasing `v`); a test pins this against the tangents Blender writes (97 percent or more agree).
3. **Rendering.** Both renderers ray-cast the triangles (Moller-Trumbore, closest hit, both sides shaded) and then run the unchanged `shade`, which now takes a hit frame (`Geo`: normal, tangent, bitangent, uv, parallax scale) instead of a sphere point. The sphere path computes the same numbers as before (the existing goldens did not change). The GPU gets a sixth storage buffer with 36 words per triangle (3 vertices of position, normal, uv, tangent) and two words in the material record (triangle count, first word). CPU and GPU use the same operations in the same order: bit-identical on WARP, at most 1 level on Intel Arc.
4. **Errors (IMP-03).** `LabError::Model { file, source: ImportError }` (unsafe path, unreadable or malformed file) and `LabError::BadModel { file, reason }` (no triangles, more than 20 000, no extent); the CLI prints them like other lab errors and exits 1. Model paths use the importer's `check_uri` (plain relative path).
5. **Assets convention (IMP-02).** `assets/README.md` fixes the layout (`assets/models`, `assets/materials/<name>/`, `assets/blender`), lower-case naming, units (1 unit = 1 m, +Y up, transforms applied), the Blender export settings and licence rules. `assets/blender/make_lab_sample.py` builds the sample (`blender --background --python`) and `assets/models/rounded_cube.glb` (31 KiB) is checked in, so a missing Blender never breaks a build or a test. The starter materials stay in the extension (moving them would churn goldens and docs for no gain); `materials_dir` reaches any folder.
6. **Scene references (IMP-04).** A scene file lists assets as `AssetId` UUIDs (ADR-0058/0059), which are v5 hashes of the normalised key. The key of a lab model or material is its path below `assets/` (`models/rounded_cube.glb`, `materials/brick`): `lab_mesh::model_asset_id` and `material_asset_id` give the id, so a scene and a sheet that name the same file agree. Scene load still does not resolve ids (Phase 49).
7. **Golden.** `assets/sheets/model.sheet.ron` (sphere, sample with its own material, sample wearing `brick`) is in `gpu_lab.rs`: shared CPU golden, per-OS GPU goldens (Windows generated on WARP, Linux seeded from the CPU image like Phase 47).

## Alternatives Considered

- A rasterised mesh pass: different from the analytic path in silhouette and filtering, losing the parity-by-construction of ADR-0062.
- A BVH: not needed at the sizes a lab slot holds (the sample is under 1000 triangles); the cap is the guard.
- Per-triangle materials: a model with several materials is an assembly, not a material study; deferred.

## Consequences

- Brute-force intersection costs triangles x rays; 20 000 triangles on a large sheet is slow on the CPU and may hit device timeouts on the GPU.
- One material per slot (the first primitive's); no emissive map, alpha or glTF extensions; parallax on meshes is in uv units (`parallax_scale` is not a fraction of a radius there).
- Goldens depend on the sample GLB bytes; regenerating it with another Blender version may require regenerating goldens.
- Linux GPU golden for `model` is seeded from the CPU image until the CI update job regenerates it.

## Evidence

`tests/lab_model.rs` (import mapping, tangents against Blender, render, typed errors, override), `lab_mesh::tests`, `tests/gpu_lab.rs` (`model` scene: parity delta 0 on WARP and 1 on Arc, goldens). Pictures: `docs/images/material-sheet-model.png`.
