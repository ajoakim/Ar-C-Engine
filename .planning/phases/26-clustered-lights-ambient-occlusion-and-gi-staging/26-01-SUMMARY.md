# 26-01 Summary: cluster maths and the lighting hand-off

- `engine-render/src/cluster.rs`: `ClusterSettings` (16x9x24, exponential slices, validated), `ClusterFrame::of`, `assign_lights` (the CPU twin, bounding sphere against cell), `ClusterLists`, `MAX_PER_CLUSTER` 128, `MAX_CLUSTERS` 8192.
- `engine-render/src/lighting.rs`: `LightingFrame` and the defaulted one-shot `RenderBackend::set_lighting` (NullBackend records it); `MAX_POOL_LIGHTS` 1024.
- Tests: cell index and slice round trips, sphere-cell edge cases, overflow count, validation.
