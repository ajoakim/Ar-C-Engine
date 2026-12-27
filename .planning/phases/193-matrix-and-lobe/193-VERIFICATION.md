# Phase 193 verification

- `cargo test -p conventional-3d --lib` (furnace, `fit_matches_a_numerical_integral`, sheets), `--test lab_matrix`, `--test gpu_lab` with `ARC_REQUIRE_ADAPTER=1` (matrix and all parity on WARP and the Arc; goldens).
- Visual: `docs/images/material-sheet-matrix.png` (CPU) and the GPU render looked at; peak and lit-area numbers by column printed and matched to the physics.
