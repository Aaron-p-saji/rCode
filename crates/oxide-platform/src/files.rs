//! Scheme-dispatched virtual `FileService` mirroring `microsoft/vscode/src/vs/platform/files/` (T024).
//!
//! Supports `file://` (atomic temp-rename writes), `untitled:` (in-memory virtual buffers),
//! custom extension `FileSystemProvider` schemes, and UTF-8 / UTF-16 BOM detection.

use async_trait::async_trait;
use oxide_base::{Disposable, Emitter, Event, Uri, VSBuffer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::UNIX_EPOCH;
use thiserror::Error;

/// File entry type constants matching `vscode.FileType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum FileType {
    Unknown = 0,
    File = 1,
    Directory = 2,
    SymbolicLink = 64,
}

/// Metadata returned by `FileSystemProvider::stat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileStat {
    pub file_type: FileType,
    pub ctime_ms: u64,
    pub mtime_ms: u64,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum FileChangeType {
    Updated = 0,
    Added = 1,
    Deleted = 2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChangeEvent {
    pub uri: Uri,
    pub kind: FileChangeType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

/// Decodes raw bytes into UTF-8 text while detecting UTF-8 BOM, UTF-16 LE BOM, or UTF-16 BE BOM.
pub fn decode_text_bytes(bytes: &[u8]) -> (String, TextEncoding) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (
            String::from_utf8_lossy(rest).into_owned(),
            TextEncoding::Utf8Bom,
        );
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return (String::from_utf16_lossy(&u16s), TextEncoding::Utf16Le);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return (String::from_utf16_lossy(&u16s), TextEncoding::Utf16Be);
    }
    (
        String::from_utf8_lossy(bytes).into_owned(),
        TextEncoding::Utf8,
    )
}

/// Encodes text back to raw bytes honoring its detected [`TextEncoding`].
pub fn encode_text_bytes(text: &str, encoding: TextEncoding) -> Vec<u8> {
    match encoding {
        TextEncoding::Utf8 => text.as_bytes().to_vec(),
        TextEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(3 + text.len());
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            out.extend_from_slice(text.as_bytes());
            out
        }
        TextEncoding::Utf16Le => {
            let mut out = vec![0xFF, 0xFE];
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            out
        }
        TextEncoding::Utf16Be => {
            let mut out = vec![0xFE, 0xFF];
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            out
        }
    }
}

