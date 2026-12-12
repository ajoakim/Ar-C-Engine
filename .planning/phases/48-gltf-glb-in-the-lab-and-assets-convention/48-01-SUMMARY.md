# 48-01 Summary

Shipped:
- Lab slots hold GLB meshes: sheet fields `models: [Some((file, file_material))]` and `models_dir`, `load_sheet_slots`, `lab_mesh` (normalised triangle soup, computed tangents when missing, glTF material to lab material), CPU triangle ray-cast and the same in `lab_pbr.wgsl` (sixth storage buffer). Sphere output byte-identical to before (old goldens untouched).
- Importer now reads roughness, metallic, emissive, normal, metallic-roughness and occlusion maps and `TANGENT`.
- Parity on `model.sheet.ron` (sphere, sample with its own material, sample wearing brick): delta 0 on WARP, 1 level on Intel Arc. Goldens: shared CPU, Windows GPU (generated), Linux GPU (seeded from the CPU image).
- `assets/README.md` (layout, naming, units, Blender export settings, textures, licences), `assets/blender/make_lab_sample.py` run with Blender 5.3.1 to produce `assets/models/rounded_cube.glb` (31 KiB).
- Typed `LabError::Model` and `BadModel`, shown by the CLI (exit 1); asset ids `model_asset_id` and `material_asset_id` shared with scene files.
- ADR-0063, sdk-usage, `docs/images/material-sheet-model.png`.

Gaps: brute-force intersection (20 000 triangle cap, no BVH); one material per slot; no emissive map or alpha; no `--models` flag; scene ids are not resolved against files yet (Phase 49); starter materials not moved to top-level `assets/materials`; Linux GPU golden seeded not generated; the sample GLB bytes depend on the Blender version.
