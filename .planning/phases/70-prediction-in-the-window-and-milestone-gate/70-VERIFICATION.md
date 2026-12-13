# Phase 70 verification

- PVW-01: `docs/images/physics/pool/predict_straight.png`, `predict_cut.png`, `predict_bank.png`, `predict_spin.png` inspected; `tests/live.rs::predicted_paths_are_drawn_for_a_straight_hit_a_cut_a_bank_and_spin`.
- PVW-02: `tests/live.rs::the_prediction_in_the_window_is_the_shot_that_is_then_played` (F hides, X switches the depth and restarts, 200 frames later the depth-1 prediction is complete with one leg and one event); `pool_demo --predict` parsed in `examples/pool_demo.rs` (values above 2 are a usage error); `docs_policy` passes with `--predict`, `F` and `X` documented.
- PVW-03: pictures above; power pictures `power_065.png`, `power_100.png`.
- PVW-04: same test, bit for bit.
- GAT-06: ADR-0084 to ADR-0086 accepted; `tests/replay.rs` and `tests/pool_gate.rs` unchanged and green (goldens and traces untouched); `scripts/update-physics-goldens.sh` not run; fmt, clippy -D warnings (physics-core, physics-demo, all targets), `cargo xtask check-deps`, `docs_policy` green; per-crate tests of physics-core and physics-demo green in release.
