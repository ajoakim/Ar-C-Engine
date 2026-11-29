//! Errors of the dataset crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum DatasetError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("bad index: {0}")]
    BadIndex(String),
    #[error("bad tile: {0}")]
    BadTile(String),
    #[error("invalid configuration: {0}")]
    Config(String),
    #[error("tile source failed: {0}")]
    Source(String),
}
