# Phase 52 verification

| Requirement | Status | Evidence |
|---|---|---|
| TEX-01 | complete | `material_import.rs` and its unit tests; `import_material` run on nine real packs |
| TEX-02 | complete | caps and `--size` tests (`caps_and_downscale_give_typed_errors`, 2K test); loader `MaterialTooLarge`; limits in `docs/sdk-usage.md` |
| TEX-03 | complete | `source.ron` per folder, `MaterialData::source`, `tests/material_sources.rs`, `assets/materials/README.md`, `assets/README.md` |
| TEX-04 | complete (512 px, not 1K) | nine ambientCG packs fetched by curl, 13.5 MB checked in; licence confirmed at https://docs.ambientcg.com/license/ |
| TEX-05 | complete | `docs/sdk-usage.md`, ADR-0066, `docs_policy` passes |

Checks: `cargo fmt --all -- --check`, `cargo clippy --release -p conventional-3d --all-targets -- -D warnings`, `cargo test --release -p conventional-3d`, `cargo xtask check-deps`, `cargo test -p xtask --test docs_policy`: exit 0. Images: `docs/images/material-sheet-reference.png`. Limits: `Cargo.lock` unchanged (no dependency added); no full-workspace run (disk).
