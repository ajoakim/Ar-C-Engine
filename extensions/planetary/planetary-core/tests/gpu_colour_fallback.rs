//! Phase 31 (COL-02, COL-03): the CPU twin is what runs with the flag off, without compute, with
//! the all-off capability set and after a dispatch failure, with a notice that says why; its
//! output is the CPU twin unchanged. The synthesis never mutates the inputs or the CPU colour
//! path. No GPU needed.

use engine_render::{ComputePath, ComputeWorkload, GpuCapabilities, RenderError, TileOutput};
use planetary_core::gpu_colour::{
    ColourTile, ColourWorkload, DEFAULT_ON, ENV_FLAG, RULE_VALUES, TILE_SIZE, generate_tiles,
    generate_tiles_forced, synth_tile,
};
use planetary_core::{Face, PatchId};

fn tiles() -> Vec<ColourTile> {
    let n = 3u32;
    let mut verts = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            verts.push([0.3, 0.5, 0.2, 0.6]);
            verts.push([0.05, 0.2, 0.5, 0.0]);
            verts.push([500.0 + i as f32 * 2.0, 40.0, 90.0 + j as f32 * 2.0, 0.03]);
        }
    }
    vec![ColourTile {
        id: PatchId::new(Face::PosZ, 3, 1, 1).expect("id"),
        n,
        seed: 77,
        texel_m: 0.1,
        verts,
    }]
}

fn compute_caps() -> GpuCapabilities {
    GpuCapabilities {
        compute: true,
        storage_rgba8: true,
        max_storage_buffers_per_stage: 8,
        max_invocations_per_workgroup: 256,
        max_workgroup_size_x: 256,
        ..GpuCapabilities::default()
    }
}

fn cpu(t: &[ColourTile]) -> Vec<Vec<u8>> {
    t.iter()
        .map(|x| synth_tile(RULE_VALUES, x, TILE_SIZE))
        .collect()
}

#[test]
fn flag_is_off_by_default_and_uses_the_cpu_twin() {
    // The benchmark verdict decides the default (ADR-0046): off.
    const _: () = assert!(!DEFAULT_ON);
    if std::env::var(ENV_FLAG).is_ok() {
        println!("SKIP: {ENV_FLAG} is set in this environment");
        return;
    }
    let t = tiles();
    let (out, rep) = generate_tiles(&compute_caps(), &t, |_, _, _| {
        panic!("the kernel must not run with the flag off")
    });
    assert_eq!(rep.path, ComputePath::Cpu);
    assert_eq!(rep.output, TileOutput::StorageTexture);
    assert!(
        rep.notice.as_deref().is_some_and(|n| n.contains("off")),
        "{rep:?}"
    );
    assert_eq!(out, cpu(&t));
}

#[test]
fn no_compute_and_the_all_off_set_fall_back_with_a_notice_and_the_buffer_output() {
    let t = tiles();
    let (out, rep) = generate_tiles_forced(&GpuCapabilities::default(), &t, |_, _, _| {
        panic!("no compute: the kernel must not run")
    });
    assert_eq!(rep.path, ComputePath::Cpu);
    assert_eq!(rep.output, TileOutput::Buffer);
    assert!(
        rep.notice
            .as_deref()
            .is_some_and(|n| n.contains("gpu colour: CPU fallback")),
        "{rep:?}"
    );
    assert_eq!(out, cpu(&t));
    let mut caps = compute_caps();
    caps.max_storage_buffers_per_stage = 3;
    assert!(!ColourWorkload.supported(&caps));
    caps.max_storage_buffers_per_stage = 8;
    assert!(ColourWorkload.supported(&caps));
}

#[test]
fn a_failed_dispatch_falls_back_with_the_reason() {
    let t = tiles();
    let (out, rep) = generate_tiles_forced(&compute_caps(), &t, |_, _, _| {
        Err(RenderError::Backend("device lost".into()))
    });
    assert_eq!(rep.path, ComputePath::Cpu);
    let n = rep.notice.expect("notice");
    assert!(
        n.contains("CPU fallback") && n.contains("dispatch failed") && n.contains("device lost"),
        "{n}"
    );
    assert_eq!(out, cpu(&t));
}

#[test]
fn synthesis_does_not_touch_its_inputs() {
    let t = tiles();
    let before = t.clone();
    let _ = ColourWorkload.cpu(&t);
    assert_eq!(t, before);
}
