# Phase 57 verification

| Requirement | Status | Evidence |
|---|---|---|
| REG-01 | complete | `visual_gate_software_adapter_matches_the_reference_golden` (WARP: max 1 level, mean 6e-5), `visual_gate_catches_visible_changes` (nine sheet changes and a GPU change all rejected; unchanged CPU image equals the golden) |
| REG-02 | complete | `scripts/update-lab-goldens.sh`, `update_goldens_and_write_the_contact_sheet`; run twice, goldens byte-identical, contact sheet read; `docs/visual-regression-gate.md`; CI update step |
| REG-03 | complete | gate below; planning files updated; ADR-0072 |

Full gate (all exit 0): `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo run --locked -p xtask -- check-deps` (23 workspace packages); `cargo test --locked -p xtask` (including `docs_policy`, 22 tests); `cargo test --release -p conventional-3d` (all targets: 47 unit tests, `gpu_lab` 14, `lab_relief` 8, `lab_fidelity`, `lab_reference`, `lab_perf`, `lab_live`, others); `Cargo.lock` unchanged.

Limits: no full-workspace test run and no slow planetary suites (disk); Linux and macOS not run, so the lavapipe result of the gate and the Linux lab goldens of the bilinear scenes (never regenerated, ADR-0068) are for CI to confirm; hardware parity on one adapter; the gate in a debug CI build renders ten 480 x 480 sheets on the CPU, time unmeasured.
