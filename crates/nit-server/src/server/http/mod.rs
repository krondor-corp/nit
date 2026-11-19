//! The HTTP surface.
//!
//! | Route | What |
//! |---|---|
//! | `POST /rpc` | Every procedure, as plain JSON-RPC 2.0 |
//! | `POST /mcp` | The catalogued procedures, as MCP tools |
//! | `/auth/*` | Sign-in: the chooser, each provider, device login for the CLI |
//! | `GET /_status/healthz` | Liveness |
//! | `GET /` | One line saying what this is |
//!
//! There is no web client: people use the `nit` CLI. `/rpc` and `/mcp`
//! answer with status codes, never login redirects.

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
/// Everything comes from this origin, and the sign-in pages run no
/// scripts. Styles allow `'unsafe-inline'` for those pages' own
/// `<style>`. Nothing may frame them.
const CSP: &str = "default-src 'self'; \
                   script-src 'self'; \
                   style-src 'self' 'unsafe-inline'; \
                   img-src 'self' data:; \
                   object-src 'none'; \
                   base-uri 'self'; \
                   frame-ancestors 'none'";

/// What `/` says. Sign-in lands here when it had nowhere else to go.
const ROOT: &str = "This is a nit server. Use the nit CLI: nit login --server <this address>\n";

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/rpc", rpc::router())
        .nest("/mcp", mcp::router())
        .nest("/auth", auth::router(&state))
        .nest("/_status", health::router())
        .route("/", get(|| async { ROOT }))
        .layer(SetResponseHeaderLayer::if_not_present(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
