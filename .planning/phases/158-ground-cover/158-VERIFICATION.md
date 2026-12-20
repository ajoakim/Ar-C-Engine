# Phase 158 verification

- Parity: `wind_weight_low` and `wind_weight` kernels (CPU twin against the WGSL embedded in the lit shader) over trees 0 to 20 m and tufts 0 to 0.6 m; `CORE_KERNEL_PARITY` row names the three twins; the shader-embedding test passes.
- Unit tests: `climber` stays in its patch and roses carry blooms; `meadow_tuft` thins into fewer wider blades; `world::climbers` stand outside every building on a free face; a negative sway validates, a non-finite one does not.
- GPU test `the_ground_cover_bends_with_the_wind_and_the_gallery_shots_draw`: wind 0 repeats, wind 1 moves the meadow shot, the five new framings are neither dark nor flat.
- Pictures `meadow`, `courtyard`, `hilltop`, `street-eye`, `corner`, `aerial`, `bridge`, `mill`, `stream`, `vineyard`, `barn`, `abbey` viewed.
- Planet replay: see phase 161.
- Not checked: wind motion in a windowed run; frame cost of the tuft LOD pass on a slow CPU.
