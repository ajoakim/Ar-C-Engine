---
phase: 34
plan: 01
requirements-completed: [CELL-02]
---

# 34-01 Summary

Shared uv rule table and the surface-attribute kernel.

- `mesh.rs`: the literals of `earth_moisture`, `climate_moisture` and the ramp weights became `pub const`s (arithmetic identical); `PatchData` keeps the v1 attribute (`v1`) next to the built uv; `v1_uv` is `pub(crate)`.
- `gpu_cell.wgsl` and `gpu_cell.rs` (planetary-core): `wgsl_prelude()` writes the Rust constants into the shader; `surface_uv` implements the generator-v3 earth-like rule and the dataset rule (water tint rows, climate column, slope ramp); twin `uv_rule_cpu` is `uv_v2` (f64); `unsupported_reason` (generator below 3, desert, ice, airless); `GPU_CELL_PARITY` and `parity_table`.
- Parity (`planetary-core/tests/gpu_cell_parity.rs`, `planetary-dataset/tests/gpu_cell_parity.rs`): procedural cells of levels 0 to 20 (5780 values) and dataset fixture cells (5184 values): uv within 2.4e-7 on the Arc B580 and on WARP, none outside the 1e-3 row.
- Unchanged CPU output: planetary-core surface_v2, surface_v3, v2 and v3 mesh goldens, seam, morph, appearance_targets, banned_ops, mesh and topology_cube tests pass.

Deviation: desert, ice and airless surfaces are not supported (their uv column needs noise fields); the stage counts them as skipped.
