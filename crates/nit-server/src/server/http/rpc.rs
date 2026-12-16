//! `/rpc` — plain JSON-RPC 2.0 over the procedure registry.
//!
//! Dispatches `method` straight to a procedure and returns its structured
//! result as the JSON-RPC `result`, with no MCP envelope. This is what the
//! CLI calls. `http::mcp` is the other surface
//! over the same procedures.

use axum::extract::{DefaultBodyLimit, State};
use axum::routing::post;
use axum::{Json, Router};

use super::jsonrpc::{JsonRpcRequest, JsonRpcResponse, METHOD_NOT_FOUND};
use crate::server::procedures::{Caller, Ctx};
use crate::state::AppState;

/// The most a request may carry. A hook's report brings a tool call's
/// input and output whole, which the daemon scrubs of secrets and then
/// cuts (`steps::CAP`): a long log must get here to be cut.
const MAX_REQUEST: usize = 64 * 1024 * 1024;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(handler))
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
}

async fn handler(
    State(state): State<AppState>,
    Json(req): Json<JsonRpcRequest>,
) -> Json<JsonRpcResponse> {
    let id = req.id.clone();
    let ctx = Ctx {
        state: &state,
        caller: Caller::Person,
    };
    let response = match state.procedures.get(&req.method) {
        Some(procedure) => match procedure.invoke(&ctx, req.params).await {
            Ok(result) => JsonRpcResponse::ok(id, result),
            Err(e) => JsonRpcResponse::err(id, e.code(), e.to_string()),
        },
        None => JsonRpcResponse::err(
            id,
            METHOD_NOT_FOUND,
            format!("method not found: {}", req.method),
        ),
    };
    Json(response)
}
