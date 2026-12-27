# Phase 196 verification

- `cargo test -p engine-render --lib` (furnace, coloured bound, fit against an integral), `cargo test -p engine-render-wgpu --test pbr_gpu --test ibl_gpu --test pbr_matrix_gpu` on the Arc B580 and with `ARC_SOFTWARE=1 ARC_REQUIRE_ADAPTER=1` (WARP, FXC): pass.
- `the_lab_and_the_lit_shader_carry_the_same_albedo_fit` (conventional-3d `lab_matrix`): pass.
