# Phase 155 verification

- Kernel parity test for `wind_offset` and `wind_weight` (CPU twin against the WGSL embedded in the lit shader) and the shader-embedding test pass; `CORE_KERNEL_PARITY` has 11 rows.
- GPU test: wind 0 reproduces the calm picture exactly; wind 1 moves pixels where the trees are.
- Pictures `aerial`, `woods`, `stream`, `barn`, `vineyard`, `vineyard-close` viewed: cypress and elm shapes visible; distant cypress now taper instead of a lone cone.
