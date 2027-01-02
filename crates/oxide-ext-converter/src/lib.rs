#![forbid(unsafe_code)]
//! `oxide-ext-converter`: Universal Direct-API VS Code Extension Handler & 6-Tier Converter.
//!
//! Pulls `.vsix` extensions from Open VSX (or custom/local sources), safely unpacks & verifies
//! them, statically audits capabilities, classifies into Tiers 0–5, and compiles deterministic
//! `.rvx` OxideCode bundles (ADR-0006, ADR-0009, ADR-0012).

pub mod analyzer;
pub mod deps;
pub mod error;
pub mod handler;
pub mod manifest;
pub mod registry;
pub mod rvx;
pub mod tier0_compiler;
pub mod unpack;

pub use analyzer::{
    analyze_unpacked_extension, known_native_replacements, CapabilityManifest, ExecutionTier,
    KnownNativeReplacement, RiskLevel, StaticScanResult,
};
pub use deps::{resolve_dependency_order, DependencyGraphPlan};
pub use error::ConverterError;
pub use handler::{
    ConvertedExtension, ConverterConfig, ExtensionHandler, PackPullResult, PullRequest,
};
pub use manifest::{VsCodeContributes, VsCodePackageJson, VsixManifestMetadata};
pub use registry::{
    detect_target_platform, merge_federated_search_results, ExtensionRegistry, FederatedRegistry,
    OpenVsxRegistry, RegistryExtensionMeta, RegistrySearchItem, RegistrySource,
    VsMarketplaceRegistry, DEFAULT_OPEN_VSX_URL, DEFAULT_VS_MARKETPLACE_URL,
};
pub use rvx::{
    CompatibilityVerdict, CompiledContributes, ConversionReport, RvxManifest, RVX_SCHEMA_VERSION,
};
pub use tier0_compiler::{
    compile_tier0_assets, CompiledColorTheme, CompiledGrammarAsset, CompiledIconTheme,
    CompiledLanguageConfigAsset, CompiledSnippetEntry, CompiledTier0Assets,
};
pub use unpack::{sha256_hex, unpack_vsix_safely, ArchiveLimits, UnpackSummary};
