mod auth;
mod config;
mod debug;
mod masking;
mod model_routing;
mod upstream;

use axum::{
    body::Bytes,
    extract::{ConnectInfo, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::json;
use std::{net::SocketAddr, sync::Arc, time::Instant};
use tower_http::{cors::{Any, CorsLayer}, trace::TraceLayer};
use tracing::{info, warn};

use crate::{auth::{is_authorized, unauthorized}, config::Config, debug::DebugStore, masking::mask_secret, upstream::{error_response, UpstreamClient}};

#[derive(Clone)]
struct AppState {
    cfg: Config,
    started_at: Instant,
    upstream: UpstreamClient,
    debug: DebugStore,
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cfg = Config::from_env();
    if cfg.upstream_api_key.is_empty() {
        warn!("UPSTREAM_API_KEY is empty; upstream calls will likely fail");
    }

    let debug = DebugStore::new(cfg.clone());
    let upstream = UpstreamClient::new(cfg.clone(), debug.clone());
    let state = Arc::new(AppState {
        cfg: cfg.clone(),
        started_at: Instant::now(),
        upstream,
        debug,
    });

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers(Any);

    let app = Router::new()
        .route("/health", get(health_handler))
        .route("/v1/models", get(models_handler))
        .route("/v1/chat/completions", post(chat_completions_handler))
        .route("/debug/last", get(debug_last_handler))
        .with_state(state)
        .layer(cors)
        .layer(TraceLayer::new_for_http());

    let addr = cfg.bind_addr();
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));

    info!(
        "qwen-kolibri-rust-gateway listening on http://{}:{}, upstream={}, local_key={}",
        cfg.host,
        cfg.port,
        cfg.upstream_base_url,
        mask_secret(&cfg.local_api_key)
    );

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .await
        .expect("server");
}

async fn health_handler(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let cfg = &state.cfg;
    Json(json!({
        "ok": true,
        "name": "qwen-kolibri-rust-gateway",
        "version": env!("CARGO_PKG_VERSION"),
        "base_url": cfg.base_url(),
        "upstream_base_url": cfg.upstream_base_url,
        "default_model": cfg.upstream_default_model,
        "enable_thinking": cfg.enable_thinking,
        "enable_web_search": cfg.enable_web_search,
        "allow_model_suffix": cfg.allow_model_suffix,
        "allow_localhost_no_auth": cfg.allow_localhost_no_auth,
        "uptime_sec": state.started_at.elapsed().as_secs(),
    }))
}

async fn debug_last_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !is_authorized(&headers, Some(remote), &state.cfg) {
        return unauthorized();
    }

    let value = state.debug.get_last_value().await;
    (StatusCode::OK, Json(value)).into_response()
}

async fn models_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !is_authorized(&headers, Some(remote), &state.cfg) {
        return unauthorized();
    }

    state.upstream.proxy_models().await
}

async fn chat_completions_handler(
    State(state): State<Arc<AppState>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_authorized(&headers, Some(remote), &state.cfg) {
        return unauthorized();
    }

    if body.is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "empty request body");
    }

    state.upstream.proxy_chat_completions(body).await
}
