//! v1.19 (ADR-0114): every photographic texture set under `assets/photo` is CC0 from a library
//! whose terms allow redistribution, names its source, author and retrieval date, is listed in the
//! folder's README, loads, and the whole folder stays inside the size budget.

use std::path::{Path, PathBuf};

use conventional_3d::photo_pack::load_photo_set;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/photo")
}

fn dir_bytes(d: &Path) -> u64 {
    std::fs::read_dir(d)
        .unwrap()
        .flatten()
        .map(|e| e.metadata().unwrap().len())
        .sum()
}

#[test]
fn every_set_is_cc0_attributed_loadable_and_listed() {
    let readme = std::fs::read_to_string(root().join("README.md")).unwrap();
    let mut total = 0;
    let mut n = 0;
    for e in std::fs::read_dir(root()).unwrap().flatten() {
        if !e.path().is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let set = load_photo_set(&root(), &name).unwrap_or_else(|err| panic!("{err}"));
        let s = &set.source;
        assert_eq!(s.licence, "CC0-1.0", "{name}");
        assert!(
            s.source_url.starts_with("https://polyhaven.com/a/")
                || s.source_url.starts_with("https://ambientcg.com/view?id="),
            "{name}: {}",
            s.source_url
        );
        assert!(!s.author.trim().is_empty() && !s.pack.is_empty(), "{name}");
        let d: Vec<&str> = s.retrieved.split('-').collect();
        assert!(
            d.len() == 3 && d[0].len() == 4 && d[1].len() == 2 && d[2].len() == 2,
            "{name}: retrieved {}",
            s.retrieved
        );
        assert!(readme.contains(&format!("`{name}`")), "README lacks {name}");
        // 1K at most, power of two.
        for t in [&set.albedo, &set.normal, &set.orm] {
            assert!(t.width.is_power_of_two() && t.width <= 1024, "{name}");
            assert_eq!(t.width, t.height, "{name}");
        }
        total += dir_bytes(&e.path());
        n += 1;
    }
    assert!(n >= 16, "only {n} sets");
    assert!(total < 45 * 1024 * 1024, "{total} bytes");
}
