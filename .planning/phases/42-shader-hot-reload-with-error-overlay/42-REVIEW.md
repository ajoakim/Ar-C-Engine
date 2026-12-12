# Phase 42 review: Shader hot reload with error overlay

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-render-wgpu/src/shader_reload.rs, compute.rs, backend.rs, tests/shader_reload_gpu.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 42-B1 | bug | shader_reload.rs ShaderReload::step | If a file's first edit failed, the 'last good text' was never recorded, so the fixing edit was matched against the bad text, matched no pipeline (Ok(0) read as success) and every later edit missed until restart. | Failed edits now record the pre-edit text; step split into match_key and record; tests fix_after_a_bad_first_edit_is_matched_against_the_last_good_text and (GPU, end to end) first_edit_bad_then_fixed_reloads | fixed |
| 42-W1 | warning | compute.rs KernelCache::reload_matching | Stopped at the first error after earlier kernels had already swapped, leaving kernels sharing a file on mixed sources. | Build every pipeline first, swap only when all succeed (Kernel::prepare and commit); test shared_include_reload_is_all_or_nothing (with 8 good kernels and one failing the old code fails it with high probability, not deterministically, because kernel order is a hash order) | fixed |
| 42-I1 | info | compute.rs Kernel prepare | pollster::block_on on the error scope pop runs on the render thread; a hang was suspected but not shown (no_wait_guard allows it and GPU tests pass on WARP and hardware). | none | left (unverified suspicion) |
| 42-I2 | info | shader_reload.rs ShaderWatcher | A half-written file with unchanged mtime and length is not re-read; non-UTF-8 and oversized shader files are skipped silently; a missing watch directory is not reported. | none | left |

## Examined and found clean

Locks use PoisonError::into_inner; no watcher thread so no race; validate_wgsl gives line information without a device.

## Not examined

The reviewer did not compile or run anything. See Gaps in 42-VALIDATION.md for what the tests do not cover.
