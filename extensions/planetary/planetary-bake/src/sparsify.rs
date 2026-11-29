//! The `sparsify` command: a sparse copy of a finished height pack (plan 14-05).
//!
//! Every tile at or above `--from-level` whose subtree lies at or below sea level loses its
//! payload; see `planetary_dataset::sparse`. The manifest is rewritten with the new sizes and
//! hashes so `verify` keeps working.

use std::path::Path;

use planetary_dataset::sparse::{SparseReport, sparsify_dir};
use planetary_dataset::{INDEX_FILE, PACK_FILE};

use crate::error::BakeError;
use crate::hash::sha256_file;

fn replace_line(text: &str, key: &str, value: &str) -> String {
    let pat = format!("  \"{key}\": ");
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with(&pat) {
            let comma = if line.trim_end().ends_with(',') {
                ","
            } else {
                ""
            };
            out.push_str(&format!("{pat}{value}{comma}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Writes the sparse pack `dst` from `src` and fixes `dst/manifest.json`.
pub fn run_sparsify(src: &Path, dst: &Path, from_level: u8) -> Result<SparseReport, BakeError> {
    let report = sparsify_dir(src, dst, from_level)?;
    let manifest_path = dst.join("manifest.json");
    if let Ok(m) = std::fs::read_to_string(&manifest_path) {
        let mut m = replace_line(&m, "pack_bytes", &report.pack_bytes.to_string());
        m = replace_line(
            &m,
            "pack_sha256",
            &format!("\"{}\"", sha256_file(&dst.join(PACK_FILE))?),
        );
        m = replace_line(
            &m,
            "index_sha256",
            &format!("\"{}\"", sha256_file(&dst.join(INDEX_FILE))?),
        );
        // Record the sparsification (inserted after the tool line).
        let note = format!(
            "  \"sparse\": \"tiles at level >= {from_level} entirely at or below sea level are absent ({} of {} tiles, {:.1} MB not stored)\",\n",
            report.dropped,
            report.tiles,
            report.dropped_bytes as f64 / 1e6
        );
        if !m.contains("\"sparse\"") {
            m = m.replacen("  \"dataset\"", &format!("{note}  \"dataset\""), 1);
        }
        std::fs::write(&manifest_path, m)?;
    }
    Ok(report)
}
