---
status: complete
task: 261205-bgj
commit: 79af65d
---

# Summary

`--rt` in planetary_flight now disables frustum culling only when `engine_render_wgpu::rt::ray_tracing_device_expected()` is true (ARC_RT=1, `raytracing` build, non-software ray-query adapter). Otherwise culling stays on and one warning tells the user to set ARC_RT=1 and build with `--features raytracing`. Decision lives in `AppSettings::set_ray_tracing` with unit test `rt_turns_culling_off_only_with_an_active_device`. Default (no --rt) unchanged. docs/sdk-usage.md updated.

Not verified: real GPU run; the check ignores surface support, so a windowed run whose RT adapter cannot present falls back with culling off (backend still warns).
