//! The crate depends only on `rhai` and `thiserror`, knows no engine crate, and reads no clock
//! (ADR-0087); the only file-system use is the watcher's metadata and read.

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
    assert_eq!(keys, ["rhai", "thiserror"]);
}

#[test]
fn sources_read_no_wall_clock_and_the_manifest_keeps_the_sandbox_features() {
    for f in ["error.rs", "script.rs", "value.rs", "watch.rs", "lib.rs"] {
        let code = fs::read_to_string(root().join("src").join(f)).unwrap();
        assert!(!code.contains("Instant"), "{f}");
        assert!(!code.contains("SystemTime::now"), "{f}");
    }
    // The workspace pins rhai without `unchecked` (it removes the operation limit) and with
    // `no_time` and `no_module` (no clock, no `import`).
    let ws = fs::read_to_string(root().join("../../../Cargo.toml")).unwrap();
    let line = ws.lines().find(|l| l.starts_with("rhai = ")).unwrap();
    assert!(
        line.contains("no_time") && line.contains("no_module"),
        "{line}"
    );
    assert!(
        !line.contains("unchecked") && !line.contains("\"default\""),
        "{line}"
    );
}
