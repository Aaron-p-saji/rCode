//! Local Direct HTTP Extension Handler & Converter API (`oxide ext serve`).
//! Spec: `docs/api/EXTENSION_HANDLER_API.md`.

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use oxide_ext_converter::{
    ConvertedExtension, ExtensionHandler, PackPullResult, PullRequest, RegistrySearchItem,
    RVX_SCHEMA_VERSION,
};
use oxide_workbench::OxideWorkbench;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::info;

#[derive(Clone)]
struct ApiState {
    handler: Arc<ExtensionHandler>,
    workbench: Arc<OxideWorkbench>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ApiError {
    error: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
    rvx_schema_version: u32,
    store_dir: String,
    installed_count: usize,
}

#[derive(Debug, Deserialize)]
struct SearchParams {
    q: String,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    registry: Option<String>,
}

fn default_limit() -> usize {
    10
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullApiRequest {
    extension_id: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    registry_url: Option<String>,
    #[serde(default = "default_true")]
    auto_activate: bool,
    #[serde(default = "default_true")]
    allow_native_sidecar: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConvertLocalRequest {
    vsix_path: PathBuf,
    #[serde(default = "default_true")]
    auto_activate: bool,
    #[serde(default = "default_true")]
    allow_native_sidecar: bool,
}

fn default_true() -> bool {
    true
}

type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ApiError>)>;

/// Starts the local loopback HTTP API for direct pull -> convert -> mount operations.
pub async fn serve_handler_api(
    bind_addr: SocketAddr,
    handler: Arc<ExtensionHandler>,
    workbench: Arc<OxideWorkbench>,
) -> anyhow::Result<()> {
    let state = ApiState { handler, workbench };

    let app = Router::new()
        .route("/v1/health", get(health))
        .route("/v1/registry/search", get(search_registry))
        .route("/v1/extensions", get(list_extensions))
        .route("/v1/extensions/:id", get(get_extension))
        .route("/v1/extensions/:id/activate", post(activate_extension))
        .route("/v1/extensions/pull", post(pull_extension))
        .route("/v1/extensions/pull-pack", post(pull_extension_pack))
        .route("/v1/extensions/convert-local", post(convert_local_vsix))
        .with_state(state);

    info!(addr = %bind_addr, "Starting OxideCode Direct Extension Handler API");
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health(State(state): State<ApiState>) -> ApiResult<HealthResponse> {
    let installed = state
        .handler
        .list_installed()
        .map_err(|e| internal_error(e.to_string()))?;
    Ok(Json(HealthResponse {
        status: "ok",
        rvx_schema_version: RVX_SCHEMA_VERSION,
        store_dir: state.handler.store_dir().display().to_string(),
        installed_count: installed.len(),
    }))
}

async fn search_registry(
    State(state): State<ApiState>,
    Query(params): Query<SearchParams>,
) -> ApiResult<Vec<RegistrySearchItem>> {
    let items = state
        .handler
        .search(&params.q, params.limit, params.registry.as_deref())
        .await
        .map_err(|e| bad_gateway(e.to_string()))?;
    Ok(Json(items))
}

async fn list_extensions(State(state): State<ApiState>) -> ApiResult<Vec<ConvertedExtension>> {
    let list = state
        .handler
        .list_installed()
        .map_err(|e| internal_error(e.to_string()))?;
    Ok(Json(list))
}

async fn get_extension(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<ConvertedExtension> {
    let found = state
        .handler
        .get_installed(&id)
        .map_err(|e| internal_error(e.to_string()))?;
    match found {
        Some(ext) => Ok(Json(ext)),
        None => Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: format!("Extension '{id}' is not installed"),
            }),
        )),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ActivateResponse {
    extension_id: String,
    state: &'static str,
    registered_commands: Vec<String>,
}

async fn activate_extension(
    State(state): State<ApiState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<ActivateResponse> {
    state
        .workbench
        .ext_host
        .activate_extension(&id, "*")
        .await
        .map_err(|e| bad_request(e.to_string()))?;

    let mut registered_commands: Vec<String> = state
        .workbench
        .ext_commands
        .read()
        .map(|c| c.iter().cloned().collect())
        .unwrap_or_default();
    registered_commands.sort();

    Ok(Json(ActivateResponse {
        extension_id: id,
        state: "Active",
        registered_commands,
    }))
}

async fn pull_extension(
    State(state): State<ApiState>,
    Json(req): Json<PullApiRequest>,
) -> ApiResult<ConvertedExtension> {
    let pull_req = PullRequest {
        extension_id: req.extension_id,
        version: req.version,
        registry_url: req.registry_url,
        allow_native_sidecar: req.allow_native_sidecar,
    };

    let converted = state
        .handler
        .pull_and_convert(pull_req)
        .await
        .map_err(|e| bad_request(e.to_string()))?;

    if req.auto_activate {
        state
            .workbench
            .mount_converted_extension(&converted)
            .map_err(|e| internal_error(e.to_string()))?;
    }

    Ok(Json(converted))
}

async fn pull_extension_pack(
    State(state): State<ApiState>,
    Json(req): Json<PullApiRequest>,
) -> ApiResult<PackPullResult> {
    let pull_req = PullRequest {
        extension_id: req.extension_id,
        version: req.version,
        registry_url: req.registry_url,
        allow_native_sidecar: req.allow_native_sidecar,
    };

    let pack = state
        .handler
        .pull_with_dependencies(pull_req)
        .await
        .map_err(|e| bad_request(e.to_string()))?;

    if req.auto_activate {
        for ext in &pack.extensions {
            state
                .workbench
                .mount_converted_extension(ext)
                .map_err(|e| internal_error(e.to_string()))?;
        }
    }

    Ok(Json(pack))
}

async fn convert_local_vsix(
    State(state): State<ApiState>,
    Json(req): Json<ConvertLocalRequest>,
) -> ApiResult<ConvertedExtension> {
    let converted = state
        .handler
        .convert_local_vsix(&req.vsix_path, req.allow_native_sidecar)
        .map_err(|e| bad_request(e.to_string()))?;

    if req.auto_activate {
        state
            .workbench
            .mount_converted_extension(&converted)
            .map_err(|e| internal_error(e.to_string()))?;
    }

    Ok(Json(converted))
}

fn bad_request(msg: String) -> (StatusCode, Json<ApiError>) {
    (StatusCode::BAD_REQUEST, Json(ApiError { error: msg }))
}

fn bad_gateway(msg: String) -> (StatusCode, Json<ApiError>) {
    (StatusCode::BAD_GATEWAY, Json(ApiError { error: msg }))
}

fn internal_error(msg: String) -> (StatusCode, Json<ApiError>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ApiError { error: msg }),
    )
}
