#![forbid(unsafe_code)]
//! `oxide`: Unified CLI for OxideCode and the Direct VS Code Extension Handler & Converter API.

mod server;

use anyhow::Result;
use clap::{Parser, Subcommand};
use oxide_base::{CancellationToken, Uri};
use oxide_ext_converter::{
    ConverterConfig, ExtensionHandler, PullRequest, RegistrySource, DEFAULT_OPEN_VSX_URL,
};
use oxide_platform::{SecretStorageService, StorageService, WorkspaceTrustState};
use oxide_workbench::{
    bind_main_thread_rpc, start_remote_server, FileWatcherService, OxideWorkbench,
    RemoteServerConfig, WatcherConfig,
};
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

    /// Base URL for custom Open VSX or VS Gallery extension registry
    #[arg(
        long,
        global = true,
        env = "OXIDE_EXTENSION_REGISTRY",
        default_value = DEFAULT_OPEN_VSX_URL
    )]
    registry: String,

    /// Marketplace source: all (VS Code + Open VSX), vscode, openvsx, or a custom URL
    #[arg(
        long,
        global = true,
        env = "OXIDE_REGISTRY_SOURCE",
        default_value = "all"
    )]
    source: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Launch OxideCode Desktop Workbench UI (or pass --headless for CLI smoke boot)
    Open {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Run without spawning the GPU desktop window (useful in headless CI)
        #[arg(long, default_value_t = false)]
        headless: bool,
    },
    /// Universal VS Code Extension Handler & Converter commands
    Ext {
        #[command(subcommand)]
        action: ExtCommands,
    },
    /// Headless Remote SSH / WSL / Container Server (`oxide-rpc` over TCP)
    Remote {
        #[command(subcommand)]
        action: RemoteCommands,
    },
}

