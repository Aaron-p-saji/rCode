#![forbid(unsafe_code)]
//! `oxide`: Unified CLI for OxideCode and the Direct VS Code Extension Handler & Converter API.

mod server;

use anyhow::Result;
use clap::{Parser, Subcommand};
use oxide_base::Uri;
use oxide_ext_converter::{ConverterConfig, ExtensionHandler, PullRequest, DEFAULT_OPEN_VSX_URL};
use oxide_platform::WorkspaceTrustState;
use oxide_workbench::OxideWorkbench;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "oxide",
    version,
    about = "OxideCode — Rust rebuild of open-source VS Code + Universal Extension Converter"
)]
struct Cli {
    /// Directory storing converted .rvx OxideCode extension bundles
    #[arg(long, global = true, default_value = ".oxide-store/extensions")]
    store: PathBuf,

    /// Base URL for Open VSX-compatible extension registry
    #[arg(
        long,
        global = true,
        env = "OXIDE_EXTENSION_REGISTRY",
        default_value = DEFAULT_OPEN_VSX_URL
    )]
    registry: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Boot OxideCode headless workbench against a workspace path or file
    Open {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Universal VS Code Extension Handler & Converter commands
    Ext {
        #[command(subcommand)]
        action: ExtCommands,
    },
}

#[derive(Debug, Subcommand)]
enum ExtCommands {
    /// Search Open VSX / configured registry for VS Code extensions
    Search {
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Pull any VS Code extension by ID directly from API, convert to .rvx, and mount
    Pull {
        /// Canonical VS Code extension ID (e.g. dracula-theme.theme-dracula)
        extension_id: String,
        #[arg(long)]
        version: Option<String>,
        /// Reject extensions that require Tier 4 unmapped native .node sidecar execution
        #[arg(long, default_value_t = false)]
        deny_native_addons: bool,
        /// Recursively resolve and convert transitive extensionDependencies & extensionPack items
        #[arg(long, default_value_t = false)]
        with_deps: bool,
    },
    /// Convert a local .vsix archive offline into an OxideCode .rvx bundle
    Convert {
        vsix_path: PathBuf,
        #[arg(long, default_value_t = false)]
        deny_native_addons: bool,
    },
    /// List installed .rvx converted extensions
    List {
        #[arg(long, default_value_t = false)]
        json: bool,
    },
    /// Show detailed compatibility & capability audit report for an installed extension
    Inspect { extension_id: String },
    /// Start the local Direct HTTP Extension Handler API server (127.0.0.1:7842)
    Serve {
        #[arg(long, default_value = "127.0.0.1:7842")]
        bind: SocketAddr,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("oxide=info".parse()?))
        .init();

    let cli = Cli::parse();
    let config = ConverterConfig {
        store_dir: cli.store.clone(),
        registry_url: cli.registry.clone(),
        ..ConverterConfig::default()
    };
    let handler = Arc::new(ExtensionHandler::new(config)?);
    let workbench = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));

    // Auto-mount any previously converted .rvx extensions at startup.
    for ext in handler.list_installed()? {
        workbench.mount_converted_extension(&ext)?;
    }

    match cli.command {
        Commands::Open { path } => {
            let abs = std::fs::canonicalize(&path).unwrap_or(path);
            let uri = Uri::file(&abs);
            if abs.is_file() {
                let text = std::fs::read_to_string(&abs)?;
                workbench.open_text_document(uri.clone(), "plaintext", &text);
            }
            let theme_count = workbench.themes.read().map(|t| t.list().len()).unwrap_or(0);
            let ext_count = workbench.ext_host.list_extensions().len();
            println!(
                "OxideCode Workbench Ready | target={} | mounted_extensions={} | themes={}",
                uri, ext_count, theme_count
            );
        }
        Commands::Ext { action } => match action {
            ExtCommands::Search { query, limit } => {
                let items = handler.search(&query, limit, None).await?;
                for item in items {
                    println!(
                        "{:<40} {:<12} {}",
                        item.extension_id(),
                        item.version,
                        item.display_name.unwrap_or_default()
                    );
                }
            }
            ExtCommands::Pull {
                extension_id,
                version,
                deny_native_addons,
                with_deps,
            } => {
                let req = PullRequest {
                    extension_id,
                    version,
                    registry_url: None,
                    allow_native_sidecar: !deny_native_addons,
                };
                if with_deps {
                    let pack = handler.pull_with_dependencies(req).await?;
                    for ext in &pack.extensions {
                        workbench.mount_converted_extension(ext)?;
                    }
                    println!("{}", serde_json::to_string_pretty(&pack)?);
                } else {
                    let converted = handler.pull_and_convert(req).await?;
                    workbench.mount_converted_extension(&converted)?;
                    println!("{}", serde_json::to_string_pretty(&converted.report)?);
                }
            }
            ExtCommands::Convert {
                vsix_path,
                deny_native_addons,
            } => {
                let converted = handler.convert_local_vsix(&vsix_path, !deny_native_addons)?;
                workbench.mount_converted_extension(&converted)?;
                println!("{}", serde_json::to_string_pretty(&converted.report)?);
            }
            ExtCommands::List { json } => {
                let list = handler.list_installed()?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&list)?);
                } else if list.is_empty() {
                    println!(
                        "No converted .rvx extensions installed in {}",
                        cli.store.display()
                    );
                } else {
                    for ext in list {
                        println!(
                            "{:<36} v{:<10} {:?}  score={}/100 ({:?})",
                            ext.manifest.extension_id,
                            ext.manifest.version,
                            ext.manifest.execution_tier,
                            ext.report.compatibility_score,
                            ext.report.verdict
                        );
                    }
                }
            }
            ExtCommands::Inspect { extension_id } => match handler.get_installed(&extension_id)? {
                Some(ext) => println!("{}", serde_json::to_string_pretty(&ext)?),
                None => anyhow::bail!("Extension '{extension_id}' is not installed"),
            },
            ExtCommands::Serve { bind } => {
                server::serve_handler_api(bind, handler, workbench).await?;
            }
        },
    }

    Ok(())
}
