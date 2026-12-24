# ADR-0149: Frame profiler, per-layer shadow culling and view culling

Status: accepted (v1.36)

## Context

Running the windowed village on an Intel Arc B580 showed low frame rates. Recent milestones had dressed the village; nothing measured the engine. The engine already timed GPU passes and CPU phases, but did not count draw calls, triangles or uploads, kept no min/avg/p95/max, and the village had neither an overlay nor a benchmark.

## Decision

- Measure first. `BackendTimings` gains `draw_calls`, `triangles`, `uploads`, `upload_bytes`, counted by relaxed atomics in `engine-render-wgpu/src/frame_counters.rs` (draw sites and `write_buffer_counted`). `engine_sdk::FrameProfiler` keeps rolling series and prints a table or fills the overlay. `village --profile` and `village --bench <file>` use it. GPU timestamps keep the existing non-blocking ring (`no_wait_guard.rs` unchanged).
- Finding (1920x1080, tour, before): GPU 60 ms per frame: local shadows 34, cascades 17, instanced draw, scene. 5300 draw calls, 372 M submitted triangles. Cause: `draw_casters` drew every item and every instance into every cascade (4) and every light face (up to 24), and the scene pass drew every item.
- Fix: the existing instance cull kernel (`instance_cull.wgsl`, unchanged) runs once per shadow layer into a per-layer visible list and indirect arguments; `shadow.wgsl` and `shadow_mask.wgsl` read `inst_models[inst_visible[ii]]` (an identity list when not culled). CPU tests of each bucket's and each item's bounding sphere against the layer frustum, and of items against the camera frustum, skip whole draws. The village uploads its big static meshes (terrain, crag, boulders, buildings) in 64 m cells so a sphere test can reject them. Switches: `InstanceSettings::shadow_cull`, `draw_cull`, off by default; `village --no-cull` restores the old behaviour.
- Bug caught by the bit-identity test: per-layer cull uniforms of the cascade and light passes first shared slots (a `write_buffer` lands before any GPU work), so cascades were culled with the light's frustums. Each call now owns a run of slots.
- Parity: the culled picture must equal the uncovered one exactly. `crates/engine-sdk/tests/shadow_cull_gpu.rs` (320x240, cascades plus a point light) is bit-identical; so are the village shots square, street, interior and aerial with and without `--no-cull`. Row `shadow-instanced-cull` in `CORE_KERNEL_PARITY`.
- Planets: unchanged by default; `replay_dump` of `flight.path` is recorded in the milestone audit.

## Consequences

- Result (3000-frame tour, B580, 1080p, `docs/benchmarks/`): GPU 59.9 to 21.3 ms average (p95 73.5 to 32.0); local shadows 34.4 to 2.4 ms; submitted triangles 372 M to 36 M; draw calls 5305 to 4920. Sustained 15.7 to 38.7 fps. The 60 fps target is not met.
- What remains: cascades still cost about 10.7 ms (four cascades over the village geometry), the scene and instanced passes are fragment bound at 1080p (about 6 ms; lowering to 540p cut instanced draw by two thirds), CPU submit about 6.6 ms for 4900 draw calls, and all 89 000 instance matrices (5.7 MB in 180 uploads) are re-uploaded each frame.
- Limits: items are culled only if made with `create_lit_mesh`; shadow culling needs `gpu_cull` and indirect-first-instance; GPU timings arrive a few frames late; the benchmark renders offscreen (no present); cells add item draws (317 to 916).
- Not done: anti-tiling of the paving, wall and roof textures; static shadow caching; a depth pre-pass; avoiding the per-frame instance upload.
