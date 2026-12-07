//! Phase 30 (TER-04, TER-06): the CPU path is what runs with the flag off, without compute and
//! after a dispatch failure, with a diagnostics notice that says why; its output is the CPU
//! twin unchanged. No GPU needed.

use engine_render::{ComputePath, GpuCapabilities, RenderError};
use planetary_core::gpu_detail::{
    DEFAULT_ON, ENV_FLAG, TerrainDetailWorkload, cpu_grid, generate_grids, generate_grids_forced,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{CubeSphere, Face, PatchId, PlanetTerrain, TerrainParams, Topology};

fn setup() -> (PlanetTerrain, LodModel, Vec<PatchId>) {
    let t = PlanetTerrain::new(7, TerrainParams::demo_v3(), 16).expect("terrain");
    let m = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(16).sample_angle0());
    let ids = vec![
        PatchId::new(Face::PosX, 4, 3, 5).expect("id"),
        PatchId::new(Face::NegZ, 6, 40, 2).expect("id"),
    ];
    (t, m, ids)
}

fn compute_caps() -> GpuCapabilities {
    GpuCapabilities {
        compute: true,
        max_storage_buffers_per_stage: 8,
        max_invocations_per_workgroup: 256,
        max_workgroup_size_x: 256,
        ..GpuCapabilities::default()
    }
}

#[test]
fn flag_is_off_by_default_and_uses_the_cpu_twin() {
    // The benchmark verdict decides the default (ADR-0045): off.
    const _: () = assert!(!DEFAULT_ON);
    if std::env::var(ENV_FLAG).is_ok() {
        println!("SKIP: {ENV_FLAG} is set in this environment");
        return;
    }
    let (t, m, ids) = setup();
    let w = TerrainDetailWorkload {
        terrain: &t,
        model: &m,
    };
    let (out, rep) = generate_grids(&w, &compute_caps(), &ids, |_, _, _| {
        panic!("the kernel must not run with the flag off")
    });
    assert_eq!(rep.path, ComputePath::Cpu);
    assert!(
        rep.notice.as_deref().is_some_and(|n| n.contains("off")),
        "{rep:?}"
    );
    assert_eq!(
        out,
        ids.iter().map(|i| cpu_grid(&t, &m, *i)).collect::<Vec<_>>()
    );
}

#[test]
fn no_compute_falls_back_with_a_notice() {
    let (t, m, ids) = setup();
    let w = TerrainDetailWorkload {
        terrain: &t,
        model: &m,
    };
    let (out, rep) = generate_grids_forced(&w, &GpuCapabilities::default(), &ids, |_, _, _| {
        panic!("no compute: the kernel must not run")
    });
    assert_eq!(rep.path, ComputePath::Cpu);
    assert!(
        rep.notice
            .as_deref()
            .is_some_and(|n| n.contains("CPU fallback")),
        "{rep:?}"
    );
    assert_eq!(
        out,
        ids.iter().map(|i| cpu_grid(&t, &m, *i)).collect::<Vec<_>>()
    );
}

#[test]
fn a_failed_dispatch_falls_back_with_the_reason() {
    let (t, m, ids) = setup();
    let w = TerrainDetailWorkload {
        terrain: &t,
        model: &m,
    };
    let (out, rep) = generate_grids_forced(&w, &compute_caps(), &ids, |_, _, _| {
        Err(RenderError::Backend("device lost".into()))
    });
    assert_eq!(rep.path, ComputePath::Cpu);
    let n = rep.notice.expect("notice");
    assert!(
        n.contains("CPU fallback") && n.contains("dispatch failed") && n.contains("device lost"),
        "{n}"
    );
    assert_eq!(
        out,
        ids.iter().map(|i| cpu_grid(&t, &m, *i)).collect::<Vec<_>>()
    );
}

#[test]
fn an_old_generator_is_left_to_the_cpu() {
    let t = PlanetTerrain::new(7, TerrainParams::demo_v2(), 16).expect("terrain");
    let m = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(16).sample_angle0());
    let ids = vec![PatchId::new(Face::PosX, 4, 3, 5).expect("id")];
    let w = TerrainDetailWorkload {
        terrain: &t,
        model: &m,
    };
    let (_, rep) = generate_grids_forced(&w, &compute_caps(), &ids, |_, _, _| {
        panic!("generator v2 is not supported by the kernel")
    });
    assert_eq!(rep.path, ComputePath::Cpu);
}
