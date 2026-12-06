# 23-01 Summary: baselines and capability negotiation

- Baselines confirmed on the untouched tree BEFORE any change (Intel Arc B580, Vulkan): `frame_baseline` (raytracing), `frame_baseline_planet`, `desert_golden`, `rocky_golden`, `image_diff`, both `gpu_cull`, `overlay_pass_times` all green. Re-run after this plan: the same set green, hashes unchanged (`C:/development/gate-target/phase23/base-after-01.log`).
- `engine-render-wgpu/src/caps.rs` is now the only place that picks optional device features (`TIMESTAMP_QUERY`, `INDIRECT_FIRST_INSTANCE`, `MULTI_DRAW_INDIRECT_COUNT`, `SUBGROUP`, plus ray query through the existing opt-in) via `CapPolicy` (`Negotiate`, `None`). `ARC_GPU_CAPS=none` and `WgpuBackend::new_offscreen_no_optional` force the all-off set. `negotiate` moved here and now reports the features the device was opened with (before: adapter-offered flags).
- `GpuCapabilities` (still GPU-type-free) gained `adapter`, `subgroups`, `ray_query`, `fallbacks()` and `summary_lines()`; each optional capability has a documented fallback and the default path needs none.
- Tests: `tests/caps_negotiation.rs` (all-off set reports every optional flag false, cull kernel still runs), unit test for the fallback table.
- Deviation: the device now also requests indirect-first-instance, multi-draw-indirect-count and subgroups when offered (nothing uses them yet; Phase 24 will).
