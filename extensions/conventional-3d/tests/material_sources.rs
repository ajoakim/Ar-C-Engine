//! TEX-03 (ADR-0066): every material folder carries a licence sidecar, the folder's README names
//! it, and the checked-in real scans are CC0 packs from ambientCG.

use std::path::Path;

use conventional_3d::load_material_named;

fn materials() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/materials")
}

fn folders() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(materials())
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    v.sort();
    v
}

#[test]
fn every_map_folder_has_a_loadable_licence_sidecar() {
    let readme = std::fs::read_to_string(materials().join("README.md")).unwrap();
    let names = folders();
    assert!(names.len() >= 15, "starter plus real set: {names:?}");
    for name in names {
        let m = load_material_named(&materials(), &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let s = m
            .source
            .unwrap_or_else(|| panic!("{name}: no source.ron next to the maps"));
        assert!(!s.licence.is_empty() && !s.credit.is_empty() && !s.pack.is_empty());
        assert!(
            s.source_url.starts_with("https://"),
            "{name}: {}",
            s.source_url
        );
        assert!(
            readme.contains(&name),
            "materials/README.md does not list {name}"
        );
        if s.licence == "CC0-1.0" {
            assert!(
                s.source_url.starts_with("https://ambientcg.com/"),
                "{name}: CC0 scans are ambientCG packs"
            );
            assert!(m.albedo.is_some() && m.normal.is_some() && m.roughness.is_some());
        } else {
            assert_eq!(s.licence, "MIT OR Apache-2.0", "{name}");
        }
    }
}

#[test]
fn the_real_set_is_nine_cc0_materials_within_the_size_budget() {
    let mut real = 0;
    let mut bytes = 0u64;
    for name in folders() {
        let m = load_material_named(&materials(), &name).unwrap();
        if m.source.is_some_and(|s| s.licence == "CC0-1.0") {
            real += 1;
            for e in std::fs::read_dir(materials().join(&name))
                .unwrap()
                .flatten()
            {
                bytes += e.metadata().unwrap().len();
            }
        }
    }
    assert_eq!(real, 9);
    assert!(bytes < 25 * 1024 * 1024, "{bytes} bytes of CC0 maps");
}
