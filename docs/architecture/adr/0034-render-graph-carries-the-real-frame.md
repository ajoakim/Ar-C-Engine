# ADR-0034: The render graph carries the real frame

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: GRAPH-01..06 / Phase 22
- Related: ADR-0005 (wgpu behind a trait), ADR-0028 (GPU culling), ADR-0029 (ray tracing)

## Context

`engine-render` had a minimal graph (names, reads, writes, topological order) but the SDK compiled a single `main` pass; the real frame (cull, scene, acceleration structure build, atmosphere tables, clouds, ray tracing, denoise, sky, exposure, glare, bloom, composite, overlay) was hand-ordered inside `engine-render-wgpu`. Features multiplied hand-ordered code and GPU timing keys were fixed query indices.

## Decision

1. `engine-render::graph` (GPU-type-free) gains resource descriptions (size class, engine format enum, lifetime class Transient/Persistent/Imported/History), per-pass `enabled` and `side_effect` flags, dead-pass culling by backward reachability from roots (passes that write an import or are marked side-effect; a graph without roots culls only disabled passes), a greedy transient slot plan and history reporting with `history_parity`.
2. Resources are versioned by declaration order: a read binds to the nearest earlier writer (any other writer only for a forward reference with no earlier declared writer), a rewriter orders after earlier readers of the previous version, and a reader whose earlier writer is disabled sees stale contents. This lets one physical texture be cleared, read and load-added without cycles. Declaration order is the recording order, so Kahn's lowest-index tie-break reproduces the previous command order.
3. `engine-render-wgpu::frame_graph` declares the 13 passes of the real frame (`cull scene as-build atmosphere-luts clouds rt-trace denoise sky exposure glare bloom composite overlay`), computes flags from settings (`PostChain::plan`), caches the compiled order by flags and frame size, and `WgpuBackend::render` executes it by dispatching on the pass name. Passes whose GPU work depends on a runtime outcome (`rt-trace` needs the acceleration structure the `as-build` pass just built) check it in the body and do nothing otherwise.
4. GPU timing is keyed by pass name: one timestamp ring, query pairs handed out per executed pass (`Stamps`), names stored per ring slot, results exposed as `GpuPassTimings.passes` (a `Copy` list of `&'static str, ms`). Passes that did no GPU work never stamp. The pre-existing named fields and `post_timings()` derive from the list. The overlay snapshot carries `pass_ms` and `debug-ui` draws `gpu <pass>: x.xx ms`.
5. History: the denoiser's history and distance textures are `HistoryPair`s whose read/write copy comes from `history_parity`. Transient pooling: the planner's slot plan is realised for the glare pyramid, whose levels share a texture with the same-size bloom chain level (their lifetimes are disjoint).

## Consequences and limits

- Image goldens are bit-exact on the development machine: engine and planet frame baselines are FNV hashes of the RGBA8 readback, unchanged across the migration.
- Pooling is deliberately narrow. The scene, g-buffer, `hdr-b` and bloom level 0 are bound as dummies in several pass bind groups or are read after later rewrites; aliasing them would need rewriting those bindings, which was out of scope and would risk the goldens. They stay owned by `PostChain`.
- `run_cull_kernel` (tests and benchmarks) dispatches the culling kernel outside the frame graph on purpose.
- The overlay is a graph pass but is not timed (egui owns its render pass).
- Compute-pass abstraction, capability negotiation and the generic profiler are Phase 23; GPU-driven draws are Phase 24.
