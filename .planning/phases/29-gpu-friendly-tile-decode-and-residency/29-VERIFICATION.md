# Phase 29 verification

Complete: DEC-01, DEC-02, DEC-03, DEC-04, DEC-05 (negotiated and shown only, no consumer or encoder yet), RES-01 (buffer-range slots; texture-array layers not built), RES-02, RES-03, RES-04 (for `dispatch:tile_decode`; not yet in the frame snapshot or overlay, that is Phase 32).

Evidence: ADR-0044. Parity on WARP (worst diff 0) and Intel Arc B580 (worst 0.00049 m, one ulp at 8000 m, tolerance 2^-22 * max|h|). Round trip and residency property tests (seeded). Store spans 3 arrays on GPU, keeps budget, honours pins and the upload cap. CPU decode under `ARC_GPU_CAPS=none` (tested). Benchmark on 16 real gebco-l6s tiles: payload larger than LZ4 (132 KB vs 86 KB), decode faster (CPU twin 0.05 ms vs 0.20 ms LZ4 codec; GPU kernel 0.016 ms per tile). CPU and GPU height and normal PNGs (`target/phase29/`) viewed: terrain looks right, files byte-identical, difference image empty.

Unchanged: frame_baseline (default caps and `ARC_GPU_CAPS=none`), instance_cull_parity, compute_parity, planet frame_baseline_planet, dataset_goldens, rocky and desert goldens, planetary-dataset pyramid/sparse/colour/fixture tests, check-deps.

Checks (exit 0): cargo fmt --all --check, cargo clippy --workspace --all-targets --all-features -D warnings, cargo xtask check-deps, cargo test -p xtask, engine-render, engine-sdk, engine-render-wgpu (lib and all tests), conventional-3d, planetary-app (frame_baseline_planet, dataset_goldens, rocky_golden, desert_golden, sdk_only, overlay_pass_times, gpu_cull), planetary-dataset. Not run: appearance_handover (planetary-app and planetary-dataset `appearance_handover_colour`), dataset_descent_gate (very slow in debug).
Deviations: no proptest (seeded generators); bench lives in planetary-dataset (planetary-app guard forbids wall clocks); payload not stored in packs; single tile size per store. Risk: the payload is larger than the LZ4 codec, so the GPU path only pays off when tiles stay resident on the GPU.
