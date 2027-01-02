//! Pluggable VS Code Extension Registry clients: Visual Studio Marketplace Gallery API,
//! Eclipse Open VSX REST API, and Federated Multi-Registry Search/Install (ADR-0009, Phase 21).

use crate::ConverterError;
use async_trait::async_trait;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

/// Default Eclipse Open VSX REST API base URL.
pub const DEFAULT_OPEN_VSX_URL: &str = "https://open-vsx.org/api";

/// Official public Visual Studio Marketplace Gallery Query API endpoint.
pub const DEFAULT_VS_MARKETPLACE_URL: &str =
    "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery";

const VS_GALLERY_ACCEPT_HEADER: &str = "application/json;api-version=3.0-preview.1";

// Standard VS Code Gallery API constants (from `extensionGalleryService.ts`)
const FILTER_CATEGORY: u32 = 5;
const FILTER_EXTENSION_NAME: u32 = 7;
const FILTER_TARGET: u32 = 8;
const FILTER_SEARCH_TEXT: u32 = 10;
const FILTER_EXCLUDE_WITH_FLAGS: u32 = 12;

const SORT_NONE_OR_RELEVANCE: u32 = 0;
const SORT_INSTALL_COUNT: u32 = 4;
const SORT_ORDER_DEFAULT: u32 = 0;
const SORT_ORDER_DESCENDING: u32 = 2;

// IncludeVersions (0x1) | IncludeFiles (0x2) | IncludeCategoryAndTags (0x4) |
// IncludeVersionProperties (0x10) | ExcludeNonValidated (0x20) | IncludeAssetUri (0x80) |
// IncludeStatistics (0x100) | IncludeLatestVersionOnly (0x200) = 919
const GALLERY_FLAGS_LATEST_ONLY: u32 = 919;
// Same without IncludeLatestVersionOnly (0x200) for explicit historical version lookup = 407
const GALLERY_FLAGS_ALL_VERSIONS: u32 = 407;

const MAX_VSIX_DOWNLOAD_BYTES: usize = 256 * 1024 * 1024;

/// Configurable extension marketplace source (`settings.json`: `"extensions.gallery.source"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RegistrySource {
    /// Federated Visual Studio Marketplace + Open VSX (merged & deduplicated — full 60k+ catalog).
    #[default]
    All,
    /// Visual Studio Marketplace Gallery API (`marketplace.visualstudio.com`).
    VsMarketplace,
    /// Eclipse Open VSX Registry (`open-vsx.org`).
    OpenVsx,
    /// Custom private/enterprise registry URL (Open VSX or VS Gallery compatible).
    Custom(String),
}

impl RegistrySource {
    /// Parses a setting value or CLI flag into a [`RegistrySource`].
    pub fn parse(value: &str) -> Self {
        let trimmed = value.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "" | "all" | "federated" | "both" => Self::All,
            "vscode" | "vs-marketplace" | "vsmarketplace" | "marketplace" | "microsoft" => {
                Self::VsMarketplace
            }
            "openvsx" | "open-vsx" | "ovsx" => Self::OpenVsx,
            _ => Self::Custom(trimmed.to_string()),
        }
    }

    /// Canonical `settings.json` string value.
    pub fn as_setting_str(&self) -> &str {
        match self {
            Self::All => "all",
            Self::VsMarketplace => "vscode",
            Self::OpenVsx => "openvsx",
            Self::Custom(url) => url.as_str(),
        }
    }

    /// User-facing label displayed in the Extensions Marketplace UI.
    pub fn display_label(&self) -> &str {
        match self {
            Self::All => "All (VS Code + Open VSX)",
            Self::VsMarketplace => "VS Code Marketplace",
            Self::OpenVsx => "Open VSX",
            Self::Custom(_) => "Custom Registry",
        }
    }
}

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

