//! The MCP request handler: `initialize`, `ping`, `tools/list`,
//! `tools/call`, nit's skills as `prompts/list` and `prompts/get`, and
//! notifications.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::McpServer;
use crate::server::http::jsonrpc::{
    JsonRpcRequest, JsonRpcResponse, INVALID_PARAMS, METHOD_NOT_FOUND,
};
use nit_api::workers::WORKER_HEADER;
use uuid::Uuid;

use crate::server::procedures::{Caller, Ctx};
use crate::skills::Skill;
use crate::state::AppState;

const PROTOCOL_VERSION: &str = "2025-06-18";
const SERVER_NAME: &str = "nit";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub async fn handler(
    State(state): State<AppState>,
    headers: HeaderMap,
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
            // The worker whose session the agent is in, as its bridge says.
            let worker = headers
                .get(WORKER_HEADER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| Uuid::parse_str(value).ok());
            let ctx = Ctx {
                state: &state,
                caller: Caller::Agent(worker),
            };
            match tools_call(&req.params, &ctx, &state.mcp).await {
                Ok(result) => JsonRpcResponse::ok(id, result),
                Err((code, message)) => JsonRpcResponse::err(id, code, message),
            }
        }
        // Skills as prompts: a harness lists them as slash commands.
        "prompts/list" => JsonRpcResponse::ok(id, prompts_list()),
        "prompts/get" => match prompts_get(&req.params) {
            Ok(result) => JsonRpcResponse::ok(id, result),
            Err((code, message)) => JsonRpcResponse::err(id, code, message),
        },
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
        "capabilities": { "tools": {}, "prompts": {} },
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

/// Every skill nit ships, as a prompt.
fn prompts_list() -> Value {
    let prompts: Vec<Value> = Skill::builtin()
        .iter()
        .map(|skill| json!({ "name": skill.name(), "description": skill.description() }))
        .collect();
    json!({ "prompts": prompts })
}

/// One skill as a prompt. It takes no arguments and is the instructions
/// alone, as one user message: the person says what they want in the
/// conversation.
fn prompts_get(params: &Value) -> Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((INVALID_PARAMS, "missing prompt name".to_string()))?;
    let skill = Skill::named(name).ok_or_else(|| {
        let known: Vec<&str> = Skill::builtin().iter().map(Skill::name).collect();
        (
            INVALID_PARAMS,
            format!("unknown prompt `{name}`: there is {}", known.join(", ")),
        )
    })?;
    Ok(json!({
        "description": skill.description(),
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": skill.body() },
        }],
    }))
}
