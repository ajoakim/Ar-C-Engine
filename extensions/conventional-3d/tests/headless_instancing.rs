//! Instance buckets reach the backend through the SDK frame (NullBackend, SDK API only).
#![allow(clippy::result_large_err)]

use conventional_3d::instances::grid_batch;
use conventional_3d::procedural::cube_mesh;
use engine_sdk::prelude::*;
use engine_sdk::{DVec3, Engine, EngineConfig, NullBackend, Runtime};

struct Scatter(usize);

impl App for Scatter {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let cube = cube_mesh(1.0);
        let mesh = res.create_lit_mesh("cube", &cube.vertices, &cube.indices)?;
        let mat = scene.add_material(Material::default())?;
        let batch = grid_batch(
            mesh,
            mat,
            &cube,
            scene.frames.root(),
            DVec3::new(0.0, 0.0, -30.0),
            self.0,
            2.0,
        )
        .map_err(|e| SdkError::App(e.to_string()))?;
        scene.instances.push(batch);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

#[test]
fn a_hundred_thousand_instances_are_one_bucket_on_the_backend() {
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    let mut app = Scatter(100_000);
    rt.setup(&mut app).unwrap();
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    assert_eq!(rt.backend().instance_counts(), (1, 100_000));
    // No per-item draws: the packet carries none, the bucket is the only draw.
    let draws: usize = rt
        .backend()
        .last_frame()
        .map_or(0, |f| f.passes.iter().map(|p| p.draws.len()).sum());
    assert_eq!(draws, 0);
}
