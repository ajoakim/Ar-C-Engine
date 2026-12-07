---
phase: 31
plan: 02
---

# 31-02 Summary

Shared rule spec, CPU twin and WGSL kernel (COL-01). `planetary-core::gpu_colour`: the rule table `RULE_VALUES` is declared once by a macro together with the `R_*` index constants and `RULE_NAMES`; the CPU twin `synth_texel` reads it by index, the kernel `gpu_colour.wgsl` reads the same words as an `array<f32>` and its `R_*` constants are generated from the same names and prepended (`wgsl_prelude`), a unit test checks every kernel rule exists and every table rule is used. Integer (u32) hash, periodic value noise on a 2^17 m lattice, six octaves cross-faded by wavelength over texel size, cover classes from the colour, slope shedding, soft knee, shoreline splat; gamma-2 mixing. Inputs `ColourTile::procedural` (palette lookup of the vertex uv) and `ColourTile::dataset` (ADR-0021 sidecar `VertexColour`), `ColourBatch`, `program_buf` and `program_tex`, `ColourWorkload`. No f64/u64 in WGSL. The CPU colour path is not edited.

Evidence: 6 unit tests (table and prelude agree, noise deterministic, zero mean, periodic, octave fade, mean colour, shoreline, packing, batch shape).
