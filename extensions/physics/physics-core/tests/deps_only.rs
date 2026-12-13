//! PHY-01: the crate depends only on `engine-math`, `engine-core`, `ron`, `serde` and `thiserror`,
//! and never reads a wall clock (ADR-0073).

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn manifest_dependencies_are_pinned() {
    let text = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let mut in_deps = false;
    let mut keys = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_deps = line == "[dependencies]" || line == "[dev-dependencies]";
            continue;
        }
        if in_deps && !line.is_empty() && !line.starts_with('#') {
            keys.push(line.split(['.', '=', ' ']).next().unwrap().to_owned());
        }
    }
    keys.sort();
    assert_eq!(
        keys,
        ["engine-core", "engine-math", "ron", "serde", "thiserror"]
    );
}

#[test]
fn sources_use_no_clock_hash_map_or_libm_transcendentals() {
    let mut files = vec![root().join("src")];
    let mut checked = 0;
    while let Some(p) = files.pop() {
        if p.is_dir() {
            files.extend(fs::read_dir(&p).unwrap().flatten().map(|e| e.path()));
        } else if p.extension().is_some_and(|x| x == "rs") {
            let code = fs::read_to_string(&p).unwrap();
            let code: String = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect();
            for banned in [
                "Instant",
                "SystemTime",
                "HashMap",
                "HashSet",
                ".sin(",
                ".cos(",
                ".tan(",
                ".atan",
                ".acos(",
                ".asin(",
                ".exp(",
                ".ln(",
                ".log",
                ".powf(",
                ".powi(",
                ".cbrt(",
                "thread",
                "rayon",
            ] {
                assert!(!code.contains(banned), "{} uses `{banned}`", p.display());
            }
            checked += 1;
        }
    }
    assert!(checked >= 5);
}
