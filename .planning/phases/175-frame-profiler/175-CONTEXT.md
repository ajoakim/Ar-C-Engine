# Phase 175: frame profiler and benchmark

The user ran the windowed village on an Intel Arc B580 and saw low frame rates, boxy geometry and repeating textures, and said the engine had not improved. The first goal is to measure the live frame rate, not to guess.

Already in the engine: GPU pass timing through timestamp queries read back without waiting (`gpu_timing.rs`, `BackendTimings::gpu`, `no_wait_guard.rs`), CPU time per phase (`FrameTimings`), instance counters, the F3 overlay (`debug-ui`). Missing: draw calls, triangles and uploads per frame, rolling min/avg/p95/max, and a way to use all of it in the village (it drew no overlay and had no benchmark).

Scope: `BackendTimings` counters, `engine_sdk::FrameProfiler`, `village --profile` (rolling table on stdout, overlay rows, no vsync), `village --bench <file>` (the shipped tour on a real adapter, report file). No blocking wait is added to the frame path.
