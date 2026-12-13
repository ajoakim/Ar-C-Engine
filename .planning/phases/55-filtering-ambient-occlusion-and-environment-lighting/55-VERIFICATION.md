# Phase 55 verification

| Requirement | Status | Evidence |
|---|---|---|
| FID-01 | complete | `mips_remove_the_aliasing_of_a_2k_map_on_a_small_sphere` (71 to 0 levels), `lab_mips` unit tests (sRGB-correct, odd sizes), GPU parity `relief-trilinear`, `model-trilinear-daylight` |
| FID-02 | complete | `ao_map_and_its_switch` (switch ignores the map, with and without an environment) |
| FID-03 | complete | `lab_env` unit tests (cube mapping round trip, built environments), GPU parity `relief-studio`, `reference-trilinear-*`; no `powi`, `log2` or `pow` in the twin |
| FID-04 | complete | defaults `Off` and `Bilinear` (`sheet_fields_parse_and_default`), unchanged CPU goldens for starter, relief and model, `--environment`, `--filter`, `lab.environment`, `lab.filter` in `docs/sdk-usage.md`; ADR-0070 names the approximation and limits |

Checks: `cargo fmt --all -- --check`, `cargo clippy --release -p conventional-3d --all-targets -- -D warnings`, `cargo test --release -p conventional-3d`, `cargo xtask check-deps`, `cargo test -p xtask --test docs_policy`, all exit 0. Limits: no full-workspace test run (disk); Linux and macOS not run; hardware parity on one adapter.
