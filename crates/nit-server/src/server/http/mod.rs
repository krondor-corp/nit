//! The HTTP surface.
//!
//! | Route | What |
//! |---|---|
//! | `POST /rpc` | Every procedure, as plain JSON-RPC 2.0 |
//! | `POST /mcp` | The catalogued procedures, as MCP tools |
//! | `/auth/*` | Sign-in: the chooser, each provider, device login for the CLI |
//! | `GET /` | Who you're signed in as (there is no web app yet) |
//! | `GET /_status/healthz` | Liveness |
//!
//! `/rpc` and `/mcp` answer with status codes, never login redirects.

pub mod auth;
pub mod health;
pub mod home;
pub mod jsonrpc;
pub mod mcp;
pub mod rpc;

use axum::routing::get;
use axum::Router;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(home::handler))
        .nest("/rpc", rpc::router())
        .nest("/mcp", mcp::router())
        .nest("/auth", auth::router(&state))
        .nest("/_status", health::router())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
