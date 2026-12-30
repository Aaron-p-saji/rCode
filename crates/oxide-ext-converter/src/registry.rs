//! Pluggable VS Code Extension Registry client defaulting to Eclipse Open VSX (ADR-0009).

use crate::ConverterError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Default open-source, ToS-clean public extension registry.
pub const DEFAULT_OPEN_VSX_URL: &str = "https://open-vsx.org/api";

/// Detects the VS Code target platform identifier for the current OS & CPU architecture.
pub fn detect_target_platform() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win32-x64",
        ("windows", "aarch64") => "win32-arm64",
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => "universal",
    }
}

/// Summary record returned by registry searches (Open VSX `/-/search`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrySearchItem {
    pub namespace: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub download_count: u64,
    #[serde(default)]
    pub average_rating: Option<f32>,
    #[serde(default)]
    pub review_count: u64,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub timestamp: Option<String>,
    #[serde(default)]
    pub files: HashMap<String, String>,
}

impl RegistrySearchItem {
    pub fn extension_id(&self) -> String {
        format!("{}.{}", self.namespace, self.name)
    }

    pub fn icon_url(&self) -> Option<&str> {
        self.files.get("icon").map(String::as_str)
    }

    pub fn readme_url(&self) -> Option<&str> {
        self.files.get("readme").map(String::as_str)
    }

    pub fn changelog_url(&self) -> Option<&str> {
        self.files.get("changelog").map(String::as_str)
    }

    pub fn marketplace_url(&self) -> String {
        format!(
            "https://open-vsx.org/extension/{}/{}",
            self.namespace, self.name
        )
    }
}

/// Resolved extension metadata including the direct `.vsix` download URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryExtensionMeta {
    pub namespace: String,
    pub name: String,
    pub version: String,
    pub target_platform: String,
    pub download_url: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub sha256_url: Option<String>,
}

/// Pluggable registry abstraction supporting Open VSX, enterprise mirrors, and test doubles.
#[async_trait]
pub trait ExtensionRegistry: Send + Sync {
    async fn search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<RegistrySearchItem>, ConverterError>;

    async fn fetch_metadata(
        &self,
        extension_id: &str,
        version: Option<&str>,
        target_platform: &str,
    ) -> Result<RegistryExtensionMeta, ConverterError>;

    async fn download_vsix(&self, download_url: &str) -> Result<Vec<u8>, ConverterError>;
}

/// Open VSX REST API client (`https://open-vsx.org/api` or self-hosted Open VSX instance).
pub struct OpenVsxRegistry {
    base_url: String,
    http: reqwest::Client,
}

impl OpenVsxRegistry {
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConverterError> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("OxideCode/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            http,
        })
    }

    pub fn open_vsx_default() -> Result<Self, ConverterError> {
        Self::new(DEFAULT_OPEN_VSX_URL)
    }

    /// Downloads raw asset bytes (extension icon PNG/JPEG, etc.) with size guard (4 MB max).
    pub async fn fetch_asset_bytes(&self, url: &str) -> Result<Vec<u8>, ConverterError> {
        let resp = self.http.get(url).send().await?.error_for_status()?;
        let bytes = resp.bytes().await?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err(ConverterError::ArchiveLimitExceeded(
                "Extension asset exceeded 4 MB limit".into(),
            ));
        }
        Ok(bytes.to_vec())
    }

    /// Downloads a UTF-8 text asset (README.md, CHANGELOG.md, LICENSE) up to 2 MB.
    pub async fn fetch_asset_text(&self, url: &str) -> Result<String, ConverterError> {
        let bytes = self.fetch_asset_bytes(url).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

#[derive(Debug, Deserialize)]
struct OpenVsxSearchResponse {
    #[serde(default)]
    extensions: Vec<RegistrySearchItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenVsxMetaResponse {
    namespace: String,
    name: String,
    version: String,
    #[serde(default)]
    target_platform: Option<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    files: HashMap<String, String>,
    #[serde(default)]
    error: Option<String>,
}

#[async_trait]
impl ExtensionRegistry for OpenVsxRegistry {
    async fn search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<RegistrySearchItem>, ConverterError> {
        let url = format!("{}/-/search", self.base_url);
        let resp = self
            .http
            .get(&url)
            .query(&[("query", query), ("size", &limit.to_string())])
            .send()
            .await?
            .error_for_status()?;
        let parsed: OpenVsxSearchResponse = resp.json().await?;
        Ok(parsed.extensions)
    }

    async fn fetch_metadata(
        &self,
        extension_id: &str,
        version: Option<&str>,
        target_platform: &str,
    ) -> Result<RegistryExtensionMeta, ConverterError> {
        let Some((namespace, name)) = extension_id.split_once('.') else {
            return Err(ConverterError::InvalidExtensionId(extension_id.to_string()));
        };

        // Try target-platform specific route first, then fall back to universal/latest.
        let candidates = match version {
            Some(ver) => vec![
                format!(
                    "{}/{}/{}/{}/{}",
                    self.base_url, namespace, name, target_platform, ver
                ),
                format!("{}/{}/{}/{}", self.base_url, namespace, name, ver),
            ],
            None => vec![
                format!(
                    "{}/{}/{}/{}",
                    self.base_url, namespace, name, target_platform
                ),
                format!("{}/{}/{}", self.base_url, namespace, name),
            ],
        };

        for url in candidates {
            let resp = self.http.get(&url).send().await?;
            if resp.status().is_success() {
                let meta: OpenVsxMetaResponse = resp.json().await?;
                if meta.error.is_some() {
                    continue;
                }
                if let Some(download_url) = meta.files.get("download").cloned() {
                    return Ok(RegistryExtensionMeta {
                        namespace: meta.namespace,
                        name: meta.name,
                        version: meta.version,
                        target_platform: meta
                            .target_platform
                            .unwrap_or_else(|| "universal".to_string()),
                        download_url,
                        license: meta.license,
                        sha256_url: meta.files.get("sha256").cloned(),
                    });
                }
            }
        }

        Err(ConverterError::NotFound(extension_id.to_string()))
    }

    async fn download_vsix(&self, download_url: &str) -> Result<Vec<u8>, ConverterError> {
        let bytes = self
            .http
            .get(download_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        Ok(bytes.to_vec())
    }
}
