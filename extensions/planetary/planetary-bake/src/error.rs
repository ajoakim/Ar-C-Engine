//! Errors of the bake tool.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum BakeError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("tiff error: {0}")]
    Tiff(String),
    #[error("dataset error: {0}")]
    Dataset(#[from] planetary_dataset::DatasetError),
    #[error("{0}")]
    Config(String),
    #[error("download: {0}")]
    Download(String),
    #[error("checksum mismatch for {path}: expected {expected}, got {actual}")]
    Checksum {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("verification failed: {0}")]
    Verify(String),
}

impl From<tiff::TiffError> for BakeError {
    fn from(e: tiff::TiffError) -> Self {
        BakeError::Tiff(e.to_string())
    }
}
