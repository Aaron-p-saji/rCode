//! Domain error types for `oxide-ext-converter`.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConverterError {
    #[error("HTTP registry request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("filesystem I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("VSIX archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("unsafe path in VSIX archive rejected (Zip-Slip protection): {0}")]
    UnsafeArchivePath(String),

    #[error("VSIX archive exceeded safety limit: {0}")]
    ArchiveLimitExceeded(String),

    #[error("extension/package.json missing from VSIX archive")]
    MissingManifest,

    #[error("invalid package.json manifest: {0}")]
    InvalidManifest(#[from] serde_json::Error),

    #[error("invalid extension.vsixmanifest XML: {0}")]
    InvalidXml(String),

    #[error("extension not found in registry: {0}")]
    NotFound(String),

    #[error("invalid extension identifier '{0}' (expected 'publisher.name')")]
    InvalidExtensionId(String),

    #[error("conversion denied by security policy: {0}")]
    PolicyDenied(String),
}
