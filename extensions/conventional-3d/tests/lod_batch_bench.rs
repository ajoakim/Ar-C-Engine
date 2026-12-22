//! CPU cost of `LodBatch::select` for the village's meadow grass (v1.32, ADR-0145): about 25,000
//! tufts, selected every frame. Informational in a debug build; in release the budget is pinned
//! loosely (run with `cargo test --release -p conventional-3d --test lod_batch_bench -- --nocapture`).
#![allow(clippy::result_large_err)]

use std::time::Instant;

use conventional_3d::mesh_lod::{LodBatch, LodMeshLevel, LodView};
use engine_render::RenderBackend;
use engine_sdk::{DVec3, InstanceTransform, MaterialId, MeshHandle, Quat, Vec3};

fn grass(n: usize) -> LodBatch {
    let frames = engine_sdk::FrameRegistry::new();
    let mut backend = engine_sdk::NullBackend::new();
    let levels: Vec<LodMeshLevel> = [(0.0, 128), (0.12, 28), (0.5, 6)]
        .into_iter()
        .map(|(error, triangles)| LodMeshLevel {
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
            bound_radius: 0.5,
            error,
            triangles,
        })
        .collect();
    let side = (n as f64).sqrt().ceil() as usize;
    let items = (0..n)
        .map(|i| InstanceTransform {
            position: engine_sdk::WorldPos::new(
                frames.root(),
                DVec3::new((i % side) as f64 * 0.8, 0.0, (i / side) as f64 * 0.8),
            )
            .unwrap(),
            rotation: Quat::IDENTITY,
            scale: Vec3::splat(1.0),
        })
        .collect();
    LodBatch::new(levels, MaterialId::DEFAULT, items).unwrap()
}

fn per_frame(step_m: f64) -> f64 {
    let mut b = grass(25_000);
    let v = LodView {
        pixels_per_metre: 1000.0,
        threshold_px: 6.0,
        hysteresis: 0.2,
    };
    let frames = 60;
    let t = Instant::now();
    let mut drawn = 0;
    for f in 0..frames {
        let cam = DVec3::new(60.0 + f64::from(f) * step_m, 1.7, 60.0);
        drawn += b
            .select(cam, &v)
            .iter()
            .map(|o| o.items.len())
            .sum::<usize>();
    }
    assert_eq!(drawn, 25_000 * frames as usize);
    t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames)
}

#[test]
fn selecting_the_meadow_grass_costs_a_small_part_of_a_frame() {
    // Walking (a cell is crossed every few frames) and running past every frame.
    let (walk, cold) = (per_frame(0.05), per_frame(1.0));
    println!(
        "lod select of 25000 tufts: {walk:.3} ms per frame walking, {cold:.3} ms with a new cell every frame"
    );
    if !cfg!(debug_assertions) {
        assert!(walk < 4.0 && cold < 8.0, "{walk} {cold} ms per frame");
    }
}
