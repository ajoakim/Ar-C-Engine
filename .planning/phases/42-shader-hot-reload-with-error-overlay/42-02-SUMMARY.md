# 42-02 Summary

Shipped: `ShaderWatcher` (mtime and length polling every 30 frames, `ARC_SHADER_RELOAD`), `ShaderReload` state (last good text per file, latest error per file), backend wiring in `submit`, `RenderBackend::shader_notes`, `SceneState::shader_notes` (set by `Runtime` each frame), `basic_scene` overlay notes, ADR-0057, `docs/sdk-usage.md`, `docs/limitations.md`.

Partial by design: only single-file compute kernels from `KernelCache::get` reload; render pipelines and kernels with their own caches or concatenated sources need a restart (limitations).
