# ADR-0162: Persistent instance buffers and the rebase kernel

Status: accepted (v1.46; the upload and the per-frame resource churn of the instances are gone, the Intel `queue.submit` stalls are not)

## Context

The user's first complaint is frame hitches. ADR-0158 measured 30 to 60 ms stalls inside `queue.submit` on Intel/Windows (not on AMD/Linux) and named the per-frame work it could not exonerate: 40 uploads and 5.9 MiB a frame (89 052 instances, about 18 000 to 56 000 drawn) and the resource creation around them. Before this change every frame cloned the village's batches, converted every instance to a camera-relative f32 matrix (3 ms), wrote all 5.7 MiB to the GPU, wrote the visible lists or rebuilt the cull's bind groups, and recomputed every bucket's bounding sphere.

## Decision

1. **Models are built once.** `InstanceBatch::items` is an `Arc<[InstanceTransform]>`. `extract_instances` takes an `InstanceModelCache` (kept by the runtime): a batch whose `Arc` it has seen (the cache holds the `Arc`, so the address cannot be reused) keeps its models. Models are relative to an *anchor*, the camera of the frame the cache was made in (made again at 1024 m, or when `FrameRegistry::revision` says a frame moved). The camera only changes `InstanceSettings::model_offset`. `LodBatch::select` hands back the same `Arc` for a level whose instances did not change.
2. **Exactness.** A translation is two f32 (`hi` in `w_axis`, `lo`, the rounding error of `hi`, in the `w` of the three axis columns, which are otherwise 0) and the offset is two f32; `rebase_model` (CPU twin of `instance_rebase.wgsl`, bit-exact on Intel Vulkan and WARP: test `the_rebase_kernel_matches_its_cpu_twin`) sums them with a two-sum, so the result is the f32 nearest the exact camera-relative position (the old code rounded the f64 difference once). A first version added one f32 offset; it changed 15 of the 30 close-ups by up to 90 levels in up to 1 percent of the pixels (a subpixel rounding flip of grass, ivy and shadow edges, found by diffing against the previous build and confirmed by forcing the anchor to move every frame, which made all 30 identical). With the two-sum all 30 close-ups at 1920x1080 are byte-identical to v1.45 (checked, with the build of the parent commit, camera jumps between subjects included), and the 631 planet frames replayed from `flight.path` (every 5th of 3150, 320x180) are byte-identical too. The WGSL two-sum is zero in real arithmetic and the Intel compiler simplified it (a 1 ulp error in 136 of 300 test cases) until the intermediate sums were multiplied by a `1.0` the compiler cannot see (carried in the uniform); the comment in the shader says so.
3. **Writes only on change.** The backend keeps the anchored models in one buffer (`anchored`) and writes a bucket when its `Arc`, its place or its local bound changed (`Held`). A frame with nothing changed writes no instance data. Each frame a compute pass `instance_rebase.wgsl` writes `models` (camera-relative, what every other shader reads, unchanged) from `anchored`: one 64-thread-per-matrix pass, no other shader changed. Without compute the camera-relative models are written every frame as before.
4. **Stable regions.** Each bucket (keyed by mesh, texture, colour and its nth occurrence) keeps a region of the buffers while its instances fit (a quarter and 8 slots to spare); a bucket that grows past it takes a new region at the end, and when the regions no longer fit all are laid out again. So a grass bucket that gains three tufts does not move the ones after it. The cull kernel's bucket table is sorted by first instance and carries the bucket's argument index (`range.z`); slots between regions are never visible (`inside` in `cull_flags`). `InstFrame::total` is the end of the last region, `live` the instances.
5. **No per-frame bind groups for the instance work.** The camera cull's two groups (phase 0 and 1) and the shadow culls' per-layer groups are cached (rebuilt when a buffer or the depth pyramid is replaced), the rebase group is built once. New counter `BackendTimings::bind_groups` (compute bind groups created in the frame; a `bind groups` row in the profiler and `--bench`). The batch table and the shadow proxy table are written only when their bytes change; the per-bucket bounds are computed when a bucket is written, not every frame.

## Measured

Village tour, `village --bench`, 3000 frames at 1920x1080, same machine and session, parent commit b661e1b against this one (average per frame):

| | Intel Arc B580 base | new | RX 6700 XT base (2 runs) | new (2 runs) |
|---|---|---|---|---|
| fps (sustained) | 60.5 | 61.8 | 63.1, 63.4 | 64.3, 64.3 |
| frame wall ms | 11.55 | 10.25 | 10.26, 10.19 | 10.01, 9.99 |
| cpu update ms | 2.23 | 1.39 | 1.43, 1.40 | 1.05, 1.05 |
| cpu instances ms | 3.02 | 1.48 | 2.39, 2.31 | 1.05, 1.04 |
| cpu submit ms | 6.12 | 7.22 | 6.23, 6.28 | 7.70, 7.70 |
| cpu queue submit ms | 3.87 | 3.93 | 2.96, 2.82 | 3.52, 3.39 |
| uploads a frame | 40 | 42.9 (38 to 163) | 40 | 42.9 (38 to 163) |
| upload KiB a frame | 5871 | 1671 (min 291, p95 4798) | 5871 | 1671 |
| bind groups a frame | not counted | 1 | not counted | 1 |
| gpu total ms | 12.65 | 13.00 | 13.49, 13.60 | 13.55, 13.56 |

