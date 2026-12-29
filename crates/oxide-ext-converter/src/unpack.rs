//! Zip-Slip & Zip-Bomb hardened `.vsix` unpacker + SHA-256 content verifier (Rule 04 / ADR-0012).

use crate::ConverterError;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

/// Defensive archive extraction bounds.
#[derive(Debug, Clone, Copy)]
pub struct ArchiveLimits {
    pub max_files: usize,
    pub max_total_bytes: u64,
    pub max_single_file_bytes: u64,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_files: 25_000,
            max_total_bytes: 512 * 1024 * 1024,
            max_single_file_bytes: 128 * 1024 * 1024,
        }
    }
}

/// Summary of a safely unpacked `.vsix` archive.
#[derive(Debug, Clone)]
pub struct UnpackSummary {
    pub vsix_sha256: String,
    pub files_extracted: usize,
    pub total_bytes: u64,
    pub extension_root: PathBuf,
    pub vsixmanifest_path: Option<PathBuf>,
}

/// Computes lowercase hex SHA-256 digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Safely extracts a `.vsix` ZIP archive into `dest_dir`, enforcing Zip-Slip and Zip-Bomb limits.
pub fn unpack_vsix_safely(
    vsix_bytes: &[u8],
    dest_dir: &Path,
    limits: &ArchiveLimits,
) -> Result<UnpackSummary, ConverterError> {
    let vsix_sha256 = sha256_hex(vsix_bytes);
    fs::create_dir_all(dest_dir)?;

    let mut archive = ZipArchive::new(Cursor::new(vsix_bytes))?;
    if archive.len() > limits.max_files {
        return Err(ConverterError::ArchiveLimitExceeded(format!(
            "archive contains {} entries (limit: {})",
            archive.len(),
            limits.max_files
        )));
    }

    let mut total_bytes: u64 = 0;
    let mut files_extracted: usize = 0;

    for idx in 0..archive.len() {
        let entry = archive.by_index(idx)?;
        let raw_name = entry.name().to_string();

        // Reject symlinks (POSIX mode S_IFLNK = 0o120000) to prevent symlink traversal escapes.
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(ConverterError::UnsafeArchivePath(format!(
                    "symlink entry rejected: {raw_name}"
                )));
            }
        }

        let Some(rel_path) = entry.enclosed_name() else {
            return Err(ConverterError::UnsafeArchivePath(raw_name));
        };

        // Double-check normalized path components defensively.
        for comp in rel_path.components() {
            match comp {
                Component::Normal(_) | Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(ConverterError::UnsafeArchivePath(raw_name));
                }
            }
        }

        let target_path = dest_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&target_path)?;
            continue;
        }

        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Enforce real decompressed byte limits (guards against spoofed ZIP header sizes).
        let cap = limits.max_single_file_bytes.saturating_add(1);
        let mut bounded = entry.take(cap);
        let mut buf = Vec::new();
        bounded.read_to_end(&mut buf)?;

        let actual_len = buf.len() as u64;
        if actual_len > limits.max_single_file_bytes {
            return Err(ConverterError::ArchiveLimitExceeded(format!(
                "file '{raw_name}' exceeds single-file cap ({} bytes)",
                limits.max_single_file_bytes
            )));
        }

        total_bytes = total_bytes.saturating_add(actual_len);
        if total_bytes > limits.max_total_bytes {
            return Err(ConverterError::ArchiveLimitExceeded(format!(
                "total uncompressed size exceeds {} bytes",
                limits.max_total_bytes
            )));
        }

        fs::write(&target_path, &buf)?;
        files_extracted += 1;
    }

    let extension_root = dest_dir.join("extension");
    if !extension_root.join("package.json").is_file() {
        return Err(ConverterError::MissingManifest);
    }

    let manifest_candidate = dest_dir.join("extension.vsixmanifest");
    let vsixmanifest_path = manifest_candidate.is_file().then_some(manifest_candidate);

    Ok(UnpackSummary {
        vsix_sha256,
        files_extracted,
        total_bytes,
        extension_root,
        vsixmanifest_path,
    })
}
