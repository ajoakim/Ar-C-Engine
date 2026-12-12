//! Headless lit-frame tests on NullBackend (SDK API only).
#![allow(clippy::result_large_err)]

use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, MeshHandle, NullBackend, Runtime};

fn quad(res: &mut Resources<'_>) -> Result<MeshHandle, SdkError> {
    let v = |p: [f32; 3], uv: [f32; 2]| VertexPosNormalUv {
        position: p,
        normal: [0.0, 0.0, 1.0],
        uv,
    };
    res.create_lit_mesh(
        "quad",
        &[
            v([-0.5, -0.5, 0.0], [0.0, 1.0]),
            v([0.5, -0.5, 0.0], [1.0, 1.0]),
            v([0.5, 0.5, 0.0], [1.0, 0.0]),
            v([-0.5, 0.5, 0.0], [0.0, 0.0]),
        ],
        &[0, 1, 2, 0, 2, 3],
    )
}

#[derive(Default)]
struct LitApp {
    mixed: bool,
    texture: Option<engine_sdk::TextureId>,
}

impl App for LitApp {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        scene.camera = Camera::new(WorldPos::from_xyz(root, 0.0, 6.4e6, 2.0)?);
        let mesh = quad(res)?;
        let tex = res.create_texture("checker", 2, 2, &[200; 16])?;
        self.texture = Some(tex);
        let mat = scene.add_material(Material {
            base_color: [0.9, 0.5, 0.2, 1.0],
            base_color_texture: Some(tex),
            ..Material::default()
        })?;
        scene.light = DirectionalLight {
            direction: Vec3::new(0.0, -1.0, 0.0),
            color: [1.0; 3],
            intensity: 1.5,
            ambient: [0.1; 3],
            specular: 0.0,
        };
        scene.items.push(
            RenderItem::new(mesh, WorldPos::from_xyz(root, 0.0, 6.4e6, 0.0)?).with_material(mat),
        );
        if self.mixed {
            let v = |p: [f32; 3]| VertexPosColor {
                position: p,
                color: [1.0; 3],
            };
            let tri = res.create_mesh(
                "tri",
                &[v([-0.5, 0.0, 0.0]), v([0.5, 0.0, 0.0]), v([0.0, 0.5, 0.0])],
            )?;
            scene.items.push(RenderItem::new(
                tri,
                WorldPos::from_xyz(root, 1.0, 6.4e6, 0.0)?,
            ));
        }
        Ok(())
    }

    fn update(&mut self, _dt: f64, _scene: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn runtime() -> Runtime<NullBackend> {
    Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap()
}

#[test]
fn headless_lit_frame_carries_material_texture_light() {
    let mut rt = runtime();
    let mut app = LitApp::default();
    rt.setup(&mut app).unwrap();
    rt.frame(&mut app, 0.016).unwrap();
    let frame = rt.backend().last_frame().unwrap();
    let draws = &frame.passes[0].draws;
    assert_eq!(draws.len(), 1);
    assert_eq!(draws[0].texture, app.texture);
    assert_eq!(draws[0].base_color, [0.9, 0.5, 0.2, 1.0]);
    assert_eq!(frame.light, rt.scene().light);
    assert!(draws[0].mvp.is_finite());
}

#[test]
fn headless_mixed_scene_uses_two_pipelines() {
    let mut rt = runtime();
    let mut app = LitApp {
        mixed: true,
        ..Default::default()
    };
    rt.setup(&mut app).unwrap();
    rt.frame(&mut app, 0.016).unwrap();
    let draws = &rt.backend().last_frame().unwrap().passes[0].draws;
    assert_eq!(draws.len(), 2);
    assert_ne!(draws[0].pipeline, draws[1].pipeline);
    // unlit, lit, (since 07.1-21) the lit morph pipeline and (since 14-03) the colour morph
    // pipeline are registered up front (the instanced pipeline only once buckets are submitted).
    assert_eq!(rt.backend().pipeline_count(), 4);
}

mod lights {
    use engine_sdk::prelude::*;
    use engine_sdk::{Engine, EngineConfig, Light, NullBackend, Runtime};

    struct Lit(bool);

    impl App for Lit {
        fn setup(&mut self, _r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
            let root = s.frames.root();
            s.camera = Camera::new(WorldPos::from_xyz(root, 1.0e6, 0.0, 0.0)?);
            if self.0 {
                s.clusters.enabled = true;
                s.lights.push(Light::Point {
                    position: WorldPos::from_xyz(root, 1.0e6 + 3.0, 2.0, -1.0)?,
                    color: [1.0, 0.5, 0.25],
                    intensity: 2.0,
                    range: 10.0,
                });
                s.lights.push(Light::Directional {
                    direction: Vec3::new(0.0, -1.0, 0.0),
                    color: [1.0; 3],
                    intensity: 0.5,
                });
            }
            Ok(())
        }

        fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
            AppControl::Continue
        }
    }

    fn run(with_lights: bool) -> NullBackend {
        let mut app = Lit(with_lights);
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new())
            .expect("runtime");
        rt.setup(&mut app).expect("setup");
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        std::mem::replace(rt.backend_mut(), NullBackend::new())
    }

    #[test]
    fn lights_reach_the_backend_camera_relative() {
        let b = run(true);
        let l = b.lights();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].position, Vec3::new(3.0, 2.0, -1.0));
        assert_eq!(l[0].color, [2.0, 1.0, 0.5]);
        assert_eq!(l[1].direction, Vec3::NEG_Y);
    }

    #[test]
    fn an_app_without_lights_sends_none() {
        assert!(run(false).lights().is_empty());
        assert!(run(false).lighting().is_empty());
    }

    #[test]
    fn the_cluster_flag_sends_a_cluster_frame() {
        let frame = run(true).lighting().cluster.expect("cluster frame");
        assert_eq!(frame.settings.grid, [16, 9, 24]);
    }
}
