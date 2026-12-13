//! Allocations per headless frame (`NullBackend`, one mesh, one draw): the baseline recorded in
//! ADR-0054 before any per-frame arena. Run `cargo test -p alloc-bench -- --nocapture`.
#![allow(clippy::result_large_err)]

use alloc_bench::{Counting, snapshot};
use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime};

#[global_allocator]
static A: Counting = Counting;

struct Tri;
impl App for Tri {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let v = |p: [f32; 3]| VertexPosColor {
            position: p,
            color: [1.0; 3],
        };
        let mesh = res.create_mesh(
            "tri",
            &[
                v([-0.5, -0.4, 0.0]),
                v([0.5, -0.4, 0.0]),
                v([0.0, 0.5, 0.0]),
            ],
        )?;
        let root = scene.frames.root();
        scene.camera = Camera::new(WorldPos::from_xyz(root, 0.0, 0.0, 2.0)?);
        scene.items.push(RenderItem::new(
            mesh,
            WorldPos::from_xyz(root, 0.0, 0.0, 0.0)?,
        ));
        Ok(())
    }
    fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

#[test]
fn per_frame_allocations_are_counted() {
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    let mut app = Tri;
    rt.setup(&mut app).unwrap();
    for _ in 0..20 {
        rt.frame(&mut app, 0.016).unwrap();
    }
    const N: u64 = 200;
    let s0 = snapshot();
    for _ in 0..N {
        rt.frame(&mut app, 0.016).unwrap();
    }
    let s1 = snapshot();
    let (allocs, bytes) = (s1.allocs - s0.allocs, s1.bytes - s0.bytes);
    println!("per frame: {} allocations, {} bytes", allocs / N, bytes / N);
    // NullBackend keeps every frame it records, so its own growth is part of this number.
    assert!(allocs > 0, "the counting allocator is not installed");
}
