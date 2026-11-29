//! SHA-256 helpers (pure-Rust `sha2`).

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::BakeError;

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Lower-case hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Raw SHA-256 of `bytes`.
pub fn sha256_raw(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&Sha256::digest(bytes));
    out
}

/// Streaming lower-case hex SHA-256 of a file.
pub fn sha256_file(path: &Path) -> Result<String, BakeError> {
    let mut f = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// Compares a file's SHA-256 with `expected` (hex, case-insensitive).
pub fn verify_file(path: &Path, expected: &str) -> Result<(), BakeError> {
    let actual = sha256_file(path)?;
    if actual.eq_ignore_ascii_case(expected.trim()) {
        Ok(())
    } else {
        Err(BakeError::Checksum {
            path: path.display().to_string(),
            expected: expected.trim().to_ascii_lowercase(),
            actual,
        })
    }
}
