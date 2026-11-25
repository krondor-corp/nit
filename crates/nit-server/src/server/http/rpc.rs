//! `/rpc` — plain JSON-RPC 2.0 over the procedure registry.
//!
//! Dispatches `method` straight to a procedure and returns its structured
//! result as the JSON-RPC `result`, with no MCP envelope. This is what the
//! CLI calls. `http::mcp` is the other surface
//! over the same procedures.

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};

use super::jsonrpc::{JsonRpcRequest, JsonRpcResponse, METHOD_NOT_FOUND};
use crate::server::procedures::{Caller, Ctx};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/", post(handler))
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
