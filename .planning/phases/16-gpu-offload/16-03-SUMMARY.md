# 16-03 SUMMARY (G-03): GPU cell generation spike

Done as a bounded spike; verdict: NOT the default path, stays an ignored benchmark (`crates/engine-render-wgpu/tests/gpu_grid_spike.rs`, run with `cargo test --release -p engine-render-wgpu --test gpu_grid_spike -- --ignored --nocapture`).

What was built: a compute kernel that ports two stages of the dataset arm to WGSL: a Catmull-Rom bicubic fetch from an `R32Float` texture array (one layer per tile, as pyramid tiles would be uploaded) and central-difference normals; 17x17 vertices per tile (the hex sector side 16). Output is a vertex-shaped storage buffer (`STORAGE | VERTEX`). A CPU twin runs the same arithmetic in f32.

Parity (Arc B580, seeded rolling terrain, 1 to 256 tiles): maximum height difference 0.0002 m, maximum normal component difference below 1e-5. Tolerance stated in the test: 0.05 m and 1e-3.

Throughput (single CPU thread vs GPU):

| tiles per batch | CPU ms per tile | GPU kernel ms per tile | GPU wall ms per batch (texture upload, run, wait, readback) |
|---|---|---|---|
| 1 | 0.036 | 0.0208 | 11.9 |
| 16 | 0.033 | 0.0018 | 1.9 |
| 128 | 0.031 | 0.0011 | 3.0 |
| 256 | 0.032 | 0.0010 | 5.4 |

Reading the numbers honestly:
- The kernel itself is about 30 times faster per tile than one CPU thread on this simplified stage. End to end (upload the height tiles, run, wait, read back) a batch of 256 costs about 0.021 ms per tile against 0.032 ms on one CPU thread (1.5 times faster), a batch of 16 to 128 breaks even to 1.5 times faster, and a single tile is 330 times slower (11.9 ms of fixed cost). The batch time is dominated by moving 16 KB of texels in and 9 KB of vertices out per tile and creating resources per batch. In a real pipeline the vertex output stays on the GPU (no readback) and tiles are uploaded once into a resident array, which would remove most of that, but this is not measured. Against 32 CPU threads the single-thread comparison is moot: the CPU side parallelises, so the end-to-end win here is not demonstrated.
- The real CPU cost per tile is far higher than this model: 1.8 to 4 ms procedural and 12 to 22 ms dataset (plan 16-01), because it works in f64, maps cube-face and hex lattice coordinates, adds border stencils, geomorph targets (25 to 50 percent), colour (25 to 40 percent on the dataset arm) and skirts. None of that is ported. The spike therefore says the sampling and normal stages are cheap to move; it does not measure the stages that dominate.
- Frame impact with real streaming: not measured. The frame does not wait on tile generation (workers use 0.25 to 0.4 core in the replay), and the per-frame upload cap, not worker throughput, limits tiles per second in a fast flight (16-01). A GPU generator would change tile latency and worker cores, not frame time.
- Limit found: the device allows at most 256 array layers per texture, so a resident pyramid needs several arrays or a sparse atlas.

Determinism, collision and readback: the CPU function stays the single source of truth. A GPU-generated vertex buffer is for rendering only; the sampled collider and `surface_radius_at` keep using the CPU height function (they already run on the main thread today), so no readback is ever needed for collision and the GPU output never enters golden-hash tests. Cross-vendor float differences are accepted only inside the stated tolerance.

Procedural generator v3 was not ported: its layered noise (belts, continents, warps, ridged detail) is thousands of lines of exact-op f64 code; a faithful f32 WGSL port would differ from the CPU truth by more than a tolerance that is visually and physically safe at planet radius (f32 has 0.5 m resolution at 6.4e6 m), so it would need a camera-relative double-single formulation first.

Decision: keep the CPU generator as the default; a GPU path is worth building only together with resident textures, a GPU-side morph and colour stage and a multi-draw renderer (the follow-up recorded in ADR-0028), and it must beat the 12 to 22 ms dataset tile cost in an end-to-end measurement before it becomes default.
