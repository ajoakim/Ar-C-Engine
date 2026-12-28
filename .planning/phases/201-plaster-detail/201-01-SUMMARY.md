# Summary 201-01

What changed: `detail.wgsl` after `anti_tile.wgsl`; `engine_render::detail_*` twins; `PbrMaterialDesc::detail`, `detail_metres`; `PbrParams.e`; `--detail`; `KernelParityRow` and `parity_table.rs` entry; `pbr_gpu::close_range_detail_changes_a_near_quad_without_darkening_it`.

What I saw and measured: At 0.5 m the plaster now has a mottled, pitted surface and fine relief in the raking light instead of a smooth blur; at 2 m the same walls read as before (the fade runs 2 to 9 m). First version had no effect (a second material literal left at 0), found with a debug colour; strength first 8 mm relief (too faint), then 20 mm (too strong), 12 mm kept. Bench: `--detail 0` against `1` 19.5 against 19.7 ms (0.2 ms) in the same session.
