//! Asset sidecars (Phase 88, CNT-01, ADR-0104): `<asset>.asset.ron` next to a committed media file
//! records its licence (SPDX id), author, source, generator and attribution. [`check_tree`] lists
//! the files of an assets folder that have no sidecar or an unknown licence; a material map folder
//! is covered by its `source.ron` (ADR-0066) instead.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Licences a committed asset may carry (SPDX ids; extend with an ADR note when a pack needs one).
pub const KNOWN_LICENCES: [&str; 7] = [
    "CC0-1.0",
    "CC-BY-4.0",
    "CC-BY-SA-4.0",
    "MIT",
    "Apache-2.0",
    "MIT OR Apache-2.0",
    "OFL-1.1",
];

/// Extensions of files that need a sidecar (media; the repository's own RON data does not).
const MEDIA: [&str; 11] = [
    "glb", "gltf", "bin", "png", "jpg", "jpeg", "ktx2", "hdr", "exr", "wav", "ogg",
];

/// The content of an `<asset>.asset.ron` file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetSidecar {
    /// SPDX licence expression, one of [`KNOWN_LICENCES`].
    pub licence: String,
    /// Who made it.
    pub author: String,
    /// Where it came from: a URL, or the repository path of the generator that made it.
    pub source: String,
    /// The tool or script that produced the file (`hand-made` when there is none).
    pub generator: String,
    /// The credit line to show where the licence asks for one (may be empty for CC0).
    #[serde(default)]
    pub attribution: String,
}

/// Parse and validate the text of a sidecar.
///
/// # Errors
/// Returns a message when the RON is invalid, a field is empty or the licence is unknown.
pub fn parse_sidecar(text: &str) -> Result<AssetSidecar, String> {
    let s: AssetSidecar = ron::from_str(text).map_err(|e| e.to_string())?;
    for (name, v) in [
        ("author", &s.author),
        ("source", &s.source),
        ("generator", &s.generator),
    ] {
        if v.trim().is_empty() {
            return Err(format!("{name} is empty"));
        }
    }
    if !KNOWN_LICENCES.contains(&s.licence.as_str()) {
        return Err(format!(
            "unknown licence `{}` (known: {KNOWN_LICENCES:?})",
            s.licence
        ));
    }
    if s.licence != "CC0-1.0" && s.licence != "MIT OR Apache-2.0" && s.attribution.trim().is_empty()
    {
        return Err(format!("licence {} needs an attribution line", s.licence));
    }
    Ok(s)
}

/// The sidecar path of `asset`: `model.glb` -> `model.glb.asset.ron`.
pub fn sidecar_path(asset: &Path) -> PathBuf {
    let mut name = asset.file_name().unwrap_or_default().to_os_string();
    name.push(".asset.ron");
    asset.with_file_name(name)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Problems in the assets folder `root`: every media file needs a valid sidecar next to it, or a
/// valid material `source.ron` in its folder; every sidecar must parse. Empty means clean.
pub fn check_tree(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    walk(root, &mut files);
    let mut problems = Vec::new();
    for f in &files {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let rel = f.strip_prefix(root).unwrap_or(f).display().to_string();
        if name.ends_with(".asset.ron") {
            let target = f.with_file_name(name.trim_end_matches(".asset.ron"));
            if !target.exists() {
                problems.push(format!("{rel}: sidecar without an asset"));
            }
            match std::fs::read_to_string(f) {
                Ok(t) => {
                    if let Err(e) = parse_sidecar(&t) {
                        problems.push(format!("{rel}: {e}"));
                    }
                }
                Err(e) => problems.push(format!("{rel}: {e}")),
            }
            continue;
        }
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or_default();
        if !MEDIA.contains(&ext.to_ascii_lowercase().as_str()) {
            continue;
        }
        if sidecar_path(f).exists() {
            continue;
        }
        let folder_source = f.with_file_name("source.ron");
        match std::fs::read_to_string(&folder_source) {
            Ok(t) => {
                if let Ok(v) = ron::from_str::<ron::Value>(&t)
                    && let Some(l) = licence_of(&v)
                    && KNOWN_LICENCES.contains(&l.as_str())
                {
                    continue;
                }
                problems.push(format!("{rel}: source.ron has no known licence"));
            }
            Err(_) => problems.push(format!("{rel}: no {name}.asset.ron next to it")),
        }
    }
    problems
}

fn licence_of(v: &ron::Value) -> Option<String> {
    let ron::Value::Map(m) = v else {
        return None;
    };
    m.iter().find_map(|(k, v)| match (k, v) {
        (ron::Value::String(k), ron::Value::String(v)) if k == "licence" => Some(v.clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"(licence: "CC-BY-4.0", author: "A", source: "https://x.example/a", generator: "blender 4.2", attribution: "A, CC BY 4.0")"#;

    #[test]
    fn a_good_sidecar_parses_and_bad_ones_name_the_problem() {
        assert_eq!(parse_sidecar(GOOD).unwrap().author, "A");
        let bad = GOOD.replace("CC-BY-4.0", "Proprietary");
        assert!(parse_sidecar(&bad).unwrap_err().contains("unknown licence"));
        let empty = GOOD.replace("author: \"A\"", "author: \"\"");
        assert!(parse_sidecar(&empty).unwrap_err().contains("author"));
        let no_credit = GOOD.replace(", attribution: \"A, CC BY 4.0\"", "");
        assert!(
            parse_sidecar(&no_credit)
                .unwrap_err()
                .contains("attribution")
        );
        assert!(parse_sidecar("(licence: \"MIT\")").is_err());
    }

    #[test]
    fn a_tree_is_clean_only_with_a_sidecar_per_media_file() {
        let dir = std::env::temp_dir().join(format!("arc-sidecar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.glb"), b"x").unwrap();
        std::fs::write(dir.join("notes.ron"), b"()").unwrap();
        assert_eq!(check_tree(&dir).len(), 1, "a.glb has no sidecar");
        std::fs::write(sidecar_path(&dir.join("a.glb")), GOOD).unwrap();
        assert!(check_tree(&dir).is_empty());
        std::fs::write(
            sidecar_path(&dir.join("a.glb")),
            GOOD.replace("CC-BY-4.0", "GPL"),
        )
        .unwrap();
        assert_eq!(check_tree(&dir).len(), 1, "unknown licence");
        std::fs::remove_file(dir.join("a.glb")).unwrap();
        assert_eq!(check_tree(&dir).len(), 2, "orphan sidecar and its licence");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
