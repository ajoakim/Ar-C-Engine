//! Phase 48 (IMP-01, IMP-03): the Blender-made sample GLB in a lab slot.

use std::path::{Path, PathBuf};

use conventional_3d::ImportError;
use conventional_3d::import::import_gltf_path;
use conventional_3d::lab::{
    LabError, Sheet, default_models_dir, load_sheet_slots, parse_sheet, render_sheet,
};
use conventional_3d::lab_mesh::{compute_tangents, load_model};

fn models() -> PathBuf {
    default_models_dir()
}

#[test]
fn sample_glb_maps_onto_the_lab_material() {
    let model = load_model(&models(), "rounded_cube.glb").expect("sample imports");
    assert!(
        (500..5000).contains(&model.mesh.tris.len()),
        "{} triangles",
        model.mesh.tris.len()
    );
    // Fitted to the unit bounding sphere.
    let far = model
        .mesh
        .tris
        .iter()
        .flatten()
        .map(|v| v.p.iter().map(|c| c * c).sum::<f32>().sqrt())
        .fold(0.0f32, f32::max);
    assert!((far - 1.0).abs() < 1e-4, "radius {far}");
    let m = model.material.expect("the sample has a material");
    assert!(m.albedo.is_some() && m.normal.is_some());
    assert!(
        m.roughness.is_none() && m.metallic.is_none(),
        "no metallic-roughness map"
    );
    assert!(
        (m.file.roughness - 0.35).abs() < 1e-3,
        "roughness {}",
        m.file.roughness
    );
    assert!(m.file.metallic < 1e-3);
}

/// Blender wrote tangents; the ones computed from positions and UVs agree with them, which pins
/// the handedness and the `v` direction of `compute_tangents` to the glTF convention.
#[test]
fn computed_tangents_agree_with_blenders() {
    let model = import_gltf_path(&models().join("rounded_cube.glb")).expect("import");
    let mut checked = 0;
    for m in &model.meshes {
        let file = m
            .tangents
            .as_ref()
            .expect("the sample was exported with tangents");
        let p: Vec<_> = m.vertices.iter().map(|v| v.position).collect();
        let n: Vec<_> = m.vertices.iter().map(|v| v.normal).collect();
        let uv: Vec<_> = m.vertices.iter().map(|v| v.uv).collect();
        let ours = compute_tangents(&p, &n, &uv, &m.indices);
        let good = file
            .iter()
            .zip(&ours)
            .filter(|(a, b)| {
                let dot: f32 = (0..3).map(|i| a[i] * b[i]).sum();
                dot > 0.97 && a[3] == b[3]
            })
            .count();
        assert!(
            good * 100 >= file.len() * 97,
            "{good} of {} tangents agree",
            file.len()
        );
        checked += file.len();
    }
    assert!(checked > 0);
}

fn sheet_with(models: &str) -> Sheet {
    parse_sheet(&format!(
        "(version: 1, materials: [\"stone\"], models: [{models}], columns: 1, rows: 1, \
         resolution: (96, 96))"
    ))
    .expect("sheet parses")
}

fn starter() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/materials")
}

#[test]
fn a_model_slot_renders_something_other_than_the_sphere() {
    let with = sheet_with("Some((file: \"rounded_cube.glb\"))");
    let mats = load_sheet_slots(&with, &starter(), &models()).expect("load");
    assert!(mats[0].mesh.is_some());
    let cube = render_sheet(&with, &mats).expect("render");
    let sphere_sheet = Sheet::single("stone", 96);
    let sphere_mats = load_sheet_slots(&sphere_sheet, &starter(), &models()).unwrap();
    assert_ne!(cube, render_sheet(&sphere_sheet, &sphere_mats).unwrap());
    assert_eq!(cube, render_sheet(&with, &mats).unwrap(), "deterministic");
    // A corner of the cell is background, the middle is the model.
    assert!(cube.rgb[..3].iter().all(|c| *c == 0));
    assert!(cube.rgb[(48 * 96 + 48) * 3..][..3].iter().any(|c| *c > 0));
}

#[test]
fn import_errors_are_typed_and_name_the_file() {
    for (file, want) in [
        ("missing.glb", "io"),
        ("../x.glb", "uri"),
        ("rounded_cube.glb/../x.glb", "uri"),
    ] {
        let sheet = sheet_with(&format!("Some((file: \"{file}\"))"));
        let e = load_sheet_slots(&sheet, &starter(), &models()).unwrap_err();
        match (&e, want) {
            (
                LabError::Model {
                    source: ImportError::Io(_),
                    ..
                },
                "io",
            )
            | (
                LabError::Model {
                    source: ImportError::UnsupportedUri(_),
                    ..
                },
                "uri",
            ) => {}
            _ => panic!("{file}: {e:?}"),
        }
        assert!(e.to_string().contains(file), "{e}");
    }
}

#[test]
fn a_garbage_file_is_a_gltf_error_not_a_panic() {
    let dir = std::env::temp_dir().join("arc_lab_model_garbage");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bad.glb"), b"glTF this is not a model").unwrap();
    let sheet = sheet_with("Some((file: \"bad.glb\"))");
    let e = load_sheet_slots(&sheet, &starter(), &dir).unwrap_err();
    assert!(
        matches!(
            e,
            LabError::Model {
                source: ImportError::Gltf(_),
                ..
            }
        ),
        "{e:?}"
    );
}

#[test]
fn named_material_overrides_the_file_material() {
    let sheet = sheet_with("Some((file: \"rounded_cube.glb\", file_material: false))");
    let mats = load_sheet_slots(&sheet, &starter(), &models()).unwrap();
    assert_eq!(mats[0].name, "stone");
    assert!(mats[0].mesh.is_some());
}

#[test]
fn more_models_than_materials_is_a_bad_sheet() {
    let e = parse_sheet(
        "(version: 1, materials: [\"stone\"], models: [None, None], columns: 1, rows: 1, \
         resolution: (64, 64))",
    )
    .unwrap_err();
    assert!(matches!(e, LabError::BadValue(_)), "{e:?}");
}
