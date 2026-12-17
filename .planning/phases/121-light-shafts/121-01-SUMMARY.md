# Phase 121: Light shafts

`PostSettings::shafts` and the pass `light-shafts` (ADR-0130): a radial screen-space march towards the sun over the depth buffer, CPU twin `LightShafts::apply_image`, parity in `engine-render-wgpu/src/shafts.rs` (2.4e-7 hardware, exact WARP), `CORE_KERNEL_PARITY` row and `parity_table.rs` entry, village `--shafts <0..2>`. Decision: radial pass, not froxel fog (dusk shot showed no fog shafts; fog is skipped on WARP). Looked at the aerial dusk renders: rays fan from behind the castle at 0.6 to 1; 1.5 washes the sky orange.
