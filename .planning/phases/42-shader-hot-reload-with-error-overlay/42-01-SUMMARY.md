# 42-01 Summary

Shipped: `shader_reload::validate_wgsl` (naga, no device), `Kernel` pipeline and source behind a mutex, `Kernel::reload` with a wgpu validation error scope and `KernelCache::reload_matching`. `naga` (`wgsl-in`) added to `engine-render-wgpu`.

Evidence: unit tests for naga text with line, type error, and a GPU test (skipped on software/paravirtual) covering swap, syntax error kept, wgpu-only error (missing entry point) kept, recovery. `no_wait_guard` pin updated for the test readback.
