# Phase 26 verification

Machine: Intel Arc B580 (Vulkan), plus WARP through `new_offscreen_software`. Date 2026-12-06.

| Requirement | Status | Evidence |
|-------------|--------|----------|
| CLUS-01 | verified | `clusters_gpu` (hardware and WARP): GPU lists equal the CPU twin in 3456/3456, 384/384 and 8064/8064 cells |
| CLUS-02 | verified | `gpu_lighting::a_thousand_lights_*`: 1000 lights, `cluster-cull` 0.33 ms as its own pass, scene 0.17 ms (960x540); clustered vs CPU twin worst 2.3/255 |
| CLUS-03 | verified | clustered = loop = no-compute fallback (0/255), also on WARP; `ARC_GPU_CAPS=none` suites green |
| CLUS-04 | verified | local shadows on hardware (Runtime) and WARP (backend level); budget test with `max_lights` 1; composes with clusters |
| AO-01 | partial | AO is a flagged graph pass chain with a timed `ao` pass, but its result multiplies the lit colour after the lit passes instead of being read by the lit shader (no depth pre-pass) |
| AO-02 | verified | `ao_gpu` on hardware and WARP: mean 0.00000, p99 0.0000 against `gtao_pixel`; denoise equals `bilateral_pixel`; radius and intensity settings |
| AO-03 | verified on one scene | `ao_on.png` vs `ao_off.png` viewed: contact darkening at prop feet and crease, open ground unchanged, no halo at the box edges |
| GI-01 | verified | ADR-0039 accepted, stages 2 to 5 marked out of v1.4 |
| GI-02 | verified | `a_baked_probe_volume_*`: GPU ambient = CPU `evaluate` within 0.51/255; `probes_on.png` viewed; no volume or setting off = old ambient, bit-identical |

Gates (exit codes): fmt 0, clippy `--workspace --all-targets --all-features -D warnings` 0, `cargo xtask check-deps` 0, `cargo test -p xtask` 0, tests of engine-render, engine-render-wgpu, engine-sdk, conventional-3d 0 (also with `ARC_GPU_CAPS=none`), planetary-app tests (without `appearance_handover` and `dataset_descent_gate`, which are skipped locally as too slow in debug) see the hand-back.

Open: the colour-morph lit pipeline crashes WARP (not caused by this phase); the 1000-light budget is measured on one GPU only; AO and probes are not used by the planetary app.
