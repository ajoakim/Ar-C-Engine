# Phase 176 verification

- `crates/engine-sdk/tests/shadow_cull_gpu.rs`: with shadow culling, draw culling, or both, the picture is bit-identical to the uncovered one (cascades and a point light, two instance buckets, four large items); fewer draw calls; the `shadow-cull` pass is timed.
- Village shots square, street, interior, aerial rendered with and without `--no-cull`: see the gate.
