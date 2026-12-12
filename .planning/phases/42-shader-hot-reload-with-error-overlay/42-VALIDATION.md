---
phase: 42
name: Shader hot reload with error overlay
validated: 2026-12-12
status: validated
---

# Phase 42 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| SHD-01 | shader_reload::tests syntax_error_names_the_line, type_error_is_a_validation_error, valid_source_passes_without_a_device | verified |
| SHD-02 | shader_reload::tests reload_swaps_on_success_and_keeps_the_old_pipeline_on_failure, shared_include_reload_is_all_or_nothing; tests/shader_reload_gpu.rs (render pipelines, Phase 50) including first_edit_bad_then_fixed_reloads; all ran on this machine's adapter (the adapter kind was not recorded) | verified on one adapter; software-adapter run not separately confirmed |
| SHD-03 | shader_reload::tests edit_is_reported_once_and_identical_rewrite_is_not, unset_env_gives_no_watcher; notes via RenderBackend::shader_notes | verified; watcher-to-overlay exercised in the live lab in Phase 50 |

## Gaps

Overlay shows only the first lines of an error. Kernels and the table render pipelines reload; other render pipelines need a restart (ADR-0065).

Review findings and their fixes: 42-REVIEW.md.