#[derive(Debug, Error)]
pub enum FileSystemError {
    #[error("no file system provider registered for scheme '{0}'")]
    NoProviderForScheme(String),
    #[error("file not found: {0}")]
    NotFound(String),
    #[error("file already exists: {0}")]
    FileExists(String),
    #[error("path is a directory: {0}")]
    IsADirectory(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Options controlling `write_file` overwrite / creation behavior (`FileWriteOptions`).
#[derive(Debug, Clone, Copy)]
pub struct FileWriteOptions {
    pub create: bool,
    pub overwrite: bool,
}

impl Default for FileWriteOptions {
    fn default() -> Self {
        Self {
            create: true,
            overwrite: true,
        }
    }
}

/// Pluggable scheme provider trait mirroring `vscode.FileSystemProvider`.
#[async_trait]
pub trait FileSystemProvider: Send + Sync {
    async fn stat(&self, uri: &Uri) -> Result<FileStat, FileSystemError>;
    async fn read_dir(&self, uri: &Uri) -> Result<Vec<(String, FileType)>, FileSystemError>;
    async fn read_file(&self, uri: &Uri) -> Result<VSBuffer, FileSystemError>;
    async fn write_file(
        &self,
        uri: &Uri,
        content: &VSBuffer,
        options: FileWriteOptions,
    ) -> Result<(), FileSystemError>;
    async fn delete(&self, uri: &Uri, recursive: bool) -> Result<(), FileSystemError>;
    async fn rename(&self, from: &Uri, to: &Uri, overwrite: bool) -> Result<(), FileSystemError>;
    async fn mkdir(&self, uri: &Uri) -> Result<(), FileSystemError>;
}

/// Local OS filesystem provider (`file://`) with atomic temp-file writes.
#[derive(Default)]
pub struct LocalFileSystemProvider {
    tmp_counter: AtomicU64,
}

impl LocalFileSystemProvider {
    pub fn new() -> Self {
        Self::default()
    }

    fn resolve_path(uri: &Uri) -> PathBuf {
        PathBuf::from(uri.fs_path())
    }
}

#[async_trait]
impl FileSystemProvider for LocalFileSystemProvider {
    async fn stat(&self, uri: &Uri) -> Result<FileStat, FileSystemError> {
        let path = Self::resolve_path(uri);
        let meta = tokio::fs::metadata(&path)
            .await
            .map_err(|e| map_io_err(e, uri))?;
        let file_type = if meta.is_dir() {
            FileType::Directory
        } else if meta.is_file() {
            FileType::File
        } else {
            FileType::Unknown
        };
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let ctime_ms = meta
            .created()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(mtime_ms);
        Ok(FileStat {
            file_type,
            ctime_ms,
            mtime_ms,
            size: meta.len(),
        })
    }

    async fn read_dir(&self, uri: &Uri) -> Result<Vec<(String, FileType)>, FileSystemError> {
        let path = Self::resolve_path(uri);
        let mut entries = tokio::fs::read_dir(&path)
            .await
            .map_err(|e| map_io_err(e, uri))?;
        let mut out = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let name = entry.file_name().to_string_lossy().into_owned();
            let ft = entry.file_type().await?;
            let kind = if ft.is_symlink() {
                FileType::SymbolicLink
            } else if ft.is_dir() {
                FileType::Directory
            } else if ft.is_file() {
                FileType::File
            } else {
                FileType::Unknown
            };
            out.push((name, kind));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    async fn read_file(&self, uri: &Uri) -> Result<VSBuffer, FileSystemError> {
        let path = Self::resolve_path(uri);
        let bytes = tokio::fs::read(&path)
            .await
            .map_err(|e| map_io_err(e, uri))?;
        Ok(VSBuffer::from_vec(bytes))
    }

    async fn write_file(
        &self,
        uri: &Uri,
        content: &VSBuffer,
        options: FileWriteOptions,
    ) -> Result<(), FileSystemError> {
        let path = Self::resolve_path(uri);
        let exists = tokio::fs::try_exists(&path).await.unwrap_or(false);
        if exists && !options.overwrite {
            return Err(FileSystemError::FileExists(uri.to_string()));
        }
        if !exists && !options.create {
            return Err(FileSystemError::NotFound(uri.to_string()));
        }
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        // Atomic write via sibling temp file + rename.
        let seq = self.tmp_counter.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string());
        let tmp_path = path.with_file_name(format!(".{file_name}.oxide-tmp-{pid}-{seq}"));
        tokio::fs::write(&tmp_path, content.as_slice()).await?;
        if let Err(err) = tokio::fs::rename(&tmp_path, &path).await {
            // Fallback on Windows if destination exists and rename fails due to overwrite semantics.
            if exists {
                let _ = tokio::fs::remove_file(&path).await;
                tokio::fs::rename(&tmp_path, &path).await.map_err(|_| err)?;
            } else {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return Err(FileSystemError::Io(err));
            }
        }
        Ok(())
    }

    async fn delete(&self, uri: &Uri, recursive: bool) -> Result<(), FileSystemError> {
        let path = Self::resolve_path(uri);
        let meta = tokio::fs::metadata(&path)
            .await
            .map_err(|e| map_io_err(e, uri))?;
        if meta.is_dir() {
            if recursive {
                tokio::fs::remove_dir_all(&path).await?;
            } else {
                tokio::fs::remove_dir(&path).await?;
            }
        } else {
            tokio::fs::remove_file(&path).await?;
        }
        Ok(())
    }

    async fn rename(&self, from: &Uri, to: &Uri, overwrite: bool) -> Result<(), FileSystemError> {
        let src = Self::resolve_path(from);
        let dst = Self::resolve_path(to);
        if !overwrite && tokio::fs::try_exists(&dst).await.unwrap_or(false) {
            return Err(FileSystemError::FileExists(to.to_string()));
        }
        tokio::fs::rename(&src, &dst)
            .await
            .map_err(|e| map_io_err(e, from))?;
        Ok(())
    }

    async fn mkdir(&self, uri: &Uri) -> Result<(), FileSystemError> {
        let path = Self::resolve_path(uri);
        tokio::fs::create_dir_all(&path).await?;
        Ok(())
    }
}

/// In-memory virtual filesystem provider backing `untitled:`, `inmemory:`, and tests.
#[derive(Default)]
pub struct InMemoryFileSystemProvider {
    files: RwLock<HashMap<String, Vec<u8>>>,
}

impl InMemoryFileSystemProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl FileSystemProvider for InMemoryFileSystemProvider {
    async fn stat(&self, uri: &Uri) -> Result<FileStat, FileSystemError> {
        let map = self
            .files
            .read()
            .map_err(|_| FileSystemError::NotFound(uri.to_string()))?;
        let Some(data) = map.get(uri.path()) else {
            return Err(FileSystemError::NotFound(uri.to_string()));
        };
        Ok(FileStat {
            file_type: FileType::File,
            ctime_ms: 0,
            mtime_ms: 0,
            size: data.len() as u64,
        })
    }

    async fn read_dir(&self, uri: &Uri) -> Result<Vec<(String, FileType)>, FileSystemError> {
        let prefix = if uri.path().ends_with('/') {
            uri.path().to_string()
        } else {
            format!("{}/", uri.path())
        };
        let map = self
            .files
            .read()
            .map_err(|_| FileSystemError::NotFound(uri.to_string()))?;
        let mut out: Vec<(String, FileType)> = map
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .filter(|rest| !rest.contains('/'))
            .map(|name| (name.to_string(), FileType::File))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    async fn read_file(&self, uri: &Uri) -> Result<VSBuffer, FileSystemError> {
        let map = self
            .files
            .read()
            .map_err(|_| FileSystemError::NotFound(uri.to_string()))?;
        let Some(data) = map.get(uri.path()) else {
            return Err(FileSystemError::NotFound(uri.to_string()));
        };
        Ok(VSBuffer::from_vec(data.clone()))
    }

    async fn write_file(
        &self,
        uri: &Uri,
        content: &VSBuffer,
        options: FileWriteOptions,
    ) -> Result<(), FileSystemError> {
        let mut map = self
            .files
            .write()
            .map_err(|_| FileSystemError::NotFound(uri.to_string()))?;
        let exists = map.contains_key(uri.path());
        if exists && !options.overwrite {
            return Err(FileSystemError::FileExists(uri.to_string()));
        }
        if !exists && !options.create {
            return Err(FileSystemError::NotFound(uri.to_string()));
        }
        map.insert(uri.path().to_string(), content.as_slice().to_vec());
        Ok(())
    }

    async fn delete(&self, uri: &Uri, _recursive: bool) -> Result<(), FileSystemError> {
        let mut map = self
            .files
            .write()
            .map_err(|_| FileSystemError::NotFound(uri.to_string()))?;
        map.remove(uri.path())
            .ok_or_else(|| FileSystemError::NotFound(uri.to_string()))?;
        Ok(())
    }

    async fn rename(&self, from: &Uri, to: &Uri, overwrite: bool) -> Result<(), FileSystemError> {
        let mut map = self
            .files
            .write()
            .map_err(|_| FileSystemError::NotFound(from.to_string()))?;
        if !overwrite && map.contains_key(to.path()) {
            return Err(FileSystemError::FileExists(to.to_string()));
        }
        let data = map
            .remove(from.path())
            .ok_or_else(|| FileSystemError::NotFound(from.to_string()))?;
        map.insert(to.path().to_string(), data);
        Ok(())
    }

    async fn mkdir(&self, _uri: &Uri) -> Result<(), FileSystemError> {
        Ok(())
    }
}

/// Central scheme-dispatched File Service (`vs/platform/files/common/fileService.ts`).
pub struct FileService {
    providers: Arc<RwLock<HashMap<String, Arc<dyn FileSystemProvider>>>>,
    on_did_change: Emitter<Vec<FileChangeEvent>>,
}

impl Default for FileService {
    fn default() -> Self {
        Self::new()
    }
}

impl FileService {
    /// Creates a `FileService` pre-wired with `file://` (local OS) and `untitled:` (in-memory) providers.
    pub fn new() -> Self {
        let mut map: HashMap<String, Arc<dyn FileSystemProvider>> = HashMap::new();
        map.insert("file".into(), Arc::new(LocalFileSystemProvider::new()));
        map.insert(
            "untitled".into(),
            Arc::new(InMemoryFileSystemProvider::new()),
        );
        map.insert(
            "inmemory".into(),
            Arc::new(InMemoryFileSystemProvider::new()),
        );
        Self {
            providers: Arc::new(RwLock::new(map)),
            on_did_change: Emitter::new(),
        }
    }

    /// Registers a custom scheme provider (e.g., `git:`, `vscode-vfs:`, `ssh:`) and returns a [`Disposable`].
    pub fn register_provider(
        &self,
        scheme: impl Into<String>,
        provider: Arc<dyn FileSystemProvider>,
    ) -> Disposable {
        let scheme = scheme.into();
        if let Ok(mut map) = self.providers.write() {
            map.insert(scheme.clone(), provider);
        }
        let weak = Arc::downgrade(&self.providers);
        Disposable::new(move || {
            if let Some(table) = weak.upgrade() {
                if let Ok(mut map) = table.write() {
                    map.remove(&scheme);
                }
            }
        })
    }

    pub fn on_did_change_files(&self) -> Event<Vec<FileChangeEvent>> {
        self.on_did_change.event()
    }

    fn provider_for(&self, uri: &Uri) -> Result<Arc<dyn FileSystemProvider>, FileSystemError> {
        self.providers
            .read()
            .ok()
            .and_then(|map| map.get(uri.scheme()).cloned())
            .ok_or_else(|| FileSystemError::NoProviderForScheme(uri.scheme().to_string()))
    }

    pub async fn stat(&self, uri: &Uri) -> Result<FileStat, FileSystemError> {
        self.provider_for(uri)?.stat(uri).await
    }

    pub async fn read_dir(&self, uri: &Uri) -> Result<Vec<(String, FileType)>, FileSystemError> {
        self.provider_for(uri)?.read_dir(uri).await
    }

    pub async fn read_file(&self, uri: &Uri) -> Result<VSBuffer, FileSystemError> {
        self.provider_for(uri)?.read_file(uri).await
    }

    pub async fn read_text_file(
        &self,
        uri: &Uri,
    ) -> Result<(String, TextEncoding), FileSystemError> {
        let buf = self.read_file(uri).await?;
        Ok(decode_text_bytes(buf.as_slice()))
    }

    pub async fn write_file(
        &self,
        uri: &Uri,
        content: &VSBuffer,
        options: FileWriteOptions,
    ) -> Result<(), FileSystemError> {
        let provider = self.provider_for(uri)?;
        let existed = provider.stat(uri).await.is_ok();
        provider.write_file(uri, content, options).await?;
        let kind = if existed {
            FileChangeType::Updated
        } else {
            FileChangeType::Added
        };
        self.on_did_change.fire(&vec![FileChangeEvent {
            uri: uri.clone(),
            kind,
        }]);
        Ok(())
    }

    pub async fn write_text_file(
        &self,
        uri: &Uri,
        text: &str,
        encoding: TextEncoding,
    ) -> Result<(), FileSystemError> {
        let bytes = encode_text_bytes(text, encoding);
        self.write_file(uri, &VSBuffer::from_vec(bytes), FileWriteOptions::default())
            .await
    }

    pub async fn delete(&self, uri: &Uri, recursive: bool) -> Result<(), FileSystemError> {
        self.provider_for(uri)?.delete(uri, recursive).await?;
        self.on_did_change.fire(&vec![FileChangeEvent {
            uri: uri.clone(),
            kind: FileChangeType::Deleted,
        }]);
        Ok(())
    }
}

fn map_io_err(err: std::io::Error, uri: &Uri) -> FileSystemError {
    match err.kind() {
        std::io::ErrorKind::NotFound => FileSystemError::NotFound(uri.to_string()),
        std::io::ErrorKind::AlreadyExists => FileSystemError::FileExists(uri.to_string()),
        _ => FileSystemError::Io(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn atomic_local_file_write_and_utf16_bom_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("hello.rs");
        let uri = Uri::file(&path);
        let fs = FileService::new();

        fs.write_text_file(&uri, "fn main() { /* 🦀 */ }", TextEncoding::Utf16Le)
            .await
            .expect("write");
        let (text, enc) = fs.read_text_file(&uri).await.expect("read");
        assert_eq!(enc, TextEncoding::Utf16Le);
        assert_eq!(text, "fn main() { /* 🦀 */ }");
    }

    #[tokio::test]
    async fn virtual_untitled_and_custom_scheme_dispatch() {
        let fs = FileService::new();
        let untitled = Uri::untitled("scratch.rs");
        fs.write_text_file(&untitled, "let a = 1;", TextEncoding::Utf8)
            .await
            .expect("write untitled");
        let (text, _) = fs.read_text_file(&untitled).await.expect("read untitled");
        assert_eq!(text, "let a = 1;");

        let custom_handle =
            fs.register_provider("vfs", Arc::new(InMemoryFileSystemProvider::new()));
        let custom_uri = Uri::parse("vfs:///virtual.txt").expect("uri");
        fs.write_text_file(&custom_uri, "virtual!", TextEncoding::Utf8)
            .await
            .expect("write vfs");
        assert_eq!(
            fs.read_text_file(&custom_uri).await.expect("read").0,
            "virtual!"
        );

        drop(custom_handle);
        assert!(matches!(
            fs.read_file(&custom_uri).await,
            Err(FileSystemError::NoProviderForScheme(_))
        ));
    }
}
