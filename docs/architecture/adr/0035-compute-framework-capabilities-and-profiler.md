# ADR-0035: Compute framework, capability negotiation and GPU profiler

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: CAP-01..03, COMP-01..03, PROF-01..02 / Phase 23
- Related: ADR-0005 (wgpu behind a trait), ADR-0028 (GPU culling), ADR-0034 (render graph)

## Context

Optional device features were requested inline in `with_device`, capabilities were read in a second place, the Phase 16 cull kernel built its own pipeline and buffers, there was no generic parity check against a CPU twin and GPU times existed only per graph pass, with nothing shown when timestamps were missing.

## Decision

1. `engine-render-wgpu::caps` is the only place that chooses optional features (`TIMESTAMP_QUERY`, `INDIRECT_FIRST_INSTANCE`, `MULTI_DRAW_INDIRECT_COUNT`, `SUBGROUP`; ray query stays the ADR-0029 opt-in) from a `CapPolicy`, and the only place that reports them (`negotiate` reads the opened device). `ARC_GPU_CAPS=none` or `WgpuBackend::new_offscreen_no_optional` requests none. `GpuCapabilities` (GPU-type-free, in `engine-render`) lists each optional capability with its fallback (`fallbacks`, `summary_lines`). Compute shaders and indirect execution are base wgpu features, not optional ones: the default path needs no native-only feature.
2. Compute: `Kernel` (pipeline, layout, bind, dispatch, indirect dispatch, timestamp writes), `KernelCache` and `BufferPool` (power-of-two scratch classes) in `engine-render-wgpu::compute`; the cull kernel is their first user, WGSL and outputs unchanged.
3. `ComputeWorkload` (CPU twin, `supported(caps)`) and `run_with_fallback` in `engine-render`: a workload degrades to its CPU twin when the capability is missing or the GPU run fails. `Tolerance`/`compare_field` and the per-field `CULL_PARITY` table implement the parity check; `tests/compute_parity.rs` runs it on the software adapter (compute only).
4. Profiler: every graph pass and every compute dispatch has its own timestamp pair by name (`cull` and `dispatch:cull`). Without timestamp queries `BackendTimings.cpu_passes` carries the CPU encode time per pass; the planetary overlay snapshot switches to those rows (`PassClock::Cpu`) and adds a `timing: CPU timers` note. Capability lines are `DiagnosticsSnapshot.notes`.

## Consequences and limits

- The device now requests indirect-first-instance, multi-draw-indirect-count and subgroups when offered; nothing uses them until GPU-driven rendering.
- CPU timers measure command recording, not GPU execution; they are a visible stand-in, not equivalent.
- `dispatch_indirect` and the kernel cache have no second user yet.
- The parity test compares a boolean decision kernel; the table supports float fields (abs/rel) for future kernels. One tolerance exception is documented: 0.1 percent of `instance_count` values (measured 0).
- Only the culling kernel exists; per-dispatch timing is exercised by it alone.
