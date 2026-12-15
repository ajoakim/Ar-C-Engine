//! `docs/sdk-usage.md` names every flag and environment variable of the village program, so the
//! documentation cannot fall behind it.

use std::path::Path;

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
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
fn every_flag_and_variable_is_in_the_usage_doc() {
    let doc = read("../../docs/sdk-usage.md");
    assert!(
        doc.contains("--bin village"),
        "the village has no command in the doc"
    );
    let found = flags(&read("src/main.rs"));
    assert!(found.len() >= 8, "flag scan found {found:?}");
    for f in found {
        assert!(
            doc.contains(&format!("`{f}")),
            "flag {f} is not in docs/sdk-usage.md"
        );
    }
    for var in ["ARC_REQUIRE_ADAPTER", "ARC_SCENE_PNG_DIR"] {
        assert!(doc.contains(var), "{var} is not in docs/sdk-usage.md");
    }
}