Reading it: the bytes fell by 72 percent and `cpu instances` plus `cpu update` (the batch clone) by 2.4 ms on Intel and 1.7 ms on AMD, the frame is 0.2 to 1.3 ms shorter and the fps floor (55) holds with room. `cpu submit` rose by 1.1 to 1.5 ms: the frames are GPU bound, so CPU time saved elsewhere is spent waiting inside `submit`; the CPU total of update, instances and submit is the same. The upload *count* did not fall: the remaining uploads are the per-item draw uniforms (240 KiB, 947 items), the shadow, fog, SSR, water and post uniforms (each a few hundred bytes), and one write per changed bucket. The KiB that remain are in the frames where the grass changes level: `LodBatch` splits the 25 000 to 41 000 tufts into level buckets in instance order, so one tuft changing level shifts the tail of two buckets and the whole bucket (2.6 MB) is written (the slack in the regions does not help inside a bucket). Taking the level choice onto the GPU (one persistent bucket, the level picked in the cull) would remove it; not done.

Windowed Intel B580 (Windows, Vulkan), `village --live --profile --tour walk.ron --trace`, 1920x1080, Immediate, 88 s, three runs each, base then new alternating, frames after the first 100:

| | wall p99 ms | wall max ms | wall over 25 ms | `queue.submit` over 15 ms | `queue.submit` max ms |
|---|---|---|---|---|---|
| base 1, 2, 3 | 22.0, 22.8, 22.9 | 60, 51, 68 | 36, 41, 45 | 16, 10, 11 | 53, 43, 58 |
| new 1, 2, 3 | 19.8, 20.0, 20.4 | 85, 128, 77 | 15, 32, 19 | 1, 10, 8 | 35, 100, 47 |

Honest reading: the stalls remain. Their number fell in all three pairs for frames over 25 ms (36/41/45 to 15/32/19) and in two of three for `queue.submit` over 15 ms (16/10/11 to 1/10/8) and the 99th percentile of the wall time fell by 2 to 3 ms, but the worst frames did not improve (85, 128 and 77 ms against 60, 51 and 68; one 100 ms stall in `queue.submit` in the second new run) and a sample of three is within the spread ADR-0158 saw between runs. The stalls are therefore not a function of the instance upload or the bind-group creation, which agrees with ADR-0158's experiment with the upload switched off; what is left of them is inside the Intel driver or WDDM (see the next steps below). `between redraws` over 25 ms did not occur in either build. The frames are GPU bound in Immediate mode (GPU 12.3 ms, wall 12.8 ms in both), so the mean wall time does not move.

## Checks

Tests: `a_camera_that_walked_draws_the_picture_of_one_that_started_there` (instancing_gpu; a camera moved after the anchor draws the same pixels as one that started there, a million metres from the origin), `the_rebase_kernel_matches_its_cpu_twin` (Intel and WARP, bit-exact, and the twin within 2 of 900 components of the nearest f32), `models_are_kept_while_the_camera_moves_and_the_offset_places_them`, the `LodBatch` `Arc` reuse check, `revision_counts_changes_of_an_existing_frames_transform`; `instance_rebase.wgsl` is listed in `parity_table.rs`. Gates on the AMD rig (RADV): fmt, clippy `-D warnings` of the six touched crates, `check-deps`, `village-shards.sh check` (19 tests, 8 shards), the 19 village GPU tests, the tests of engine-math, engine-render, engine-render-wgpu, engine-sdk and conventional-3d (817 passed; 3 failed, all three also fail on the parent commit on this adapter: `gpu_lab` hardware model sheets, 32 and 42 levels, and `finish_gpu` depth of field, unrelated to instancing and not touched here), `no_wait_guard` unchanged (no wait added), the planet replay byte-identical. On the B580 (Windows): instancing_gpu, shadow_cull_gpu, shadow_lod_gpu, instance_cull_parity, no_wait_guard, the rebase parity test, and the 30 close-ups against the parent build.

## Limits and next steps

- The Intel stalls are not fixed. What is still unmeasured: thread CPU time against wall time inside `queue.submit`, DX12 against Vulkan, and per-frame resource creation outside the instances (the render pipelines' bind groups, the post chain's, the pyramid's per-frame groups when occlusion is on, the per-draw item uniforms: 947 writes folded into one 240 KiB upload).
- `bind groups` counts compute bind groups only; the baseline value was not counted (the counter is new): by the code the old frame created one for the camera cull and one per shadow layer.
- A bucket is still written whole when one of its instances changes level; the per-instance level in the cull would remove that.
- The CPU cull path (`gpu_cull` off) still writes its visible lists every frame and builds a rebased copy of every bucket on the CPU; the village uses the GPU cull.
- Anchored models need an anchor within 1024 m of the camera or they are rebuilt and written again (a flight across a large world re-uploads once per kilometre).
- The `1.0` multiplier in the shader's `two_sum` is a defence against a compiler that treats float adds as real numbers; the parity test passes on Intel Vulkan, WARP and AMD RADV, not on Apple or NVIDIA compilers.
