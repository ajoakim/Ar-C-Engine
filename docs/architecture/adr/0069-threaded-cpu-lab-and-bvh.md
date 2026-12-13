# ADR-0069: Threaded CPU lab renderer and a BVH for GLB meshes

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: PERF-01..03 / v1.10 Phase 54
- Related: ADR-0061, ADR-0063, ADR-0068

## Context

A 2K nine-material sheet took 2.2 s on one thread in release, but the CPU image is the truth for every parity test and the viewer's default, so it should use the cores, and mesh slots tested every triangle for every ray.

## Decision

1. **Bands over `engine-jobs`.** `render_sheet` and `render_sheet_jobs` cut the sheet into bands of 16 rows of one cell and share `render_band`. Pixels depend on nothing but their own rays, so every thread count gives the same bytes; `render_sheet` stays on the calling thread and is the reference. The job version needs `'static` data, so it takes `Arc<Sheet>` and `Arc<Vec<MaterialData>>` (`LoadedSheet::materials` became an `Arc`, maps are shared, not copied). The caller's thread helps while it waits (`JobSystem::map`). Thread count: `material_lab --threads <n>` and the `lab.threads` Var, 0 = all cores (default), 1 = no job system. rayon was not added (no new dependency; the job system already exists and has priorities and cancellation for later live use).
2. **BVH.** `LabMesh::new` builds a bounding volume hierarchy once (median split on the longest axis of the triangle centres, leaves of at most 4, boxes padded by 1e-4). Traversal calls the same `tri_hit` as the brute-force loop and breaks distance ties by the lower triangle index, so it returns exactly the hit of the brute-force loop (`closest_brute`, also what the WGSL loop does). Tests compare both on a 3000-triangle soup and the sample GLB over 25 600 rays. Memory: at most 2 nodes of 32 bytes plus 4 bytes per triangle (68 bytes); the sample (768 triangles) uses 18 KiB.
3. **Timing** lives in `tests/lab_perf_bench.rs` (the only place `Instant` is allowed), informational, no assertion except that every thread count gives the same image. Measured on a 32-thread machine: 2048 x 2048 reference sheet 2.20 s (1 thread), 1.09 s (2), 0.57 s (4), 0.13 s (32); BVH against brute force on the sample model 28x faster for 160 000 rays.

## Limits

- The GPU pass has no BVH, so `MAX_MESH_TRIANGLES` stays 20 000; raising it needs a GPU BVH.
- Band cost is uneven (rim-lit parallax cells cost more); 16-row bands give many small jobs, which balance well in practice (32 threads gave 17x).
