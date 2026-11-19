//! The HTTP surface.
//!
//! | Route | What |
//! |---|---|
//! | `POST /rpc` | Every procedure, as plain JSON-RPC 2.0 |
//! | `POST /mcp` | The catalogued procedures, as MCP tools |
//! | `GET /_status/healthz` | Liveness |
//! | `GET /` | One line saying what this is |
//!
//! There are no pages and no sign-in: people use the `nit` CLI, and every
//! call to `/rpc` or `/mcp` carries an API key ([`auth::Caller`]).

pub mod auth;
pub mod health;
pub mod jsonrpc;
pub mod mcp;
pub mod rpc;

use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::http::HeaderValue;
use axum::routing::get;
use axum::Router;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

/// Content Security Policy on every response.
///
/// The server sends JSON and plain text, never a page, so a browser
/// shown a response may load and run nothing, and nothing may frame it.
const CSP: &str = "default-src 'none'; frame-ancestors 'none'";

/// What `/` says to someone who opens the server in a browser.
const ROOT: &str = "This is a nit server. Use the nit CLI: nit login --server <this address>\n\
                    Keys are made on the server: nit-server key create <workspace>\n";

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/rpc", rpc::router())
        .nest("/mcp", mcp::router())
        .nest("/_status", health::router())
        .route("/", get(|| async { ROOT }))
        .layer(SetResponseHeaderLayer::if_not_present(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