/// Summary record returned by registry searches (Open VSX, VS Marketplace, or Federated).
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
    /// Origin registry name (`"VS Marketplace"` or `"Open VSX"`).
    #[serde(default)]
    pub source: Option<String>,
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

    pub fn registry_name(&self) -> &str {
        self.source.as_deref().unwrap_or("Open VSX")
    }

    pub fn marketplace_url(&self) -> String {
        if self.source.as_deref() == Some("VS Marketplace") {
            format!(
                "https://marketplace.visualstudio.com/items?itemName={}.{}",
                self.namespace, self.name
            )
        } else {
            format!(
                "https://open-vsx.org/extension/{}/{}",
                self.namespace, self.name
            )
        }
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

/// Pluggable registry abstraction supporting VS Marketplace, Open VSX, federated search, and mirrors.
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

fn build_http_client() -> Result<reqwest::Client, ConverterError> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("OxideCode/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?)
}

/// Transparently decompresses gzip-wrapped `.vsix` responses (e.g. CDN `Content-Encoding: gzip`
/// streams starting with `0x1F 0x8B`) so the ZIP unpacker always receives raw `PK` bytes.
pub(crate) fn maybe_gunzip_vsix(bytes: Vec<u8>) -> Result<Vec<u8>, ConverterError> {
    if bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B {
        let mut decoder = GzDecoder::new(&bytes[..]);
        let mut out = Vec::new();
        let mut limited = (&mut decoder).take((MAX_VSIX_DOWNLOAD_BYTES + 1) as u64);
        limited.read_to_end(&mut out)?;
        if out.len() > MAX_VSIX_DOWNLOAD_BYTES {
            return Err(ConverterError::ArchiveLimitExceeded(
                "Decompressed .vsix exceeded 256 MB safety limit".into(),
            ));
        }
        Ok(out)
    } else {
        Ok(bytes)
    }
}

/// Open VSX REST API client (`https://open-vsx.org/api` or self-hosted Open VSX instance).
pub struct OpenVsxRegistry {
    base_url: String,
    http: reqwest::Client,
}

impl OpenVsxRegistry {
    pub fn new(base_url: impl Into<String>) -> Result<Self, ConverterError> {
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            http: build_http_client()?,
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
        let raw = maybe_gunzip_vsix(bytes)?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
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
        let cleaned = strip_vscode_search_directives(query);
        let size_str = limit.to_string();
        let mut params: Vec<(&str, &str)> = vec![("size", &size_str)];
        if cleaned.text.is_empty() {
            params.push(("sortBy", "downloadCount"));
            params.push(("sortOrder", "desc"));
        } else {
            params.push(("query", &cleaned.text));
        }
        if let Some(cat) = cleaned.category.as_deref() {
            params.push(("category", cat));
        }
        let resp = self
            .http
            .get(&url)
            .query(&params)
            .send()
            .await?
            .error_for_status()?;
        let mut parsed: OpenVsxSearchResponse = resp.json().await?;
        for item in &mut parsed.extensions {
            item.source = Some("Open VSX".to_string());
        }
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
        maybe_gunzip_vsix(bytes.to_vec())
    }
}

// ---------------------------------------------------------------------------
// Visual Studio Marketplace Gallery API Client (`extensionquery`)
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct ParsedSearchDirectives {
    text: String,
    category: Option<String>,
    sort_by_installs: bool,
}

/// Parses VS Code Extensions search directives (`@popular`, `@sort:installs`, `@category:themes`).
fn strip_vscode_search_directives(raw: &str) -> ParsedSearchDirectives {
    let mut out = ParsedSearchDirectives::default();
    let mut text_parts = Vec::new();
    for token in raw.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        if lower == "@popular" || lower == "@sort:installs" || lower == "@recommended" {
            out.sort_by_installs = true;
        } else if let Some(cat) = lower
            .strip_prefix("@category:")
            .or_else(|| lower.strip_prefix("category:"))
        {
            let clean = cat.trim_matches('"').trim_matches('\'');
            if !clean.is_empty() {
                out.category = Some(clean.to_string());
            }
        } else if lower.starts_with("@installed")
            || lower.starts_with("@enabled")
            || lower.starts_with("@disabled")
            || lower.starts_with("@outdated")
            || lower.starts_with("@builtin")
        {
            // Handled locally in the Extensions sidebar UI; omit from remote gallery text query.
        } else {
            text_parts.push(token);
        }
    }
    out.text = text_parts.join(" ");
    out
}

