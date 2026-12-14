//! GAT-08: `docs/sdk-usage.md` names every flag, environment variable and script function the
//! scripting and material programs have, so the documentation cannot fall behind them.

use std::path::Path;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn usage_doc() -> String {
    read("../../docs/sdk-usage.md")
}

/// Every `"--flag"` literal in a source file.
fn flags(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find("\"--") {
        rest = &rest[i + 1..];
        let end = rest.find('"').unwrap();
        let flag = &rest[..end];
        if flag.len() > 2
            && flag[2..]
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '-')
        {
            out.push(flag.to_owned());
        }
        rest = &rest[end..];
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn every_example_flag_is_in_the_usage_doc() {
    let doc = usage_doc();
    for ex in ["scripted_scene", "scripted_pool", "material_demo"] {
        let src = read(&format!("examples/{ex}.rs"));
        assert!(
            doc.contains(&format!("--example {ex}")),
            "{ex} has no command in the doc"
        );
        let found = flags(&src);
        assert!(found.len() >= 5, "{ex}: flag scan found {found:?}");
        for f in found {
            assert!(
                doc.contains(&format!("`{f}")),
                "{ex}: flag {f} is not in docs/sdk-usage.md"
            );
        }
    }
}

#[test]
fn every_script_function_is_in_the_usage_doc() {
    let doc = usage_doc();
    for f in scripted_demos::HOST_FNS
        .iter()
        .chain(scripted_demos::POOL_FNS)
    {
        assert!(
            doc.contains(&format!("`{}", f.name)),
            "script function `{}` is not in docs/sdk-usage.md",
            f.name
        );
    }
    // The entry points of the scripts.
    for entry in [
        "on_init",
        "on_tick",
        "on_input",
        "on_reload",
        "on_shot_end",
        "on_ready",
    ] {
        assert!(doc.contains(entry), "{entry}");
    }
}

#[test]
fn the_environment_variables_and_the_gate_are_documented() {
    let doc = usage_doc();
    for v in [
        "ARC_UPDATE_GOLDENS",
        "ARC_PHYSICS_PNG_DIR",
        "ARC_REQUIRE_ADAPTER",
    ] {
        assert!(doc.contains(v), "{v}");
    }
    assert!(doc.contains("scripts/update-scripting-goldens.sh"));
    assert!(
        root()
            .join("../../scripts/update-scripting-goldens.sh")
            .exists()
    );
    assert!(root().join("../../docs/scripting-visual-gate.md").exists());
    // Every environment variable the tests read is one of those.
    for f in ["tests/live.rs", "tests/gate.rs"] {
        let src = read(f);
        let mut rest = src.as_str();
        while let Some(i) = rest.find("\"ARC_") {
            rest = &rest[i + 1..];
            let name = &rest[..rest.find('"').unwrap()];
            // A variable name on its own, not a message that mentions one.
            if name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                assert!(doc.contains(name), "{f}: {name} is not documented");
            }
        }
    }
}
