# Phase 46 Verification

| Req | Evidence | Status |
|-----|----------|--------|
| LAB-01 | `lab::tests::sheets_parse_and_reject_bad_input`, `starter_sheet_file_loads_with_all_materials` | passed |
| LAB-02 | `sphere_is_lit_on_black_and_deterministic`, `metal_and_roughness_change_the_picture`, `height_map_gives_relief`, `atan2_is_close`, `srgb_table_matches_the_curve`; only `+ - * /`, `sqrt`, `floor` used | passed |
| LAB-03 | `material_lab` run with no window or adapter; `docs/images/material-sheet-starter.png` viewed | passed |
| LAB-04 | `--sheet`, `--material` render; unknown material exit 1, missing flags exit 2 (run by hand) | passed |
| LAB-05 | code in `extensions/conventional-3d`; `cargo xtask check-deps`; flags in `docs/sdk-usage.md` (docs_policy) | passed |

Gates (phases 45 and 46): `cargo fmt`, `cargo clippy -D warnings` on the touched crates, per-crate tests for engine-render, engine-sdk, conventional-3d (non-GPU), xtask docs_policy, `cargo xtask check-deps`. Workspace-wide tests not run (disk).
