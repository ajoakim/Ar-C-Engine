# Phase 48 Verification

| Req | Evidence | Status |
|-----|----------|--------|
| IMP-01 | `lab_model::sample_glb_maps_onto_the_lab_material`, `a_model_slot_renders_something_other_than_the_sphere`, `named_material_overrides_the_file_material`; `gpu_lab` `model` scene parity (WARP delta 0, Arc delta 1); `docs/images/material-sheet-model.png` and the GPU PNG viewed | passed |
| IMP-02 | `assets/README.md` (layout, export settings, naming, units, textures, licences); `assets/blender/make_lab_sample.py` run headless with Blender 5.3.1 | passed |
| IMP-03 | sample GLB in `model.sheet.ron`, goldens `tests/golden/{cpu,windows,linux}/model.png`; `import_errors_are_typed_and_name_the_file`, `a_garbage_file_is_a_gltf_error_not_a_panic`; CLI run with an escaping path prints the typed error and exits 1 | passed (Linux golden seeded) |
| IMP-04 | `lab_mesh::tests::asset_ids_come_from_the_path_below_assets`; ADR-0063 decision 6 | passed (ids only; resolution is Phase 49) |

Gates: `cargo fmt -p conventional-3d`; `cargo clippy -p conventional-3d --all-targets -- -D warnings`; `cargo test -p conventional-3d` (all targets, including `gpu_lab` with `ARC_REQUIRE_GOLDENS=1`); `cargo test -p xtask` (docs_policy); `cargo xtask check-deps`. Workspace-wide tests not run (disk).
