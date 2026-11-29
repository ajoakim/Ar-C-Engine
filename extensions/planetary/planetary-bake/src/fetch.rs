//! Checksummed downloads, gated behind an explicit `--download`.
//!
//! No HTTP client is linked: the transfer is delegated to the system `curl` (resume with `-C -`),
//! because no pure-Rust TLS stack passes the repository's licence and pure-Rust constraints
//! without an exception (ADR-0021, plan 14-01). Verification uses pure-Rust SHA-256. Tests never
//! start a download; they only build the command line and exercise the checksum path.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::catalog::DatasetSpec;
use crate::error::BakeError;
use crate::hash::sha256_file;

#[derive(Clone, Debug)]
pub struct FetchRequest {
    pub spec: &'static DatasetSpec,
    pub cache_dir: PathBuf,
    /// Must be true for anything to be transferred.
    pub download: bool,
    /// Expected SHA-256 supplied by the user (overrides the catalogue pin).
    pub sha256: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FetchOutcome {
    /// Nothing was transferred; `text` says what would happen.
    DryRun { text: String },
    /// The file was already present with a matching or unpinned hash.
    Present {
        path: PathBuf,
        sha256: String,
        pinned: bool,
    },
    /// The file was downloaded.
    Downloaded {
        path: PathBuf,
        sha256: String,
        pinned: bool,
    },
}

/// Command line for the transfer (`curl` is the program, these are its arguments).
pub fn curl_args(url: &str, dest: &Path) -> Vec<String> {
    vec![
        "--location".into(),
        "--fail".into(),
        "--retry".into(),
        "3".into(),
        "--continue-at".into(),
        "-".into(),
        "--output".into(),
        dest.display().to_string(),
        url.into(),
    ]
}

/// Licence and attribution text shown before any download.
pub fn notice(spec: &DatasetSpec) -> String {
    format!(
        "{}\n  url: {}\n  approx. size: {:.1} GB\n  licence: {}\n  attribution: {}\n  redistributable derived tiles: {}\n  note: {}",
        spec.title,
        spec.url,
        spec.approx_bytes as f64 / 1e9,
        spec.licence,
        spec.attribution,
        if spec.redistributable {
            "yes, with attribution"
        } else {
            "no (local bake only)"
        },
        spec.notes
    )
}

pub fn run_fetch(req: &FetchRequest) -> Result<FetchOutcome, BakeError> {
    let dest = req.cache_dir.join(req.spec.file_name);
    let expected = req
        .sha256
        .clone()
        .or_else(|| req.spec.sha256.map(str::to_string));
    if !req.download {
        return Ok(FetchOutcome::DryRun {
            text: format!(
                "{}\n  would download to: {}\n  expected sha256: {}\nNothing was downloaded. Re-run with --download to start the transfer.",
                notice(req.spec),
                dest.display(),
                expected
                    .as_deref()
                    .unwrap_or("(none pinned; pass --sha256 or record the printed hash)")
            ),
        });
    }
    std::fs::create_dir_all(&req.cache_dir)?;
    if dest.exists() {
        let actual = sha256_file(&dest)?;
        match &expected {
            Some(e) if actual.eq_ignore_ascii_case(e.trim()) => {
                return Ok(FetchOutcome::Present {
                    path: dest,
                    sha256: actual,
                    pinned: true,
                });
            }
            None => {
                return Ok(FetchOutcome::Present {
                    path: dest,
                    sha256: actual,
                    pinned: false,
                });
            }
            Some(_) => {} // partial or different: try to resume below, then verify
        }
    }
    let status = Command::new("curl")
        .args(curl_args(req.spec.url, &dest))
        .status()
        .map_err(|e| BakeError::Download(format!("could not start curl: {e}")))?;
    if !status.success() {
        return Err(BakeError::Download(format!("curl exited with {status}")));
    }
    let actual = sha256_file(&dest)?;
    match expected {
        Some(e) if !actual.eq_ignore_ascii_case(e.trim()) => Err(BakeError::Checksum {
            path: dest.display().to_string(),
            expected: e.trim().to_ascii_lowercase(),
            actual,
        }),
        Some(_) => Ok(FetchOutcome::Downloaded {
            path: dest,
            sha256: actual,
            pinned: true,
        }),
        None => Ok(FetchOutcome::Downloaded {
            path: dest,
            sha256: actual,
            pinned: false,
        }),
    }
}
