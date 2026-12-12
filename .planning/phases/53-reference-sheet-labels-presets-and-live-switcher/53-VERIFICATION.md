# Phase 53 verification

| Requirement | Status | Evidence |
|---|---|---|
| SHT-01 | complete | `reference.sheet.ron`; `gpu_lab` reference parity on WARP (bit-identical) and Intel Arc (bound in ADR-0067); CPU golden |
| SHT-02 | complete | `lab_label` tests; `labels_only_touch_the_lower_part_of_each_cell`; labels composited by both renderers; default `Off`, existing goldens unchanged |
| SHT-03 | complete | `presets_replace_the_rig_and_reject_unknown_names`, `reference_sheet_is_nine_scans_under_the_rim_preset`; `--preset`; docs |
| SHT-04 | complete | `viewer_switches_preset_and_labels`; `docs/sdk-usage.md` names `--preset`, `--labels`, `lab.preset`, `lab.labels`, P, Enter |

Checks as in Phase 52 (`fmt`, `clippy -D warnings`, `cargo test --release -p conventional-3d`, `check-deps`, `docs_policy`), all exit 0. Images: `docs/images/material-sheet-reference.png`, `material-sheet-reference-overcast.png`. Limits: Linux and macOS GPU not run here; hardware parity measured on one adapter; no full-workspace run.
