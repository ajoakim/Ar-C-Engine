# Phase 58 verification

| Requirement | Status | Evidence |
|---|---|---|
| PHY-01 | complete | `tests/deps_only.rs`; `cargo xtask check-deps` OK (25 packages); ADR-0073 accepted |
| PHY-02 | complete | `same_input_sequence_gives_a_bit_identical_hash`, `golden_hash_after_1000_steps`, `timeline_drives_the_world_and_caps_the_step_count` |
| PHY-03 | complete | `free_fall_matches_closed_form_within_the_stated_bound`, `torque_free_spin_matches_closed_form`, `free_box_conserves_angular_momentum_magnitude` |
| PHY-04 | complete | `DebugDraw`; `docs/images/physics/falling_ball_sheet.png` inspected; `physics-demo/tests/frames.rs` |

Gate (exit 0): `cargo fmt --all -- --check`; `cargo clippy -p physics-core -p physics-demo -p xtask --all-targets --locked -- -D warnings`; `cargo test -p physics-core -p physics-demo -p xtask --locked`; `cargo xtask check-deps`.

Limits: the golden hash is verified on Windows x86-64 only; Linux and macOS are for CI. Workspace-wide clippy and tests not rerun (disk; the only edit to existing crates is the glam `serde` feature).
