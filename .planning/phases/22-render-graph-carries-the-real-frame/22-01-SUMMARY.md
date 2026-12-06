# 22-01 Summary: golden baselines on the untouched tree

Captured before any migration, on the Intel Arc B580 hardware adapter (Vulkan, ray query available):

- `crates/engine-render-wgpu/tests/frame_baseline.rs`: 9 views (ldr sphere, plain bloom+stars, atmosphere orbit, no bloom, clouds, auto exposure, sun glare, RT shadow, RT shadow+denoise); FNV-1a of the RGBA8 readback in `tests/golden/windows/frame_baseline_hashes.txt`. Each view is rendered twice per run (deterministic) and the hashes were identical across separate runs and with/without `--features raytracing`.
- `extensions/planetary/planetary-app/tests/frame_baseline_planet.rs`: desert, ice, airless rocky at orbit, limb, near-surface (320x180, post on) in `tests/golden/windows/frame_baseline_planet_hashes.txt`; stable across two runs.
- Existing guards green on the untouched tree: `desert_golden`, `rocky_golden` (CPU hashes and image diff), `image_diff`, `gpu_cull`.
- PNGs for visual comparison: `C:/development/gate-target/phase22/baseline` and `baseline-planet`. Viewed clouds, glare, RT denoise and desert limb: all sane.

Deviation: exact-hash goldens (stricter than the per-channel tolerance of the older goldens) because a pure scheduling migration must leave GPU commands unchanged. Never regenerate; a diff is a regression to explain.
