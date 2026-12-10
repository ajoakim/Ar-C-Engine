---
phase: 34
plan: 03
requirements-completed: []
requirements-partial: [CELL-03]
---

# 34-03 Summary

Stage integration and the whole-vertex-buffer comparison.

- `--gpu-gen cell` (and `all`): `GpuGen.cell`, a cell job on the prep worker (`CellBatch`), one budgeted batch per frame, after the fence four `u32` scatters per cell at the offsets of `VertexLayout::attribute_offsets()` (`cell_scatter_specs`, unit-tested for both morph layouts); counters `cell_tiles`, `cell_promoted`, `cell_skipped`; unsupported terrain, `--debug-cells` and layouts without morph are counted and keep CPU cells. `vertex_scatter.wgsl` is typed `u32` (bit-exact for packed words). Fake-host tests: promotion only after the fence, four scatters from buffer 3 over 81 vertices, a failed fence leaves CPU cells and writes nothing.
- Ledger test `planetary-app/tests/gpu_cell_vertex_buffer.rs` (palette and colour layouts, software and hardware): every word of the grid is GPU-written within its row or bit-identical to the CPU bytes; skirts bit-identical. On the Arc B580 all 15 words per grid vertex of a procedural cell are GPU-written (position 0.125 m and normal 7e-7 worst, uv 6e-8, morph position 0.125 m, morph uv 6e-8, morph normal exact).
- Render comparison (`gpu_stage_render.rs`, hardware): see 34-VERIFICATION.

Partial: the worker still builds the CPU mesh and samples the parent vertices for the kernel inputs, and the CPU mesh is drawn first, so a cell is not built without the CPU mesh build (the literal CELL-03 wording); recorded in ADR-0049.
