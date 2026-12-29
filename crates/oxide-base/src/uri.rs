//! URI type with Code-OSS `vs/base/common/uri.ts` `$mid: 1` wire parity.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use thiserror::Error;

/// Errors returned when parsing malformed URIs.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum UriError {
    #[error("URI is missing a scheme: {0}")]
    MissingScheme(String),
}

/// Wire representation matching VS Code's `UriComponents` (`$mid: 1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UriComponents {
    #[serde(rename = "$mid")]
    pub mid: u32,
    pub scheme: String,
    #[serde(default)]
    pub authority: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub fragment: String,
    #[serde(default)]
    pub external: String,
}

/// Canonical resource identifier across local files, virtual FS, git, untitled, and notebooks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Uri {
    scheme: String,
    authority: String,
    path: String,
    query: String,
    fragment: String,
}

impl Uri {
    /// Constructs a URI from explicit components, normalizing Windows drive paths when `scheme == "file"`.
    pub fn from_parts(
        scheme: impl Into<String>,
        authority: impl Into<String>,
        path: impl Into<String>,
        query: impl Into<String>,
        fragment: impl Into<String>,
    ) -> Self {
        let scheme = scheme.into();
        let authority = authority.into();
        let mut path = path.into();
        if scheme == "file" {
            path = normalize_file_path(&path);
        }
        Self {
            scheme,
            authority,
            path,
            query: query.into(),
            fragment: fragment.into(),
        }
    }

    /// Creates a `file://` URI from a local filesystem path (Windows or POSIX).
    pub fn file(path: impl AsRef<Path>) -> Self {
        let raw = path.as_ref().to_string_lossy().replace('\\', "/");
        let normalized = normalize_file_path(&raw);
        Self {
            scheme: "file".to_string(),
            authority: String::new(),
            path: normalized,
            query: String::new(),
            fragment: String::new(),
        }
    }

    /// Creates an `untitled:` URI for an unsaved buffer.
    pub fn untitled(name: impl AsRef<str>) -> Self {
        Self {
            scheme: "untitled".to_string(),
            authority: String::new(),
            path: name.as_ref().to_string(),
            query: String::new(),
            fragment: String::new(),
        }
    }

    /// Parses a URI string such as `file:///c:/proj/main.rs?line=1#top` or `git:/repo/file.rs`.
    pub fn parse(input: &str) -> Result<Self, UriError> {
        let Some((scheme, rest)) = input.split_once(':') else {
            return Err(UriError::MissingScheme(input.to_string()));
        };
        if scheme.is_empty() {
            return Err(UriError::MissingScheme(input.to_string()));
        }

        let (without_fragment, fragment) = match rest.split_once('#') {
            Some((before, frag)) => (before, frag.to_string()),
            None => (rest, String::new()),
        };

        let (without_query, query) = match without_fragment.split_once('?') {
            Some((before, q)) => (before, q.to_string()),
            None => (without_fragment, String::new()),
        };

        let (authority, path) = if let Some(after_slashes) = without_query.strip_prefix("//") {
            match after_slashes.find('/') {
                Some(idx) => (
                    after_slashes[..idx].to_string(),
                    after_slashes[idx..].to_string(),
                ),
                None => (after_slashes.to_string(), String::new()),
            }
        } else {
            (String::new(), without_query.to_string())
        };

        Ok(Self::from_parts(
            scheme.to_string(),
            authority,
            path,
            query,
            fragment,
        ))
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    pub fn authority(&self) -> &str {
        &self.authority
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn fragment(&self) -> &str {
        &self.fragment
    }

    /// Returns a filesystem-style path matching VS Code `Uri.fsPath` conventions.
    pub fn fs_path(&self) -> String {
        if self.scheme == "file" && is_windows_drive_uri_path(&self.path) {
            let trimmed = &self.path[1..];
            if cfg!(windows) {
                return trimmed.replace('/', "\\");
            }
            return trimmed.to_string();
        }
        self.path.clone()
    }

    /// Converts to VS Code's canonical `UriComponents` (`$mid: 1`) DTO.
    pub fn to_components(&self) -> UriComponents {
        UriComponents {
            mid: 1,
            scheme: self.scheme.clone(),
            authority: self.authority.clone(),
            path: self.path.clone(),
            query: self.query.clone(),
            fragment: self.fragment.clone(),
            external: self.to_string(),
        }
    }

    /// Reconstructs a `Uri` from `UriComponents`.
    pub fn from_components(c: UriComponents) -> Self {
        Self::from_parts(c.scheme, c.authority, c.path, c.query, c.fragment)
    }
}

impl fmt::Display for Uri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.scheme)?;
        if !self.authority.is_empty() || self.scheme == "file" {
            write!(f, "//{}", self.authority)?;
        }
        write!(f, "{}", self.path)?;
        if !self.query.is_empty() {
            write!(f, "?{}", self.query)?;
        }
        if !self.fragment.is_empty() {
            write!(f, "#{}", self.fragment)?;
        }
        Ok(())
    }
}

impl Serialize for Uri {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.to_components().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Uri {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let components = UriComponents::deserialize(deserializer)?;
        Ok(Self::from_components(components))
    }
}

fn normalize_file_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let bytes = replaced.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        return format!("/{drive}{}", &replaced[1..]);
    }
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        let drive = (bytes[1] as char).to_ascii_lowercase();
        return format!("/{drive}{}", &replaced[2..]);
    }
    if replaced.starts_with('/') {
        replaced
    } else {
        format!("/{replaced}")
    }
}

fn is_windows_drive_uri_path(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_drive_normalizes_lowercase() {
        let uri = Uri::file(r"D:\Other Proj\rust-vscode\Cargo.toml");
        assert_eq!(uri.scheme(), "file");
        assert_eq!(uri.path(), "/d:/Other Proj/rust-vscode/Cargo.toml");
        assert_eq!(
            uri.to_string(),
            "file:///d:/Other Proj/rust-vscode/Cargo.toml"
        );
    }

    #[test]
    fn uri_components_roundtrip_preserves_mid() {
        let uri = Uri::parse("file:///workspace/src/main.rs?rev=1#L10").expect("valid uri");
        let json = serde_json::to_value(&uri).expect("serialize");
        assert_eq!(json["$mid"], 1);
        assert_eq!(json["scheme"], "file");
        assert_eq!(json["query"], "rev=1");
        assert_eq!(json["fragment"], "L10");

        let parsed: Uri = serde_json::from_value(json).expect("deserialize");
        assert_eq!(parsed, uri);
    }
}
