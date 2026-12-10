//! The planetary rows of the milestone parity table (Phase 32, ADR-0047). The rows of the
//! engine-core kernels are `engine_render::CORE_KERNEL_PARITY`, next to `CULL_PARITY`.

use engine_sdk::KernelParityRow;

/// Parity rows of the planetary kernels.
pub const PLANETARY_KERNEL_PARITY: [KernelParityRow; 3] = [
    KernelParityRow {
        kernel: "planet_terrain_heights, planet_terrain_normals",
        shader: "extensions/planetary/planetary-core/src/gpu_detail.wgsl",
        cpu_twin: "gpu_detail::cpu_grid (the f64 mesh builder rounded to f32)",
        tolerance: "GPU_DETAIL_PARITY: height abs 0.005 m + rel 2e-6, position abs 0.01 m + rel 4e-7, normal abs 1e-3 + 1e-3 / spacing m (parity_table)",
        adapters: "Intel Arc B580 (Vulkan): height at most 0.002 m, normal 1.4e-3 (2e-2 at level 22, inside the scaled tolerance); WARP skipped (limitations.md); app render GPU against CPU: at most 1 channel level",
        test: "extensions/planetary/planetary-core/tests/gpu_detail_parity.rs",
    },
    KernelParityRow {
        kernel: "planet_gpu_colour",
        shader: "extensions/planetary/planetary-core/src/gpu_colour.wgsl",
        cpu_twin: "gpu_colour::synth_tile",
        tolerance: "GPU_COLOUR_PARITY: 2 byte levels per channel",
        adapters: "Intel Arc B580 (Vulkan): at most 1 level; WARP: 0",
        test: "extensions/planetary/planetary-core/tests/gpu_colour_parity.rs",
    },
    KernelParityRow {
        kernel: "planet_cell (surface uv and geomorph target)",
        shader: "extensions/planetary/planetary-core/src/gpu_cell.wgsl",
        cpu_twin: "gpu_cell::uv_rule_cpu (uv_v2) and gpu_cell::morph_from_lattice (equals cube_morph_targets)",
        tolerance: "GPU_CELL_PARITY: uv and morph uv abs 1e-3, morph normal abs 2e-4 (snorm16), morph position abs 1e-3 + 1.5e-7 of the cell extent (parity_table)",
        adapters: "Intel Arc B580 (Vulkan) and WARP: uv within 4e-7, morph normal 1.6e-5, morph position 0.25 m at level 1 (extent 3e6 m) down to 5e-7 m at level 20; whole vertex buffer ledger in planetary-app/tests/gpu_cell_vertex_buffer.rs",
        test: "extensions/planetary/planetary-core/tests/gpu_cell_parity.rs",
    },
];
