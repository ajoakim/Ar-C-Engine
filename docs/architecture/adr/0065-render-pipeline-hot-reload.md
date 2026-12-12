# ADR-0065: Render pipeline hot reload, multi-directory watch, lab live reload

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: HOT-01, HOT-03 (HOT-02 deferred) / v1.9 Phase 50
- Related: ADR-0057 (amended), ADR-0056, ADR-0062

## Context

ADR-0057 reloaded only compute kernels built from one file. The lab viewer's image is a compute pass (`lab_pbr.wgsl`, outside the engine shader directory) drawn on a quad by the lit pipeline; neither was reloadable, and the compute runner never submits frames, so its watcher never ran.

## Decision

1. **Table render pipelines (HOT-01).** The backend keeps the WGSL text behind `create_pipeline` in `RenderSources` (embedded by default). A changed file whose last good text equals the lit or the unlit source is validated with naga, then every affected pipeline (LDR and, where already built, HDR; `LitInstanced` shares the lit file) is rebuilt inside one validation error scope and swapped together, or none is. A failure returns naga's or wgpu's text, keeps every old pipeline and `RenderSources`, and is shown by `shader_notes` like a kernel error. The kernel path runs first; the render path only when no kernel matched.
2. **Includes.** `KernelCache::reload_matching` matches a kernel whose source contains the file's last good text (a kernel built from concatenated files), replacing that piece; equality is the common case of it. An empty text matches nothing.
3. **Several directories.** `ARC_SHADER_RELOAD` may be a `PATH`-style list, so one run watches the engine shaders and `extensions/conventional-3d/src`. File names are the key and must be unique across the list.
4. **Headless hosts (HOT-03).** `WgpuBackend::poll_shader_reload` (called by `submit`) counts a frame and applies edits; `ComputeRunner` exposes it with `shader_notes` and `watch_shaders`. The lab viewer polls its runner each frame, redraws when an edit was applied, shows the first error line in the window title and, with `egui-overlay`, all lines in the overlay. `LabViewConfig::shader_dirs` and `WgpuBackend::watch_shaders` give tests and tools the same watcher without the environment.
5. **Software adapters.** The GPU swap tests run on software adapters too (WARP with FXC passes the unit test, the render tests with `ARC_SOFTWARE=1` and the live lab test); only a missing adapter skips, and `ARC_REQUIRE_ADAPTER=1` makes that fail.
6. **HOT-02 deferred.** A console text-entry widget needs text input from the platform (`InputEvent` has key codes only), routing in the overlay host and an app hook; it was not started. `Vars::execute` stays the single command implementation.

## Alternatives Considered

- A registry of every render pipeline cache (post, fog, AO, TAA, shadow, OIT): each has its own build path and format keys; the table pipelines are what scene content draws with. The rest stay restart-only.
- Reloading by pipeline label: labels are not unique per file.

## Consequences

- A reload blocks the submitting thread while pipelines build; with many pipelines of one shader the swap is a hitch.
- The OIT accumulation pipeline and shadow casters built from `lit_textured.wgsl` keep the embedded text until restart, so a transparent or shadowed draw can show the old shader.
- The watcher baseline is the file at start-up: a file edited and not rebuilt before launch does not match the embedded text.

## Evidence

`engine-render-wgpu/tests/shader_reload_gpu.rs` (unlit, lit and HDR variants: valid edit, syntax error, wgpu-only error, recovery; run on the default adapter and with `ARC_SOFTWARE=1`), `shader_reload::tests` (include edit reloads a concatenated kernel), `conventional-3d/tests/lab_live.rs::shader_edits_reach_the_live_lab_and_bad_ones_are_listed` (compute-pass edit shows, bad edit keeps the picture and names the file in the title, quad pipeline edit shows).