#[derive(Debug, Serialize)]
struct VsGalleryQueryRequest {
    filters: Vec<VsGalleryFilter>,
    #[serde(rename = "assetTypes")]
    asset_types: Vec<String>,
    flags: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryFilter {
    criteria: Vec<VsGalleryCriterion>,
    page_number: u32,
    page_size: usize,
    sort_by: u32,
    sort_order: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryCriterion {
    filter_type: u32,
    value: String,
}

#[derive(Debug, Deserialize)]
struct VsGalleryQueryResponse {
    #[serde(default)]
    results: Vec<VsGalleryResultPage>,
}

#[derive(Debug, Deserialize)]
struct VsGalleryResultPage {
    #[serde(default)]
    extensions: Vec<VsGalleryExtension>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryExtension {
    publisher: VsGalleryPublisher,
    extension_name: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    short_description: Option<String>,
    #[serde(default)]
    versions: Vec<VsGalleryVersion>,
    #[serde(default)]
    statistics: Vec<VsGalleryStatistic>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryPublisher {
    publisher_name: String,
    #[serde(default)]
    is_domain_verified: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryVersion {
    version: String,
    #[serde(default)]
    target_platform: Option<String>,
    #[serde(default)]
    last_updated: Option<String>,
    #[serde(default)]
    files: Vec<VsGalleryFile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryFile {
    asset_type: String,
    source: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VsGalleryStatistic {
    statistic_name: String,
    value: f64,
}

/// Visual Studio Marketplace Gallery API client (`marketplace.visualstudio.com`).
pub struct VsMarketplaceRegistry {
    endpoint_url: String,
    http: reqwest::Client,
}

impl VsMarketplaceRegistry {
    pub fn new(endpoint_url: impl Into<String>) -> Result<Self, ConverterError> {
        Ok(Self {
            endpoint_url: endpoint_url.into(),
            http: build_http_client()?,
        })
    }

    pub fn vs_marketplace_default() -> Result<Self, ConverterError> {
        Self::new(DEFAULT_VS_MARKETPLACE_URL)
    }
}

fn find_vs_asset(version: &VsGalleryVersion, asset_type: &str) -> Option<String> {
    version
        .files
        .iter()
        .find(|f| f.asset_type.eq_ignore_ascii_case(asset_type))
        .map(|f| f.source.clone())
}

/// Selects the best platform-matched `.vsix` version from Visual Studio Marketplace results:
/// 1) Exact `targetPlatform == target_platform` (e.g. `win32-x64`)
/// 2) Universal (`targetPlatform` is `None`, empty, or `"universal"`)
/// 3) First version that includes a `VSIXPackage` asset.
fn select_best_vs_gallery_version<'a>(
    versions: &'a [VsGalleryVersion],
    requested_version: Option<&str>,
    target_platform: &str,
) -> Option<&'a VsGalleryVersion> {
    let matches_ver = |v: &VsGalleryVersion| {
        requested_version.is_none_or(|req| v.version.eq_ignore_ascii_case(req))
    };
    let has_vsix = |v: &VsGalleryVersion| {
        find_vs_asset(v, "Microsoft.VisualStudio.Services.VSIXPackage").is_some()
    };

    // 1. Exact platform match
    if let Some(exact) = versions.iter().find(|v| {
        matches_ver(v)
            && has_vsix(v)
            && v.target_platform
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(target_platform))
    }) {
        return Some(exact);
    }

    // 2. Universal (no targetPlatform or "universal")
    if let Some(univ) = versions.iter().find(|v| {
        matches_ver(v)
            && has_vsix(v)
            && v.target_platform
                .as_deref()
                .is_none_or(|p| p.is_empty() || p.eq_ignore_ascii_case("universal"))
    }) {
        return Some(univ);
    }

    // 3. Any matching version with VSIXPackage, or fallback to first version for search display
    versions
        .iter()
        .find(|v| matches_ver(v) && has_vsix(v))
        .or_else(|| versions.iter().find(|v| matches_ver(v)))
}

fn parse_vs_gallery_search_response(
    parsed: VsGalleryQueryResponse,
    target_platform: &str,
) -> Vec<RegistrySearchItem> {
    let Some(page) = parsed.results.into_iter().next() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(page.extensions.len());
    for ext in page.extensions {
        let Some(best) = select_best_vs_gallery_version(&ext.versions, None, target_platform)
        else {
            continue;
        };
        let mut files = HashMap::new();
        if let Some(icon) = find_vs_asset(best, "Microsoft.VisualStudio.Services.Icons.Default")
            .or_else(|| find_vs_asset(best, "Microsoft.VisualStudio.Services.Icons.Small"))
        {
            files.insert("icon".to_string(), icon);
        }
        if let Some(readme) = find_vs_asset(best, "Microsoft.VisualStudio.Services.Content.Details")
        {
            files.insert("readme".to_string(), readme);
        }
        if let Some(changelog) =
            find_vs_asset(best, "Microsoft.VisualStudio.Services.Content.Changelog")
        {
            files.insert("changelog".to_string(), changelog);
        }
        if let Some(vsix) = find_vs_asset(best, "Microsoft.VisualStudio.Services.VSIXPackage") {
            files.insert("download".to_string(), vsix);
        }

        let mut download_count = 0u64;
        let mut average_rating = None;
        let mut review_count = 0u64;
        for stat in &ext.statistics {
            match stat.statistic_name.as_str() {
                "install" => download_count = stat.value.max(0.0) as u64,
                "averagerating" => average_rating = Some(stat.value as f32),
                "ratingcount" => review_count = stat.value.max(0.0) as u64,
                _ => {}
            }
        }

        out.push(RegistrySearchItem {
            namespace: ext.publisher.publisher_name,
            name: ext.extension_name,
            version: best.version.clone(),
            display_name: ext.display_name,
            description: ext.short_description,
            download_count,
            average_rating,
            review_count,
            verified: ext.publisher.is_domain_verified,
            timestamp: best.last_updated.clone(),
            files,
            source: Some("VS Marketplace".to_string()),
        });
    }
    out
}

#[async_trait]
impl ExtensionRegistry for VsMarketplaceRegistry {
    async fn search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<RegistrySearchItem>, ConverterError> {
        let parsed_dir = strip_vscode_search_directives(query);
        let mut criteria = vec![
            VsGalleryCriterion {
                filter_type: FILTER_TARGET,
                value: "Microsoft.VisualStudio.Code".to_string(),
            },
            VsGalleryCriterion {
                filter_type: FILTER_EXCLUDE_WITH_FLAGS,
                value: "4096".to_string(),
            },
        ];
        if let Some(cat) = parsed_dir.category {
            criteria.push(VsGalleryCriterion {
                filter_type: FILTER_CATEGORY,
                value: cat,
            });
        }
        let sort_by = if parsed_dir.text.is_empty() || parsed_dir.sort_by_installs {
            SORT_INSTALL_COUNT
        } else {
            SORT_NONE_OR_RELEVANCE
        };
        let sort_order = if sort_by == SORT_INSTALL_COUNT {
            SORT_ORDER_DESCENDING
        } else {
            SORT_ORDER_DEFAULT
        };
        if !parsed_dir.text.is_empty() {
            criteria.push(VsGalleryCriterion {
                filter_type: FILTER_SEARCH_TEXT,
                value: parsed_dir.text,
            });
        }

        let payload = VsGalleryQueryRequest {
            filters: vec![VsGalleryFilter {
                criteria,
                page_number: 1,
                page_size: limit.clamp(1, 100),
                sort_by,
                sort_order,
            }],
            asset_types: Vec::new(),
            flags: GALLERY_FLAGS_LATEST_ONLY,
        };

        let resp = self
            .http
            .post(&self.endpoint_url)
            .header("Accept", VS_GALLERY_ACCEPT_HEADER)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        let parsed: VsGalleryQueryResponse = resp.json().await?;
        Ok(parse_vs_gallery_search_response(
            parsed,
            detect_target_platform(),
        ))
    }

    async fn fetch_metadata(
        &self,
        extension_id: &str,
        version: Option<&str>,
        target_platform: &str,
    ) -> Result<RegistryExtensionMeta, ConverterError> {
        if !extension_id.contains('.') {
            return Err(ConverterError::InvalidExtensionId(extension_id.to_string()));
        }
        let payload = VsGalleryQueryRequest {
            filters: vec![VsGalleryFilter {
                criteria: vec![
                    VsGalleryCriterion {
                        filter_type: FILTER_TARGET,
                        value: "Microsoft.VisualStudio.Code".to_string(),
                    },
                    VsGalleryCriterion {
                        filter_type: FILTER_EXTENSION_NAME,
                        value: extension_id.to_string(),
                    },
                ],
                page_number: 1,
                page_size: 1,
                sort_by: SORT_NONE_OR_RELEVANCE,
                sort_order: SORT_ORDER_DEFAULT,
            }],
            asset_types: Vec::new(),
            flags: if version.is_some() {
                GALLERY_FLAGS_ALL_VERSIONS
            } else {
                GALLERY_FLAGS_LATEST_ONLY
            },
        };

        let resp = self
            .http
            .post(&self.endpoint_url)
            .header("Accept", VS_GALLERY_ACCEPT_HEADER)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        let parsed: VsGalleryQueryResponse = resp.json().await?;
        let Some(ext) = parsed
            .results
            .into_iter()
            .next()
            .and_then(|p| p.extensions.into_iter().next())
        else {
            return Err(ConverterError::NotFound(extension_id.to_string()));
        };
        let Some(best) = select_best_vs_gallery_version(&ext.versions, version, target_platform)
        else {
            return Err(ConverterError::NotFound(extension_id.to_string()));
        };
        let Some(download_url) = find_vs_asset(best, "Microsoft.VisualStudio.Services.VSIXPackage")
        else {
            return Err(ConverterError::NotFound(extension_id.to_string()));
        };

        Ok(RegistryExtensionMeta {
            namespace: ext.publisher.publisher_name,
            name: ext.extension_name,
            version: best.version.clone(),
            target_platform: best
                .target_platform
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "universal".to_string()),
            download_url,
            license: find_vs_asset(best, "Microsoft.VisualStudio.Services.Content.License"),
            sha256_url: None,
        })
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
        maybe_gunzip_vsix(bytes.to_vec())
    }
}

// ---------------------------------------------------------------------------
// Federated Multi-Registry (Visual Studio Marketplace + Open VSX)
// ---------------------------------------------------------------------------

/// Merges and deduplicates search results from Visual Studio Marketplace and Open VSX,
/// giving users the complete 60k+ VS Code extension ecosystem plus Open VSX-only extensions.
pub fn merge_federated_search_results(
    query: &str,
    vs_items: Vec<RegistrySearchItem>,
    open_vsx_items: Vec<RegistrySearchItem>,
    limit: usize,
) -> Vec<RegistrySearchItem> {
    let mut by_id: HashMap<String, RegistrySearchItem> = HashMap::new();
    let mut order_rank: HashMap<String, usize> = HashMap::new();

    for (idx, item) in vs_items.into_iter().enumerate() {
        let key = item.extension_id().to_ascii_lowercase();
        order_rank.entry(key.clone()).or_insert(idx);
        by_id.insert(key, item);
    }

    for (idx, mut ovsx) in open_vsx_items.into_iter().enumerate() {
        let key = ovsx.extension_id().to_ascii_lowercase();
        if let Some(existing) = by_id.get_mut(&key) {
            // Fill any missing visual/doc assets from Open VSX while keeping the richer record
            for (k, v) in ovsx.files.drain() {
                existing.files.entry(k).or_insert(v);
            }
            if existing.description.as_deref().unwrap_or("").is_empty() {
                existing.description = ovsx.description;
            }
            if existing.download_count < ovsx.download_count {
                existing.download_count = ovsx.download_count;
            }
        } else {
            order_rank.entry(key.clone()).or_insert(1000 + idx);
            by_id.insert(key, ovsx);
        }
    }

    let q_clean = strip_vscode_search_directives(query)
        .text
        .to_ascii_lowercase();
    let mut merged: Vec<RegistrySearchItem> = by_id.into_values().collect();
    merged.sort_by(|a, b| {
        let score = |item: &RegistrySearchItem| -> u8 {
            if q_clean.is_empty() {
                return 0;
            }
            let id = item.extension_id().to_ascii_lowercase();
            let name = item.name.to_ascii_lowercase();
            let disp = item
                .display_name
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            if id == q_clean {
                4
            } else if disp == q_clean || name == q_clean {
                3
            } else if disp.starts_with(&q_clean) || name.starts_with(&q_clean) {
                2
            } else if disp.contains(&q_clean) || id.contains(&q_clean) {
                1
            } else {
                0
            }
        };
        let sa = score(a);
        let sb = score(b);
        sb.cmp(&sa)
            .then_with(|| b.download_count.cmp(&a.download_count))
            .then_with(|| {
                let ra = order_rank
                    .get(&a.extension_id().to_ascii_lowercase())
                    .copied()
                    .unwrap_or(usize::MAX);
                let rb = order_rank
                    .get(&b.extension_id().to_ascii_lowercase())
                    .copied()
                    .unwrap_or(usize::MAX);
                ra.cmp(&rb)
            })
    });
    merged.truncate(limit);
    merged
}

/// Federated registry querying BOTH Visual Studio Marketplace and Open VSX in parallel.
pub struct FederatedRegistry {
    vs: VsMarketplaceRegistry,
    open_vsx: OpenVsxRegistry,
}

impl FederatedRegistry {
    pub fn default_registries() -> Result<Self, ConverterError> {
        Ok(Self {
            vs: VsMarketplaceRegistry::vs_marketplace_default()?,
            open_vsx: OpenVsxRegistry::open_vsx_default()?,
        })
    }

    pub fn with_open_vsx_url(open_vsx_url: impl Into<String>) -> Result<Self, ConverterError> {
        Ok(Self {
            vs: VsMarketplaceRegistry::vs_marketplace_default()?,
            open_vsx: OpenVsxRegistry::new(open_vsx_url)?,
        })
    }
}

#[async_trait]
impl ExtensionRegistry for FederatedRegistry {
    async fn search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<RegistrySearchItem>, ConverterError> {
        let (vs_res, ovsx_res) = tokio::join!(
            self.vs.search(query, limit),
            self.open_vsx.search(query, limit)
        );
        match (vs_res, ovsx_res) {
            (Ok(vs_items), Ok(ovsx_items)) => Ok(merge_federated_search_results(
                query, vs_items, ovsx_items, limit,
            )),
            (Ok(vs_items), Err(_)) => Ok(vs_items.into_iter().take(limit).collect()),
            (Err(_), Ok(ovsx_items)) => Ok(ovsx_items.into_iter().take(limit).collect()),
            (Err(vs_err), Err(_)) => Err(vs_err),
        }
    }

    async fn fetch_metadata(
        &self,
        extension_id: &str,
        version: Option<&str>,
        target_platform: &str,
    ) -> Result<RegistryExtensionMeta, ConverterError> {
        match self
            .vs
            .fetch_metadata(extension_id, version, target_platform)
            .await
        {
            Ok(meta) => Ok(meta),
            Err(_) => {
                self.open_vsx
                    .fetch_metadata(extension_id, version, target_platform)
                    .await
            }
        }
    }

    async fn download_vsix(&self, download_url: &str) -> Result<Vec<u8>, ConverterError> {
        self.vs.download_vsix(download_url).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vs_gallery_selects_exact_platform_before_universal_and_parses_assets() {
        let sample = r#"{
            "results": [{
                "extensions": [{
                    "publisher": { "publisherName": "anthropic", "isDomainVerified": true },
                    "extensionName": "claude-code",
                    "displayName": "Claude Code for VS Code",
                    "shortDescription": "Agentic coding assistant",
                    "statistics": [
                        { "statisticName": "install", "value": 33219234.0 },
                        { "statisticName": "averagerating", "value": 4.8 },
                        { "statisticName": "ratingcount", "value": 1240.0 }
                    ],
                    "versions": [
                        {
                            "version": "2.1.358",
                            "targetPlatform": "darwin-arm64",
                            "files": [
                                { "assetType": "Microsoft.VisualStudio.Services.VSIXPackage", "source": "https://cdn/mac.vsix" }
                            ]
                        },
                        {
                            "version": "2.1.358",
                            "targetPlatform": "win32-x64",
                            "files": [
                                { "assetType": "Microsoft.VisualStudio.Services.Icons.Default", "source": "https://cdn/icon.png" },
                                { "assetType": "Microsoft.VisualStudio.Services.Content.Details", "source": "https://cdn/readme.md" },
                                { "assetType": "Microsoft.VisualStudio.Services.VSIXPackage", "source": "https://cdn/win.vsix" }
                            ]
                        },
                        {
                            "version": "2.1.89",
                            "files": [
                                { "assetType": "Microsoft.VisualStudio.Services.VSIXPackage", "source": "https://cdn/universal.vsix" }
                            ]
                        }
                    ]
                }]
            }]
        }"#;

        let parsed: VsGalleryQueryResponse = serde_json::from_str(sample).expect("parse sample");
        let items = parse_vs_gallery_search_response(parsed, "win32-x64");
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.extension_id(), "anthropic.claude-code");
        assert_eq!(item.version, "2.1.358");
        assert_eq!(item.download_count, 33_219_234);
        assert!(item.verified);
        assert_eq!(item.icon_url(), Some("https://cdn/icon.png"));
        assert_eq!(item.readme_url(), Some("https://cdn/readme.md"));
        assert_eq!(
            item.files.get("download").map(String::as_str),
            Some("https://cdn/win.vsix")
        );
        assert_eq!(item.registry_name(), "VS Marketplace");
        assert_eq!(
            item.marketplace_url(),
            "https://marketplace.visualstudio.com/items?itemName=anthropic.claude-code"
        );
    }

    #[test]
    fn federated_merge_deduplicates_preserves_both_registries_and_ranks_matches() {
        let vs_item = RegistrySearchItem {
            namespace: "anthropic".into(),
            name: "claude-code".into(),
            version: "2.1.358".into(),
            display_name: Some("Claude Code for VS Code".into()),
            description: Some("Official Claude Code".into()),
            download_count: 33_000_000,
            average_rating: Some(4.8),
            review_count: 1000,
            verified: true,
            timestamp: None,
            files: HashMap::new(),
            source: Some("VS Marketplace".into()),
        };
        let dup_ovsx = RegistrySearchItem {
            namespace: "Anthropic".into(),
            name: "claude-code".into(),
            version: "2.1.0".into(),
            display_name: Some("Claude Code".into()),
            description: None,
            download_count: 50_000,
            average_rating: None,
            review_count: 0,
            verified: true,
            timestamp: None,
            files: HashMap::from([("icon".to_string(), "https://ovsx/icon.png".to_string())]),
            source: Some("Open VSX".into()),
        };
        let ovsx_only = RegistrySearchItem {
            namespace: "open-community".into(),
            name: "claude-helper".into(),
            version: "1.0.0".into(),
            display_name: Some("Claude Helper".into()),
            description: Some("Open VSX only".into()),
            download_count: 12_000,
            average_rating: None,
            review_count: 0,
            verified: false,
            timestamp: None,
            files: HashMap::new(),
            source: Some("Open VSX".into()),
        };

        let merged = merge_federated_search_results(
            "claude code",
            vec![vs_item],
            vec![dup_ovsx, ovsx_only],
            20,
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].extension_id(), "anthropic.claude-code");
        assert_eq!(merged[0].download_count, 33_000_000);
        // Backfilled icon from Open VSX when missing on VS entry!
        assert_eq!(merged[0].icon_url(), Some("https://ovsx/icon.png"));
        assert_eq!(merged[1].extension_id(), "open-community.claude-helper");
        assert_eq!(
            merged[1].marketplace_url(),
            "https://open-vsx.org/extension/open-community/claude-helper"
        );
    }

    #[test]
    fn registry_source_parses_all_aliases_and_custom_urls() {
        assert_eq!(RegistrySource::parse("all"), RegistrySource::All);
        assert_eq!(
            RegistrySource::parse("vscode"),
            RegistrySource::VsMarketplace
        );
        assert_eq!(RegistrySource::parse("openvsx"), RegistrySource::OpenVsx);
        assert_eq!(
            RegistrySource::parse("https://corp.internal/api"),
            RegistrySource::Custom("https://corp.internal/api".into())
        );
    }
}
