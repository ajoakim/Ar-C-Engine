# Phase 28 verification

Complete: ATM-01..05, VOL-01, VOL-03, VOL-04. Partial: VOL-02 (fog under TAA with a moving camera viewed, CPU ray integration parity 2e-6, history rules tested; fog layered over an atmosphere sky is by pass order only, no image of both together).

Checks (exit 0): cargo fmt --check, clippy workspace all-targets all-features -D warnings, cargo xtask check-deps, cargo test -p xtask, tests of engine-render, engine-render-wgpu, engine-sdk, conventional-3d, planetary-app frame_baseline_planet / rocky_golden / desert_golden / atmosphere_ring, and ARC_GPU_CAPS=none runs. Not run: appearance_handover and dataset_descent_gate (slow).
Deviations: sky-view table is built and tested but not consumed; fog ambient is the frame ambient; fog needs compute.
