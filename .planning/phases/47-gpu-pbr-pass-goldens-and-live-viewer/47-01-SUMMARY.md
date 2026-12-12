# 47-01 Summary

Shipped:
- `lab_pbr.wgsl` and `lab_gpu::GpuSheet` (GGX PBR compute pass, bit-identical to the CPU renderer on WARP, one level on Intel Arc), `engine_sdk::ComputeRunner`, `material_lab --gpu`.
- `material_lab --live` and `lab_live::LabViewer` (`Vars` `lab.sheet`, `lab.material`, `lab.gpu`, `lab.exposure`, `lab.ambient`; keys), tested headless.
- Relief: `relief` (Auto, Flat, Normal, Bump) and `parallax_scale` in material files, resolution-independent bump, 16-step parallax, CPU and GPU; `relief.sheet.ron` plus eight variant materials; sheet `ambient`; stronger side key light with a dark side; starter maps at 256 px.
- Goldens: shared CPU golden, per-OS GPU goldens (Windows generated, Linux seeded from the CPU image), CI steps.
- GPB-05: the WARP skip of the planetary detail parity test is gone. Cause: FXC folds the unsigned wrap test of the u64 carry; fixed in the kernel (`a > ~b`), repro, HLSL and disassembly kept, `gpu_u64_hash.rs`.
- GPB-06: free-flight golden is one quantised hash for all platforms with a drift bound.
- The software-adapter constructor defaults the DX12 compiler to FXC (`WGPU_DX12_COMPILER` overrides everywhere) because a DXC 1.8.2505 build on an unrelated PATH entry crashes on any loop in a render shader (six-line repro `tests/dxc_loop_repro/`); hardware and window devices keep wgpu's default (FXC drops subgroups and ray query).
- Stale WARP carve-out removed from `gpu_cell_vertex_buffer` (detail kernel now checked on WARP); free-flight golden has a measured rounding margin (2800x the drift).
- ADR-0062, sdk-usage, limitations, material README, sample PNGs `docs/images/material-sheet-starter.png` and `material-sheet-relief.png`.

Gaps: llvmpipe and Apple not measured here; Linux GPU golden seeded not generated; no environment-map ambient; viewer leaks one texture per change; the DXC crash is reduced but not reported upstream and not tried with an official DXC build; free-flight golden unverified on Linux and macOS until CI runs.
