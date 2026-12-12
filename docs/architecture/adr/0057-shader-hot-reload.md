# ADR-0057: Shader hot reload with an error overlay

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: SHD-01 to SHD-03 / v1.8 Phase 42 (backlog 999.26)
- Related: ADR-0018 (read-only overlay), ADR-0028 (compute kernels), ADR-0056, `.planning/research/engine-architecture-review.md` section 4.1

## Context

Shaders are `include_str!` WGSL compiled at start-up; every edit needed a rebuild and restart, and a broken shader at pipeline creation surfaced as a wgpu validation panic.

## Decision

1. **Validation without a GPU.** `validate_wgsl` runs the naga WGSL front end and validator and returns naga's rendered message with line and column. `naga` is added as a direct dependency of `engine-render-wgpu` only (`wgsl-in`, the version wgpu already resolves).
2. **Swap with fallback.** `Kernel` keeps its pipeline and current source behind a mutex. `Kernel::reload` validates with naga, then builds module and pipeline inside a wgpu validation error scope; the pipeline is replaced only if both pass. Any failure keeps the previous pipeline and returns the text. No panic path.
3. **Opt-in watch.** `ARC_SHADER_RELOAD=1` (shader directory `crates/engine-render-wgpu/src/shaders` relative to the working directory) or `ARC_SHADER_RELOAD=<dir>`. The backend scans `*.wgsl` modified time and length every 30 submitted frames (a frame counter, no clock, no dependency). Unset: no watcher, no filesystem access, embedded sources as before, goldens unchanged.
4. **Matching by source.** A changed file reloads the kernels whose current source equals the file's last good text (baseline read when the watch starts), so no naming convention is needed and kernels built from concatenated files never match by accident.
5. **Surface.** Latest error per file is logged (`tracing::error!`), kept until a good edit, and exposed through `RenderBackend::shader_notes()` (default empty), copied each frame to `SceneState::shader_notes`; apps add the lines with `DiagnosticsSnapshot::note`. `BackendTimings` stays `Copy`; `engine-render` gains no GPU type.

## Amendment (Phase 50, ADR-0065)

Consequences 1 is superseded: table render pipelines (lit and unlit, LDR and HDR) and kernels built from concatenated files reload too, `ARC_SHADER_RELOAD` takes a list of directories, and a headless host can poll. The software-adapter skip of the swap test is gone.

## Alternatives Considered

- `notify` file watcher: a new dependency for a dev-only feature; polling every 30 frames is cheap and enough.
- Error text in `BackendTimings`: it is `Copy`; a dynamic string would break every copy site.
- Reloading by kernel name to file name: names and files do not correspond one to one.
- Render pipelines in the same phase: they are built by separate paths with HDR variants and per-format caches; swapping them needs a registry of their own.

## Consequences

- Only kernels created through `KernelCache::get` that are built from a single file reload. Render pipelines, atmosphere, fog and exposure kernels (own caches or concatenated sources) need a restart.
- An edit to a file that backs no kernel is neither applied nor reported.
- A reload blocks the submitting thread for the pipeline build.

## Evidence

- `shader_reload::tests`: naga text with line, watcher reports an edit once and ignores an identical rewrite, and a GPU test (skipped on software and paravirtual adapters) that swaps on a valid edit, keeps the old pipeline on a syntax error and on a wgpu-only validation error (missing entry point), and recovers on the next good edit.

## Amendment (Phase 51 review)

Phase 51 fixes: after a first failed edit the next edit is matched against the last good text (it was matched against the bad one, so reload stopped until restart), and `reload_matching` builds every pipeline before swapping any, so kernels sharing a file never end up on different sources. The GPU swap tests run on software adapters too (WARP), contrary to the skip note above.
