# 24-03 Summary: GPU frustum and distance cull into indirect draws

- `instance_cull.wgsl` on the Phase 23 `Kernel` (one thread per instance, bucket found by binary search over the bucket table, atomic append to the bucket's visible list and instance count in the indirect arguments). `Kernel` gained texture bindings and `bind_resources`; the kernel is the only compute pipeline creator still (hzb kernels use it too). Graph pass `instance-cull` is stamped (`PassTs` handed straight to `dispatch`).
- Indirect first instance is optional: with it the arguments carry the bucket's first slot, without it the slot base travels in the bucket's draw uniform; the picture is identical on the all-off device (`the_gpu_path_needs_no_optional_feature`).
- `InstanceSettings::gpu_cull` off (the default) selects the CPU path; the blocking `WgpuBackend::cull_instances` runs the workload through `run_with_fallback`.
- Parity (`tests/instance_cull_parity.rs`): 5000 seeded instances, with and without a distance limit, on the software adapter (WARP) and the hardware adapter: 0 of 5000 flipped decisions in all four runs (table: at most 0.1 percent may flip at a threshold; measured 0). The frame path also shows equal drawn counts GPU vs CPU (900 cubes).
- A bug found while testing: the visible buffer lacked `COPY_SRC` (readback silently empty); fixed.
- Baselines re-run: green.
