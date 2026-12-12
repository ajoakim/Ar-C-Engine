# Phase 42: Shader hot reload with error overlay - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 42, REQUIREMENTS SHD-01..03, backlog 999.26, `.planning/research/engine-architecture-review.md` section 4.1, ADR-0018, ADR-0056, project-conventions.

<domain>
## Phase Boundary
`engine-render-wgpu` (new `shader_reload` module, `Kernel` pipeline swap), `engine-render` (one default trait method returning notes), `engine-sdk` (notes into `SceneState`), docs and ADR-0057. Compute kernels built through `KernelCache` only; render pipelines and kernels built from several concatenated files are not reloaded in this phase. No new GPU-type leak into `engine-render`.
</domain>

<decisions>
## Implementation Decisions
- **Validation (SHD-01).** `validate_wgsl(src) -> Result<(), String>` runs the naga WGSL front end and validator (no device, no GPU object); the message is naga's rendered text with line and column.
- **Swap (SHD-02).** `Kernel` holds its pipeline and source behind a mutex; `Kernel::reload` validates with naga, then builds module and pipeline inside a wgpu validation error scope, and replaces the pipeline only when both pass. A failure keeps the previous pipeline and returns the text. No panic path: wgpu errors are captured by the scope.
- **Matching.** A kernel is reloaded by a changed file when its current source equals the file's previous text (baseline read when the watch starts). Name conventions are not used; kernels built from concatenated files simply never match and are reported as not reloadable only through the docs.
- **Watch (SHD-03).** Opt-in `ARC_SHADER_RELOAD`: `1` watches `crates/engine-render-wgpu/src/shaders` relative to the working directory, any other non-empty value is the directory. Polling by file modified time and length every 30 submitted frames (frame counter, no clock); unset means no watcher object and no filesystem access.
- **Error surface.** The backend keeps the latest error per file (cleared by the next good load), logs it with `tracing::error!` and returns lines through the new `RenderBackend::shader_notes()` (default empty); the runtime copies them to `SceneState::shader_notes` for `DiagnosticsSnapshot::note`. `BackendTimings` stays `Copy`.
- **Defaults.** Without the variable the embedded `include_str!` sources are used exactly as before; goldens unchanged.
- **Tests.** Skip GPU tests on software and paravirtual adapters.
</decisions>
