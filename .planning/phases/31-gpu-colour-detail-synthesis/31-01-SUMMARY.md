---
phase: 31
plan: 01
---

# 31-01 Summary

Generic tile array in the core framework (COL-03, COL-05 generic part). Added: `engine-render::tile_array` (`TileArrayDesc`, `TileOutput`, `choose_tile_output`, `edge_aligned_uv`, CPU `TileArray` with bilinear `sample`), `GpuCapabilities.storage_rgba8` (negotiated from the `Rgba8Unorm` storage-binding format feature, false under `ARC_GPU_CAPS=none`), `engine-render-wgpu::tile_array` (`tile_array_create/upload/read/release/desc`, `tile_array_copy_from_resident` buffer path, `tile_array_run_texture_program` storage-texture path, `tile_array_sample` through `tile_array_sample.wgsl`, `tile_array_texture` GPU-side hand-off to a draw texture), SDK re-exports.

Evidence: `tile_array_gpu` (4 tests) passes on the Intel Arc B580 (StorageTexture chosen) and on WARP (`ARC_SOFTWARE=1`); buffer and texture outputs give identical bytes; GPU sampling is within 0.01 (0..255 units) of the CPU twin; the all-off caps set selects the buffer; `conventional-3d/tests/tile_array_scene.rs` draws a kernel-synthesised tile and its uploaded CPU twin to the same picture (max diff <= 1). Baselines before editing: frame_baseline, compute_parity, tile_decode_gpu, program_gpu (default caps), frame_baseline (`ARC_GPU_CAPS=none`), frame_baseline_planet, rocky_golden, desert_golden, dataset_goldens all ok; check-deps ok.
