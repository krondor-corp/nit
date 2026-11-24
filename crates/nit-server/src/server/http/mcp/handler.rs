//! The MCP request handler: `initialize`, `ping`, `tools/list`,
//! `tools/call`, and notifications.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::McpServer;
use crate::server::http::auth::Authenticated;
use crate::server::http::jsonrpc::{
    JsonRpcRequest, JsonRpcResponse, INVALID_PARAMS, METHOD_NOT_FOUND,
};
use crate::server::procedures::Ctx;
use crate::state::AppState;

const PROTOCOL_VERSION: &str = "2025-06-18";
const SERVER_NAME: &str = "nit";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub async fn handler(
    State(state): State<AppState>,
    caller: Authenticated,
    Json(req): Json<JsonRpcRequest>,
) -> Response {
    // A notification (no id — `notifications/initialized`, say) is
    // acknowledged and never answered with a body.
    let Some(id) = req.id.clone() else {
        return StatusCode::ACCEPTED.into_response();
    };
    let id = Some(id);
    let response = match req.method.as_str() {
        "initialize" => JsonRpcResponse::ok(id, initialize()),
        "ping" => JsonRpcResponse::ok(id, json!({})),
        "tools/list" => JsonRpcResponse::ok(id, json!({ "tools": state.mcp.list() })),
        "tools/call" => {
            let ctx = caller.ctx(&state);
            match tools_call(&req.params, &ctx, &state.mcp).await {
                Ok(result) => JsonRpcResponse::ok(id, result),
                Err((code, message)) => JsonRpcResponse::err(id, code, message),
            }
        }
        _ => JsonRpcResponse::err(
            id,
            METHOD_NOT_FOUND,
            format!("method not found: {}", req.method),
        ),
    };
    Json(response).into_response()
}

fn initialize() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
        "capabilities": { "tools": {} },
    })
}

async fn tools_call(
    params: &Value,
    ctx: &Ctx<'_>,
    mcp: &McpServer,
) -> Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((INVALID_PARAMS, "missing tool name".to_string()))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    mcp.call(name, ctx, args).await
}
