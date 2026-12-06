# 26-02 Summary: GPU light pool, cluster-cull kernel, clustered shading

- `cluster_cull.wgsl` on the Phase 23 `Kernel`/`KernelCache`; frame bind group bindings 5..10 (pool, lists, ext uniform, local view-projections, probes, local shadow atlas); lit shader modes 0 (uniform loop), 1 (pool loop, the fallback), 2 (clusters). `cluster-cull` is a graph pass with its own GPU time; `disable_cluster_compute` and `ARC_GPU_CAPS=none` take the fallback.
- Evidence: GPU lists equal the CPU twin on hardware and WARP (3456/3456 cells, 1000 lights); 1000 lights clustered = loop = CPU twin (worst 2.3/255 vs the twin, 0 vs the loop); no-compute fallback = loop (0/255). Arc B580, 960x540, 1000 lights: cluster-cull 0.33 ms, scene 0.17 ms.
- Found and fixed on the way: cluster overflow at 64 lights/cell showed as tile artefacts; the cap is now 128 and the kernel writes an unclamped count so overflow is testable.
