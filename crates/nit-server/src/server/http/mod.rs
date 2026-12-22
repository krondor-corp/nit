//! The HTTP surface.
//!
//! | Route | What |
//! |---|---|
//! | `POST /rpc` | Every procedure, as plain JSON-RPC 2.0 |
//! | `POST /mcp` | The catalogued procedures, as MCP tools |
//! | `GET /events` | What changed, as Server-Sent Events (`events`) |
//! | `GET /_status/healthz` | Liveness |
//! | `GET` anything else | The web app (`app`) |
//!
//! There is no sign-in: the daemon's unix socket, which only its user
//! can open, is the way in. A browser reaches it through `nit web`, and
//! is answered only from the daemon's own pages (`origin`).

pub mod app;
pub mod events;
pub mod health;
pub mod jsonrpc;
pub mod mcp;
pub mod origin;
pub mod rpc;

use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::http::HeaderValue;
use axum::middleware;
use axum::routing::get;
use axum::Router;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use nit_api::events::PATH;

use crate::state::AppState;

/// Content Security Policy on every response but the app's, which sets
/// its own (`app`): JSON and plain text may load and run nothing, and
/// nothing may frame them.
const CSP: &str = "default-src 'none'; frame-ancestors 'none'";

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/rpc", rpc::router())
        .nest("/mcp", mcp::router())
        .nest(PATH, events::router())
        .nest("/_status", health::router())
        .fallback(get(app::serve))
        .layer(middleware::from_fn(origin::same_origin))
        .layer(SetResponseHeaderLayer::if_not_present(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