#[derive(Debug, Subcommand)]
enum RemoteCommands {
    /// Start an authenticated headless Remote OxideCode RPC server
    Serve {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, default_value = "127.0.0.1:7843")]
        bind: SocketAddr,
        #[arg(long, env = "OXIDE_REMOTE_TOKEN", default_value = "oxide-dev-token")]
        token: String,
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
    /// Activate an installed .rvx extension inside the isolated Extension Host and inspect live Workbench RPC effects
    Activate {
        /// Canonical VS Code extension ID (e.g. usernamehw.errorlens)
        extension_id: String,
        /// Optional extension command ID to invoke immediately after activation
        #[arg(long)]
        command: Option<String>,
    },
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
    let registry_source = if cli.registry != DEFAULT_OPEN_VSX_URL && cli.source == "all" {
        RegistrySource::Custom(cli.registry.clone())
    } else {
        RegistrySource::parse(&cli.source)
    };
    let config = ConverterConfig {
        store_dir: cli.store.clone(),
        registry_url: cli.registry.clone(),
        registry_source,
        ..ConverterConfig::default()
    };
    let handler = Arc::new(ExtensionHandler::new(config)?);
    let store_root = cli
        .store
        .parent()
        .unwrap_or_else(|| std::path::Path::new(".oxide-store"));
    let storage_path = store_root.join("state.redb");
    let storage = StorageService::open(&storage_path)
        .map(Arc::new)
        .unwrap_or_else(|_| Arc::new(StorageService::in_memory()));
    let secrets = SecretStorageService::open(
        &store_root.join("secrets.redb"),
        &store_root.join("secret.key"),
    )
    .or_else(|_| SecretStorageService::in_memory())
    .map(Arc::new)?;
    let workbench = Arc::new(OxideWorkbench::with_storage_and_secrets(
        WorkspaceTrustState::Trusted,
        storage,
        secrets,
    ));
    bind_main_thread_rpc(&workbench);

    // Auto-mount any previously converted .rvx extensions at startup.
    for ext in handler.list_installed()? {
        workbench.mount_converted_extension(&ext)?;
    }

    match cli.command {
        Commands::Open { path, headless } => {
            let abs = oxide_workbench::normalize_fs_path(&path);
            let uri = Uri::file(&abs);
            let ws_root = if abs.is_file() {
                abs.parent().unwrap_or(&abs).to_path_buf()
            } else {
                abs.clone()
            };
            workbench.open_workspace_folder(&ws_root);
            if abs.is_file() {
                let _ = workbench.open_file_from_disk(&abs);
            }
            let _watcher =
                FileWatcherService::watch_workspace(&ws_root, WatcherConfig::default()).ok();

            let theme_count = workbench.themes.read().map(|t| t.list().len()).unwrap_or(0);
            let ext_count = workbench.ext_host.list_extensions().len();
            println!(
                "OxideCode Workbench Ready | target={} | mounted_extensions={} | themes={}",
                uri, ext_count, theme_count
            );

            if !headless {
                #[cfg(feature = "desktop-ui")]
                {
                    let rt_handle = tokio::runtime::Handle::current();
                    oxide_workbench::ui::launch_desktop_app(
                        Arc::clone(&workbench),
                        Arc::clone(&handler),
                        rt_handle,
                    )
                    .map_err(|e| anyhow::anyhow!("Desktop UI exited with error: {e}"))?;
                }
                #[cfg(not(feature = "desktop-ui"))]
                {
                    println!("Built without `desktop-ui` feature; running in headless mode.");
                }
            }
        }
        Commands::Ext { action } => match action {
            ExtCommands::Search { query, limit } => {
                let items = handler.search(&query, limit, None).await?;
                for item in items {
                    let src = item.registry_name().to_string();
                    println!(
                        "{:<40} {:<12} {:<16} {}",
                        item.extension_id(),
                        item.version,
                        src,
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
            ExtCommands::Activate {
                extension_id,
                command,
            } => {
                workbench
                    .ext_host
                    .activate_extension(&extension_id, "*")
                    .await?;
                let command_result = if let Some(cmd_id) = command.as_deref() {
                    Some(
                        workbench
                            .ext_host
                            .execute_extension_command(cmd_id, vec![], CancellationToken::none())
                            .await?,
                    )
                } else {
                    None
                };
                // Give fire-and-forget MainThread RPC notifications a short window to settle.
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;

                let registered_commands: Vec<String> = workbench
                    .ext_commands
                    .read()
                    .map(|c| {
                        let mut v: Vec<String> = c.iter().cloned().collect();
                        v.sort();
                        v
                    })
                    .unwrap_or_default();
                let status_bar_items = workbench
                    .status_bar
                    .read()
                    .map(|s| s.list())
                    .unwrap_or_default();
                let output_channels = workbench
                    .output_channels
                    .read()
                    .map(|o| o.channel_names())
                    .unwrap_or_default();
                let (errors, warnings) = workbench
                    .diagnostics
                    .read()
                    .map(|d| d.counts())
                    .unwrap_or((0, 0));
                let notifications: Vec<String> = workbench
                    .notifications
                    .read()
                    .map(|n| n.active().iter().map(|i| i.message.clone()).collect())
                    .unwrap_or_default();

                let summary = serde_json::json!({
                    "extensionId": extension_id,
                    "state": "Active",
                    "commandResult": command_result,
                    "registeredCommands": registered_commands,
                    "statusBarItems": status_bar_items,
                    "outputChannels": output_channels,
                    "diagnostics": { "errors": errors, "warnings": warnings },
                    "notifications": notifications,
                });
                println!("{}", serde_json::to_string_pretty(&summary)?);
                workbench.ext_host.js_host().shutdown().await;
            }
            ExtCommands::Serve { bind } => {
                server::serve_handler_api(bind, handler, workbench).await?;
            }
        },
        Commands::Remote { action } => match action {
            RemoteCommands::Serve { path, bind, token } => {
                let abs = oxide_workbench::normalize_fs_path(&path);
                workbench.open_workspace_folder(&abs);
                let running = start_remote_server(
                    RemoteServerConfig {
                        bind_addr: bind,
                        auth_token: token,
                    },
                    Arc::clone(&workbench.rpc_router),
                )
                .await?;
                println!(
                    "OxideCode Remote Server listening on {} | workspace={} (Ctrl+C to stop)",
                    running.local_addr(),
                    abs.display()
                );
                tokio::signal::ctrl_c().await?;
                running.stop();
            }
        },
    }

    Ok(())
}
