use thiserror::Error;

/// Canonical error type for `yomu-core` and downstream crates.
#[derive(Debug, Error)]
pub enum YomuError {
    /// Failed to read or write configuration files.
    #[error("configuration I/O error: {0}")]
    ConfigIo(#[from] std::io::Error),

    /// Failed to serialize or deserialize application data.
    #[error("serialization error: {0}")]
    Serialization(String),

    /// An invalid state transition or argument was supplied.
    #[error("invalid state: {0}")]
    InvalidState(String),

    /// Failed to read or extract a media archive.
    #[error("archive error: {0}")]
    Archive(String),

    /// Failed to parse document structure or metadata.
    #[error("parse error: {0}")]
    Parse(String),
}

/// Convenience `Result` alias using [`YomuError`].
pub type Result<T> = std::result::Result<T, YomuError>;
