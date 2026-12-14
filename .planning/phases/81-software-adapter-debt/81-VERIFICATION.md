# Phase 81 verification

- GPD-01: ADR-0098 audit table; CI step in `.github/workflows/ci.yml`; edited tests run on WARP with `ARC_REQUIRE_ADAPTER=1`.
- GPD-02: cold-launch counts in ADR-0098; `SoftwareGate` in `crates/engine-render-wgpu/src/backend.rs`.
- Limits: inner WARP fault not identified (no debugger or symbols; no upstream report filed); desert_golden and frame_baseline_planet are local, not CI; gpu_colour_draw_render needs a local dataset and was not run.
