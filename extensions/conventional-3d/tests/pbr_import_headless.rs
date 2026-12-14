//! A glTF with PBR maps uploads on the null backend (headless runs of Blender-exported models
//! keep working) and takes the PBR path; a base-colour-only glTF stays on the plain path
//! (Phase 86, ADR-0102).
#![allow(clippy::result_large_err)]

mod support;

use conventional_3d::scene_builder::upload_model;
use conventional_3d::{ImportedModel, import_gltf_slice};
use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime};
use support::gltf_pbr::{glb_with_maps, maps};

struct Upload {
    model: ImportedModel,
    materials: usize,
    textured: bool,
}

impl App for Upload {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let before = scene.materials.len();
        let up = upload_model(res, scene, &self.model)?;
        self.materials = scene.materials.len() - before;
        let (_, id) = up.meshes[0];
        self.textured = scene.materials.get(id)?.base_color_texture.is_some();
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn upload(glb: &[u8]) -> Upload {
    let model = import_gltf_slice(glb).expect("import");
    let mut app = Upload {
        model,
        materials: 0,
        textured: false,
    };
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    rt.setup(&mut app).expect("setup");
    app
}

#[test]
fn a_pbr_gltf_uploads_headless_and_a_plain_one_is_unchanged() {
    let pbr = upload(&glb_with_maps(&maps()));
    assert_eq!(pbr.materials, 1);
    assert!(pbr.textured);
    let m = &pbr.model.materials[0];
    assert!(conventional_3d::material_pbr::needs_pbr(m));
    let plain = upload(&support::textured_cube_glb());
    assert_eq!(plain.materials, 1);
    assert!(plain.textured);
    assert!(!conventional_3d::material_pbr::needs_pbr(
        &plain.model.materials[0]
    ));
}
