# Phase 50 Verification

| Req | Evidence | Status |
|-----|----------|--------|
| HOT-01 | `tests/shader_reload_gpu.rs` (unlit, lit, HDR: valid edit, syntax error, wgpu error, recovery) on the default adapter and `ARC_SOFTWARE=1` (WARP); `shader_reload::tests::reload_swaps_on_success_and_keeps_the_old_pipeline_on_failure` now also runs on software, with an include-file case | passed |
| HOT-02 | not started | deferred (optional; platform has no text input, see ADR-0065 decision 6) |
| HOT-03 | `ARC_SHADER_RELOAD` list form and API documented in sdk-usage; `lab_live::shader_edits_reach_the_live_lab_and_bad_ones_are_listed` runs watcher to window title in the live lab | passed |

Gates: `cargo fmt --all`; `cargo clippy` on the touched crates with `-D warnings`; per-crate tests of engine-assets, engine-world, engine-render-wgpu, engine-sdk, conventional-3d; `cargo test -p xtask`; `cargo xtask check-deps`. Workspace-wide tests not run (disk).
