//! The HTTP surface.
//!
//! | Route | What |
//! |---|---|
//! | `POST /rpc` | Every procedure, as plain JSON-RPC 2.0 |
//! | `POST /mcp` | The catalogued procedures, as MCP tools |
//! | `/auth/*` | Sign-in: the chooser, each provider, device login for the CLI |
//! | `GET /_status/healthz` | Liveness |
//! | everything else | The web client ([`spa`]), for a signed-in user |
//!
//! `/rpc` and `/mcp` answer with status codes, never login redirects.

pub mod auth;
pub mod health;
pub mod jsonrpc;
pub mod mcp;
pub mod rpc;
pub mod spa;

use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::http::HeaderValue;
use axum::routing::get;
use axum::Router;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

/// Content Security Policy on every response.
///
/// Everything comes from this origin. `script-src` adds
/// `'wasm-unsafe-eval'`, which the web client needs to instantiate its
/// wasm module, and `'unsafe-inline'` for the module loader Trunk inlines
/// into `index.html`. Styles allow `'unsafe-inline'` for the sign-in
/// pages' own `<style>`. Nothing may frame the app.
const CSP: &str = "default-src 'self'; \
                   script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline'; \
                   style-src 'self' 'unsafe-inline'; \
                   img-src 'self' data:; \
                   object-src 'none'; \
                   base-uri 'self'; \
                   frame-ancestors 'none'";

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest("/rpc", rpc::router())
        .nest("/mcp", mcp::router())
        .nest("/auth", auth::router(&state))
        .nest("/_status", health::router())
        // The web client owns everything else: `/`, its client routes, and
        // its hashed assets. Last, so the routes above win.
        .route("/", get(spa::root))
        .fallback(spa::fallback)
        .layer(SetResponseHeaderLayer::if_not_present(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
