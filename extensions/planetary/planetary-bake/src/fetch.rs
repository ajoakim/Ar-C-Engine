//! Checksummed downloads, gated behind an explicit `--download`.
//!
//! No HTTP client is linked: the transfer is delegated to the system `curl` (resume with `-C -`),
//! because no pure-Rust TLS stack passes the repository's licence and pure-Rust constraints
//! without an exception (ADR-0021, plan 14-01). Verification uses pure-Rust SHA-256. Transfers go
//! to `<name>.part` and are renamed to the final name only once the size check passes, so a
//! truncated transfer can never be mistaken for a finished file. Tests never start a download;
//! they exercise the command line, the pure decision function and the checksum path.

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
    /// Exact complete size when already known; `None` asks the server (HEAD request).
    pub exact_size: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FetchOutcome {
    /// Nothing was transferred; `text` says what would happen.
    DryRun { text: String },
    /// The file was already present, complete by size, with a matching or unpinned hash.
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

/// Command line for the transfer (`curl` is the program, these are its arguments). With `resume`
/// the transfer continues `dest` (`-C -`); without it the file is written from the start.
pub fn curl_args(url: &str, dest: &Path, resume: bool) -> Vec<String> {
    let mut v: Vec<String> = [
        "--location",
        "--fail",
        "--retry",
        "10",
        "--retry-all-errors",
        "--retry-delay",
        "5",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if resume {
        v.push("--continue-at".into());
        v.push("-".into());
    }
    v.push("--output".into());
    v.push(dest.display().to_string());
    v.push(url.into());
    v
}

/// What to do about the file in the cache.
#[derive(Debug, PartialEq, Eq)]
pub enum FetchAction {
    /// Complete by size: verify its hash, do not transfer.
    Skip,
    /// Present but smaller than expected: treat as partial and continue it.
    Resume,
    /// Absent: start a new transfer.
    Download,
    /// Cannot be a valid copy (larger than the size the server reports).
    Error(String),
}

/// True when `size` is a complete file: equal to the exact size when known, else at least `min`.
pub fn size_complete(size: u64, exact: Option<u64>, min: u64) -> bool {
    match exact {
        Some(e) => size == e,
        None => size >= min,
    }
}

/// Pure decision for an existing final file of `existing` bytes. A pinned hash is only checked
/// after `Skip`, by hashing; a file failing the size check is never hashed or reported present.
pub fn decide(existing: Option<u64>, exact: Option<u64>, min: u64) -> FetchAction {
    match existing {
        None => FetchAction::Download,
        Some(sz) if size_complete(sz, exact, min) => FetchAction::Skip,
        Some(sz) => match exact {
            Some(e) if sz > e => FetchAction::Error(format!(
                "existing file is {sz} bytes but the server reports {e}; it is not a valid copy, delete it and retry"
            )),
            _ => FetchAction::Resume,
        },
    }
}

/// Content-Length of the final response after redirects, via `curl --head`. `None` when unavailable.
fn head_content_length(url: &str) -> Option<u64> {
    let out = Command::new("curl")
        .args(["--silent", "--head", "--location", "--fail", url])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_content_length(&String::from_utf8_lossy(&out.stdout))
}

/// Last `Content-Length` header in a (possibly multi-response) header dump.
pub fn parse_content_length(headers: &str) -> Option<u64> {
    headers
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") {
                v.trim().parse::<u64>().ok()
            } else {
                None
            }
        })
        .next_back()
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
    let part = dest.with_file_name(format!("{}.part", req.spec.file_name));
    let min = req.spec.min_bytes;
    let size_of = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
    let exact = req.exact_size.or_else(|| head_content_length(req.spec.url));
    match exact {
        Some(e) => println!("server reports {e} bytes"),
        None => println!("server size unknown; requiring at least {min} bytes"),
    }
    match decide(size_of(&dest), exact, min) {
        FetchAction::Error(m) => return Err(BakeError::Download(m)),
        FetchAction::Skip => return finish(dest, expected, false),
        FetchAction::Resume => {
            let have = size_of(&dest).unwrap_or(0);
            println!(
                "existing {} is incomplete ({have} bytes); resuming it as .part",
                dest.display()
            );
            // Keep whichever of the two partial files is larger.
            if size_of(&part).unwrap_or(0) > have {
                std::fs::remove_file(&dest)?;
            } else {
                std::fs::rename(&dest, &part)?;
            }
        }
        FetchAction::Download => {}
    }
    if !size_of(&part).is_some_and(|s| size_complete(s, exact, min)) {
        let mut resume = true;
        loop {
            let status = Command::new("curl")
                .args(curl_args(req.spec.url, &part, resume && part.exists()))
                .status()
                .map_err(|e| BakeError::Download(format!("could not start curl: {e}")))?;
            if status.success() {
                break;
            }
            // curl exit 33: the server ignored the Range request.
            if resume && status.code() == Some(33) {
                println!("server does not support resuming (ignores Range); restarting from zero");
                let _ = std::fs::remove_file(&part);
                resume = false;
                continue;
            }
            return Err(BakeError::Download(format!(
                "curl exited with {status}; partial data kept in {} (re-run to resume)",
                part.display()
            )));
        }
    }
    let got = size_of(&part).unwrap_or(0);
    if !size_complete(got, exact, min) {
        return Err(BakeError::Download(format!(
            "transfer ended with {got} bytes, expected {}; partial data kept in {} (re-run to resume)",
            exact.map_or(format!("at least {min}"), |e| e.to_string()),
            part.display()
        )));
    }
    std::fs::rename(&part, &dest)?;
    finish(dest, expected, true)
}

/// Hash the size-checked file and compare with the pin, if any.
fn finish(
    dest: PathBuf,
    expected: Option<String>,
    downloaded: bool,
) -> Result<FetchOutcome, BakeError> {
    let actual = sha256_file(&dest)?;
    let pinned = expected.is_some();
    if let Some(e) = &expected
        && !actual.eq_ignore_ascii_case(e.trim())
    {
        return Err(BakeError::Checksum {
            path: dest.display().to_string(),
            expected: e.trim().to_ascii_lowercase(),
            actual,
        });
    }
    Ok(if downloaded {
        FetchOutcome::Downloaded {
            path: dest,
            sha256: actual,
            pinned,
        }
    } else {
        FetchOutcome::Present {
            path: dest,
            sha256: actual,
            pinned,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions() {
        let min = 100;
        assert_eq!(decide(None, None, min), FetchAction::Download);
        assert_eq!(decide(Some(50), None, min), FetchAction::Resume);
        assert_eq!(decide(Some(50), Some(200), min), FetchAction::Resume);
        assert_eq!(decide(Some(100), None, min), FetchAction::Skip);
        // exact size known: the lower bound is ignored, equality is required
        assert_eq!(decide(Some(150), Some(200), min), FetchAction::Resume);
        assert_eq!(decide(Some(200), Some(200), min), FetchAction::Skip);
        assert!(matches!(
            decide(Some(201), Some(200), min),
            FetchAction::Error(_)
        ));
    }

    #[test]
    fn content_length_takes_last_response() {
        let h = "HTTP/2 302\r\nContent-Length: 0\r\n\r\nHTTP/2 200\r\ncontent-length: 4123\r\n\r\n";
        assert_eq!(parse_content_length(h), Some(4123));
        assert_eq!(parse_content_length("HTTP/2 200\r\n"), None);
    }
}
