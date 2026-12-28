//! Phase 32 (PAR-01): the milestone parity table is complete. Every compute shader added in
//! v1.5 has a row (kernel, CPU twin, tolerance, adapters, test file), every row's shader and test
//! file exist, and every parity test file prints a `SKIP` message instead of passing silently on
//! an adapter it cannot trust (PAR-03).

use std::path::{Path, PathBuf};

use engine_sdk::{CORE_KERNEL_PARITY, KernelParityRow};
use planetary_core::gpu_parity::PLANETARY_KERNEL_PARITY;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn rows() -> Vec<KernelParityRow> {
    CORE_KERNEL_PARITY
        .iter()
        .chain(PLANETARY_KERNEL_PARITY.iter())
        .copied()
        .collect()
}

#[test]
fn every_row_names_existing_files_and_all_fields() {
    for r in rows() {
        for f in [r.kernel, r.cpu_twin, r.tolerance, r.adapters] {
            assert!(!f.trim().is_empty(), "{}: empty field", r.kernel);
        }
        assert!(
            root().join(r.shader).is_file(),
            "{}: {}",
            r.kernel,
            r.shader
        );
        assert!(root().join(r.test).is_file(), "{}: {}", r.kernel, r.test);
    }
}

/// The v1.5 compute shaders (Phases 29 to 32) and the v1.6 ones (Phase 33 pack scatter, Phase 34 cell kernel). A new compute shader of the milestone must be
/// added here and to a table.
const MILESTONE_SHADERS: [&str; 16] = [
    "crates/engine-render-wgpu/src/shaders/tile_decode.wgsl",
    "crates/engine-render-wgpu/src/shaders/tile_array_sample.wgsl",
    "crates/engine-render-wgpu/src/shaders/vertex_scatter.wgsl",
    "crates/engine-render-wgpu/src/shaders/vertex_pack_scatter.wgsl",
    "extensions/planetary/planetary-core/src/gpu_detail.wgsl",
    "extensions/planetary/planetary-core/src/gpu_colour.wgsl",
    "extensions/planetary/planetary-core/src/gpu_cell.wgsl",
    "crates/engine-render-wgpu/src/shaders/cull.wgsl",
    "crates/engine-render-wgpu/src/shaders/dof.wgsl",
    "crates/engine-render-wgpu/src/shaders/ssr.wgsl",
    "crates/engine-render-wgpu/src/shaders/shafts.wgsl",
    "crates/engine-render-wgpu/src/shaders/cloud_shape.wgsl",
    "crates/engine-render-wgpu/src/shaders/cloud_shadow.wgsl",
    "crates/engine-render-wgpu/src/shaders/wind.wgsl",
    "crates/engine-render-wgpu/src/shaders/anti_tile.wgsl",
    "crates/engine-render-wgpu/src/shaders/detail.wgsl",
];

#[test]
fn every_milestone_kernel_has_a_row() {
    let table = rows();
    for s in MILESTONE_SHADERS {
        assert!(table.iter().any(|r| r.shader == s), "{s} has no parity row");
        assert!(
            std::fs::read_to_string(root().join(s))
                .expect("shader")
                .contains("fn "),
            "{s} is not a shader"
        );
    }
    // Every compute shader file of the render backend is either in the milestone list or has been
    // listed by an earlier phase's own parity test (instance cull, atmosphere, fog, AO, ...).
    let earlier = [
        "ao.wgsl",
        "atmo_cs_common.wgsl",
        "atmo_cs_trans_lookup.wgsl",
        "atmo_ms_cs.wgsl",
        "atmo_skyview_cs.wgsl",
        "atmo_trans_cs.wgsl",
        "cluster_cull.wgsl",
        "exposure_hist.wgsl",
        "exposure_reduce.wgsl",
        "exposure_state.wgsl",
        "fog_apply.wgsl",
        "fog_common.wgsl",
        "fog_inject.wgsl",
        "fog_integrate.wgsl",
        "fog_light.wgsl",
        "hzb_down.wgsl",
        "hzb_init.wgsl",
        "instance_cull.wgsl",
        "instance_rebase.wgsl", // CPU twin: Mat4 translation + offset (f32 add); crates/engine-sdk/tests/instancing_gpu.rs
        "rt_denoise.wgsl",
        "rt_morph.wgsl",
        "taa.wgsl",
        "velocity.wgsl",
        "velocity_obj.wgsl",
        "contact.wgsl",
        "clouds.wgsl",
        "atmosphere.wgsl",
        "grade.wgsl",
        "lit_textured.wgsl",
        "oit_resolve.wgsl",
        "post.wgsl",
        "rt.wgsl",
        "rt_light.wgsl",
        "shadow.wgsl",
        "shadow_mask.wgsl", // CPU twin: engine-render alpha_test_passes, conventional-3d tests/gpu_alpha.rs
        "unlit_vertex_color.wgsl",
        "atmo_lut.wgsl",
        "water.wgsl", // CPU twin: engine-render water_shade (band limit: water_footprint), tests/water_gpu.rs
        "text.wgsl",  // CPU twin: engine-render text rasteriser, tests/text_gpu.rs
    ];
    let dir = root().join("crates/engine-render-wgpu/src/shaders");
    for e in std::fs::read_dir(dir).expect("shaders") {
        let p = e.expect("entry").path();
        let name = p.file_name().expect("name").to_string_lossy().to_string();
        let rel = format!("crates/engine-render-wgpu/src/shaders/{name}");
        let known = MILESTONE_SHADERS.contains(&rel.as_str()) || earlier.contains(&name.as_str());
        assert!(
            known,
            "{name}: a new shader needs a row or an entry in `earlier`"
        );
    }
}

#[test]
fn parity_tests_print_skip_instead_of_passing_silently() {
    for r in rows() {
        let text = std::fs::read_to_string(root().join(r.test)).expect("test file");
        assert!(
            text.contains("SKIP"),
            "{}: {} has no SKIP message for adapters it cannot trust",
            r.kernel,
            r.test
        );
    }
}
