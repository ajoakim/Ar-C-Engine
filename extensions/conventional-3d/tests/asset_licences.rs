//! CNT-02 (ADR-0104): every committed media file under `assets/` has a valid sidecar with a known
//! licence (or sits in a material folder with its `source.ron`).

use std::path::Path;

use conventional_3d::asset_sidecar::check_tree;

#[test]
fn every_committed_asset_has_a_sidecar_with_a_known_licence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let problems = check_tree(&root);
    assert!(
        problems.is_empty(),
        "asset problems:\n{}",
        problems.join("\n")
    );
}
