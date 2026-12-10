---
phase: 34
plan: 02
requirements-completed: [CELL-01]
---

# 34-02 Summary

Geomorph-target kernel.

- `cube_morph_lattice` (cube.rs) extracts the parent lattice a cell's morph targets read, mirroring `parent_vertex` and `parent_level_uv` branch for branch; `cube_morph_targets` is untouched.
- Twin `gpu_cell::morph_from_lattice` (f64) equals `cube_morph_targets` exactly (worst position difference 0, identical uv, normals within 1e-12) on procedural cells (levels 0 to 20, six faces) and on dataset fixture cells; `MorphStats` identity and extrapolated are 0 everywhere tested.
- Kernel: copy, chord and triangle cases in cell-origin coordinates (the target lies on `own + lambda * dir`, so no planet-scale cancellation); snorm16 normal packing; no f64.
- Measured (Arc B580 and WARP): morph position within 1.5e-7 of the cell extent (0.25 m on level 1, 8e-3 m on level 6, below 1e-5 m from level 16), morph uv 4e-7, morph normal 1.6e-5 (snorm step).

Deviation: the canonical chord ordering of the CPU (bit-exact borders between cells) is not reproduced on the GPU; recorded in ADR-0049 and limitations.
