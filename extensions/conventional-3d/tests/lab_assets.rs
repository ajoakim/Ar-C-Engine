//! Phase 49 (WIR-01..03): the lab's assets run through graph, residency and scene checks.

use conventional_3d::lab::{Sheet, default_models_dir, parse_sheet};
use conventional_3d::lab_assets::load_sheet_assets;
use conventional_3d::lab_mesh::{material_asset_id, model_asset_id};
use engine_sdk::{FrameRegistry, ResidencyState, SceneError, Uuid};
use std::path::PathBuf;

fn starter() -> PathBuf {
    conventional_3d::lab::default_materials_dir()
}

fn sheet(text: &str) -> Sheet {
    parse_sheet(text).expect("sheet")
}

const WEAR: &str = "(version: 1, materials: [\"stone\", \"brick\", \"stone\"], columns: 3, rows: 1, \
    resolution: (96, 32), models: [None, Some((file: \"rounded_cube.glb\", file_material: false)), \
    Some((file: \"rounded_cube.glb\"))])";

#[test]
fn lab_assets_load_in_closure_order_and_release_through_residency() {
    let mut l = load_sheet_assets(&sheet(WEAR), &starter(), &default_models_dir()).unwrap();
    assert_eq!(l.materials.len(), 3);
    let (stone, brick, cube) = (
        material_asset_id("stone").unwrap(),
        material_asset_id("brick").unwrap(),
        model_asset_id("rounded_cube.glb").unwrap(),
    );
    for id in [stone, brick, cube] {
        assert_eq!(l.state(id), Some(ResidencyState::CpuReady), "{id}");
    }
    // The cube wore brick (slot 1), so it depends on it; the closure lists brick first.
    assert_eq!(l.assets.graph().dependencies(cube), vec![brick]);
    assert_eq!(l.assets.graph().closure(cube).unwrap(), vec![brick, cube]);
    assert!(l.assets.residency().cpu_used_total() > 0);
    assert_eq!(l.release().unwrap(), 3);
    assert_eq!(l.assets.residency().cpu_used_total(), 0);
    assert!(l.assets.graph().is_empty());
    assert_eq!(l.state(cube), None);
}

#[test]
fn failed_load_marks_the_asset_failed() {
    let bad = sheet(
        "(version: 1, materials: [\"stone\"], columns: 1, rows: 1, resolution: (32, 32), \
         models: [Some((file: \"missing.glb\"))])",
    );
    assert!(load_sheet_assets(&bad, &starter(), &default_models_dir()).is_err());
}

#[test]
fn scene_references_resolve_against_the_sheet_assets() {
    let l = load_sheet_assets(&sheet(WEAR), &starter(), &default_models_dir()).unwrap();
    let ok = model_asset_id("rounded_cube.glb").unwrap().as_uuid();
    let gone = model_asset_id("nothing.glb").unwrap().as_uuid();
    let gone2 = Uuid::from_u128(5);
    let frames = FrameRegistry::new();
    let text = |a: &[Uuid]| {
        let ids: Vec<String> = a.iter().map(|u| format!("\"{u}\"")).collect();
        format!(
            "(version:1,entities:[(id:0,parent:None,frame:Some(0),translation:(0.0,0.0,0.0),\
             rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0),meta:(assets:[{}]))])",
            ids.join(",")
        )
    };
    assert!(engine_sdk::load_scene_checked(&text(&[ok]), &frames, l.resolver()).is_ok());
    match engine_sdk::load_scene_checked(&text(&[ok, gone, gone2]), &frames, l.resolver()) {
        Err(SceneError::MissingAssets(v)) => {
            let mut want = vec![gone, gone2];
            want.sort_unstable();
            assert_eq!(v, want);
        }
        other => panic!("{:?}", other.err()),
    }
}
