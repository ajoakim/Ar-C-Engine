//! `LodBatch::select` splits instances by distance into per-level batches (Phase 84, ADR-0100).
//! Lives here, not in the crate, because it needs backend handles and the crate itself uses the
//! SDK only (`sdk_only`).
#![allow(clippy::result_large_err)]

use conventional_3d::foliage::conifer;
use conventional_3d::mesh_lod::{LodBatch, LodMeshLevel, LodView, build_chain};
use engine_render::RenderBackend;
use engine_sdk::{DVec3, InstanceTransform, MaterialId, MeshHandle, Vec3};

#[test]
fn a_batch_splits_by_distance_and_draws_fewer_triangles() {
    let frames = engine_sdk::FrameRegistry::new();
    let item = |x: f64| InstanceTransform {
        position: engine_sdk::WorldPos::new(frames.root(), DVec3::new(x, 0.0, 0.0)).unwrap(),
        rotation: engine_sdk::Quat::IDENTITY,
        scale: Vec3::ONE,
    };
    let m = conifer(9.0, 4).mesh;
    let chain = build_chain(&m, &[0.5, 0.2]).unwrap();
    let mut backend = engine_sdk::NullBackend::new();
    let levels: Vec<LodMeshLevel> = chain
        .iter()
        .enumerate()
        .map(|(i, l)| LodMeshLevel {
            mesh: {
                let buf = backend
                    .create_buffer(
                        &engine_render::BufferDesc {
                            label: "lod",
                            usage: engine_render::BufferUsage::Vertex,
                        },
                        &[0u8; 32],
                    )
                    .unwrap();
                let _ = i;
                MeshHandle::new(engine_sdk::VertexLayout::PosNormalUv, buf, 1)
            },
            bound_center: Vec3::ZERO,
            bound_radius: 5.0,
            error: l.error,
            triangles: l.triangles,
        })
        .collect();
    let items = vec![item(5.0), item(1500.0), item(30000.0)];
    let mut b = LodBatch::new(levels, MaterialId::DEFAULT, items).unwrap();
    let out = b.select(
        DVec3::ZERO,
        &LodView {
            pixels_per_metre: 1000.0,
            threshold_px: 2.0,
            hysteresis: 0.2,
        },
    );
    assert!(out.len() >= 2, "{} batches", out.len());
    assert_eq!(out.iter().map(|o| o.items.len()).sum::<usize>(), 3);
    assert!(b.triangles_last() < 3 * chain[0].triangles);
}

#[test]
fn the_selection_is_kept_inside_a_cell_and_redone_outside_it() {
    let frames = engine_sdk::FrameRegistry::new();
    let mut backend = engine_sdk::NullBackend::new();
    let mut level = |error: f32| LodMeshLevel {
        mesh: {
            let buf = backend
                .create_buffer(
                    &engine_render::BufferDesc {
                        label: "lod",
                        usage: engine_render::BufferUsage::Vertex,
                    },
                    &[0u8; 32],
                )
                .unwrap();
            MeshHandle::new(engine_sdk::VertexLayout::PosNormalUv, buf, 1)
        },
        bound_center: Vec3::ZERO,
        bound_radius: 1.0,
        error,
        triangles: 10,
    };
    let items = (0..50)
        .map(|i| InstanceTransform {
            position: engine_sdk::WorldPos::new(
                frames.root(),
                DVec3::new(f64::from(i) * 2.0, 0.0, 0.0),
            )
            .unwrap(),
            rotation: engine_sdk::Quat::IDENTITY,
            scale: Vec3::ONE,
        })
        .collect();
    let mut b = LodBatch::new(vec![level(0.0), level(0.4)], MaterialId::DEFAULT, items).unwrap();
    let v = LodView {
        pixels_per_metre: 1000.0,
        threshold_px: 6.0,
        hysteresis: 0.2,
    };
    let counts =
        |o: &[engine_sdk::InstanceBatch]| o.iter().map(|b| b.items.len()).collect::<Vec<_>>();
    let a = b.select(DVec3::new(0.01, 0.0, 0.0), &v);
    assert_eq!(
        a,
        b.select(DVec3::new(0.2, 0.0, 0.0), &v),
        "same cell, same answer"
    );
    // Far away in another cell every instance is the coarse level.
    let far = b.select(DVec3::new(-900.0, 0.0, 0.0), &v);
    assert_ne!(counts(&a), counts(&far));
    assert_eq!(counts(&far), vec![50]); // A new cell with the same selection hands the renderer the same `Arc` (nothing to convert or
    // upload again, ADR-0162); a selection that changed does not.
    let moved = b.select(DVec3::new(-900.5, 0.0, 0.0), &v);
    assert!(std::sync::Arc::ptr_eq(&far[0].items, &moved[0].items));
    assert!(!std::sync::Arc::ptr_eq(&a[0].items, &far[0].items));
}
