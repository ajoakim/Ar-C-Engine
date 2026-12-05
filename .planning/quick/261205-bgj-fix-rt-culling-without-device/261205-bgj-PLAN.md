# Quick 261205-bgj: --rt must not disable culling without an RT device

- `--rt` turned frustum culling off even when no ray-tracing device exists, spending the leaf budget off-screen (coarse LOD blotches).
- Add `rt::ray_tracing_device_expected()` (ARC_RT=1, raytracing build, ray-query adapter).
- `AppSettings::set_ray_tracing` turns culling off only when that is true; otherwise warn once (set ARC_RT=1).
- Unit test for the decision; update docs/sdk-usage.md `--rt` rows.
