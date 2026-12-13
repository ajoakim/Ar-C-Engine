# Phase 56 verification

| Requirement | Status | Evidence |
|---|---|---|
| DSP-01 | complete | `lab_relief`: `self_shadow_darkens_a_relief_and_does_nothing_without_depth`, `deep_parallax_differs_from_the_standard_search`; GPU parity `relief-deep-shadow`, `relief-displace`, `model-displace-shadow` (WARP and Arc at most 1 level) |
| DSP-02 | complete | `displacement_changes_the_silhouette`; GPU parity `relief-displace`, `reference-shipped`; negative controls in `comparison_fails_on_small_differences`; cap 0.25 radii, cost in ADR-0071 |
| DSP-03 | complete | `defaults_leave_everything_as_before_and_materials_may_choose`, `a_material_choice_beats_the_sheet`; unchanged CPU goldens for starter, relief, model; flags and variables in `docs/sdk-usage.md` |

Checks: `cargo fmt --all -- --check`, `cargo clippy --release -p conventional-3d --all-targets -- -D warnings`, `cargo test --release -p conventional-3d`, `cargo test -p xtask --test docs_policy`, all exit 0. Limits: Linux and macOS not run; hardware parity on one adapter; the hardware pixel at 13 levels is a documented noise-floor case, not a loosened bound hiding a bug (same pixel flips on the CPU alone).
