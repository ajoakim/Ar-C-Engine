---
phase: 23-compute-framework-capability-negotiation-and-gpu-profiler
status: passed_with_gaps
verified: 2026-12-06
---
# Phase 23 verification

| Criterion | Evidence | Result |
|-----------|----------|--------|
| 1. Capabilities and fallbacks visible in telemetry and overlay; default path starts on an adapter lacking every optional feature | `caps.rs` negotiates once; `GpuCapabilities::summary_lines` feeds overlay notes and a `tracing` info line at device creation; `tests/caps_negotiation.rs` and `overlay_falls_back_to_cpu_timers...` run the whole planetary frame on `new_offscreen_no_optional` (all optional flags false); also run with `ARC_GPU_CAPS=none`. PNGs viewed: `C:/development/gate-target/phase23/overlay/overlay_pass_times.png`, `overlay_cpu_timers.png` | pass |
| 2. Phase 16 cull kernel on the new abstraction, unchanged output | `GpuCuller` uses `Kernel`, `KernelCache`, `BufferPool`; `gpu_cull` (both), `frame_baseline` (11 views), `frame_baseline_planet` (12), desert/rocky goldens, `image_diff` bit-identical after each plan (`base-after-01/02/final.log`) | pass |
| 3. Parity test GPU kernel vs CPU twin on the headless software adapter, documented tolerance | `tests/compute_parity.rs` on WARP (Dx12 Basic Render Driver): 0 of 3000 outside tolerance in all five argument fields at three altitudes; table `CULL_PARITY`; prints SKIP when no software adapter | pass |
| 4. Per-pass and per-dispatch GPU timings in the snapshot, or CPU timers with a visible notice | Rows `cull`, `dispatch:cull`, `scene`, `clouds`, `sky`, `exposure`, `bloom`, `composite`, `overlay` on the hardware device; CPU rows plus `timing: CPU timers` notice on the all-off device; asserted in `overlay_pass_times` and `overlay_snapshot` unit tests | pass |

## Requirements
CAP-01, CAP-02, CAP-03, COMP-01, COMP-02, COMP-03, PROF-02 satisfied. PROF-01 partial.

## Gaps and limits
- PROF-01 partial: every graph pass and the cull dispatch have their own stamps, but the compute dispatches inside `denoise`, `rt-trace` and the BLAS morph pass are timed only as part of their graph pass, because those kernels were not migrated onto `Kernel` (experimental RT path, golden risk). COMP-01 asks only for the cull port; `Kernel` is not yet the only pipeline creator.
- CAP-02: fallbacks for indirect first instance, multi-draw indirect and subgroups are declared (and shown) but have no user yet; they are exercised in Phase 24. Timestamps and ray query fallbacks are live.
- `dispatch_indirect` has no caller yet.
- Parity covers one kernel; a float-field kernel will exercise the abs/rel parts of the table.
- CPU timers measure command recording, not GPU work.

## Gate
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (also `--all-features`), `cargo xtask check-deps`, `cargo test --workspace` (exit 0, log `C:/development/gate-target/phase23/workspace-test.log`, run before the late overlay-stamp and RT-request move), then re-run on the final tree: engine/render/diagnostics/debug-ui/sdk/xtask crates (includes docs_policy) and all GPU baselines. `docs/sdk-usage.md` documents `ARC_GPU_CAPS` (no new flag). No `cargo bench --benches`; nothing pushed.

## Deviations
- Device requests indirect-first-instance, multi-draw-indirect-count and subgroups when offered.
- Environment variable (`ARC_GPU_CAPS=none`) instead of a CLI flag, matching `ARC_RT`.
