//! Licence record consistency (DATA-06): every catalogue entry carries a licence and credit, the
//! repository-root `THIRD_PARTY_DATA.md` names every id, and git tracks no dataset pack or raster.

use std::path::Path;
use std::process::Command;

use planetary_bake::catalog::CATALOG;

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn catalogue_entries_have_licence_attribution_and_a_record() {
    let record = std::fs::read_to_string(repo_root().join("THIRD_PARTY_DATA.md"))
        .expect("THIRD_PARTY_DATA.md at the repository root");
    assert!(!CATALOG.is_empty());
    for d in CATALOG {
        assert!(!d.licence.trim().is_empty(), "{}: empty licence", d.id);
        assert!(
            !d.attribution.trim().is_empty(),
            "{}: empty attribution",
            d.id
        );
        assert!(
            record.contains(d.id),
            "THIRD_PARTY_DATA.md does not mention {}",
            d.id
        );
    }
}

#[test]
fn no_dataset_pack_or_raster_is_tracked() {
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo_root())
        .args(["ls-files", "-z"])
        .output()
    else {
        return; // git unavailable
    };
    if !out.status.success() {
        return; // not a git checkout (e.g. a source tarball)
    }
    let root = repo_root();
    let mut fixture_bytes = 0u64;
    for p in String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
    {
        let in_fixtures = p.starts_with("extensions/planetary/planetary-dataset/tests/fixtures/");
        let lower = p.to_ascii_lowercase();
        let dataset = [".pack", ".tif", ".tiff"]
            .iter()
            .any(|e| lower.ends_with(e));
        assert!(
            !dataset || in_fixtures,
            "tracked dataset file outside the fixtures: {p}"
        );
        if in_fixtures {
            fixture_bytes += std::fs::metadata(root.join(p))
                .map(|m| m.len())
                .unwrap_or(0);
        }
    }
    assert!(
        fixture_bytes < 5_000_000,
        "tracked fixtures are {fixture_bytes} bytes"
    );
}
