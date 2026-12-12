# Phase 47 Verification

| Req | Evidence | Status |
|-----|----------|--------|
| GPB-01 | `lab_pbr.wgsl` + `lab_gpu`; `gpu_matches_cpu_on_the_software_adapter` (delta 0 under FXC and DXC), `--gpu` run on Intel Arc, PNG viewed | passed |
| GPB-02 | `gpu_matches_cpu_on_the_hardware_adapter` (delta 1), `comparison_fails_on_small_differences`, `cpu_image_matches_the_shared_golden`, `gpu_image_matches_the_per_os_golden` (Windows); Linux golden seeded from CPU, macOS none by design | passed (Linux/macOS unmeasured) |
| GPB-03 | `tests/lab_live.rs` (window pixels equal the lab image, Vars and keys change sheet, material, renderer), `--live` ran 10 s on the desktop without error | passed |
| GPB-04 | ADR-0062, `docs/sdk-usage.md`, `docs/limitations.md`; docs_policy and check-deps pass | passed |
| GPB-05 | `gpu_detail_parity` runs on WARP under FXC and DXC; `gpu_u64_hash` fails without the fix under FXC; repro `tests/fxc_carry_repro/`, FXC disassembly shows the compare folded to a constant 0 | passed |
| GPB-06 | `free_flight::scripted_trace_is_bit_stable`: one golden, drift 2.8e-8 m and 5.7e-15 against quanta 1 and 1e-6 | passed (Linux/macOS unverified) |
| GPB-07 | `lab::tests::relief_modes_and_parallax_change_the_picture`, `material_file::tests::relief_and_parallax_default_to_the_old_behaviour`, `relief_modes_change_the_picture` (both renderers via parity), `docs/images/material-sheet-relief.png` viewed | passed |

Gates: `cargo fmt --all`; `cargo clippy -D warnings --all-targets` on conventional-3d, engine-sdk, engine-render-wgpu, planetary-core, planetary-app; tests for conventional-3d (all), engine-sdk, engine-render-wgpu lib and image_diff, planetary-core detail parity and u64 hash, planetary-app free_flight, atmosphere_ring, terrain_relief, desert_golden; xtask docs_policy; `cargo xtask check-deps`. GPU tests run under both `WGPU_DX12_COMPILER=fxc` and `dxc`. Workspace-wide tests not run (disk).
