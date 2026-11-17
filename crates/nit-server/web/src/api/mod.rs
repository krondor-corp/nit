//! The typed client: procedure calls over `/rpc`.
//!
//! Every call is a `nit_api::Method` — the same input and output types
//! the server executes and the CLI calls — sent as JSON-RPC through the
//! browser's `fetch`. The session cookie rides along (same origin), so
//! there is no token here.
//!
//! NOTE(canonical): pages call the server only through [`call`].

use std::fmt;

use gloo_net::http::Request;
use nit_api::Method;
use serde_json::{json, Value};

/// A browser session names the workspace a call acts in with this header.
const WORKSPACE_HEADER: &str = "x-nit-workspace";

/// The server's code for a domain failure: not found, a stale version, …
const FAILED: i64 = -32000;

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    /// The session ran out (401): sign in again.
    Unauthorized,
    /// The server answered with a JSON-RPC error.
    Rpc { code: i64, message: String },
    /// The request didn't complete, or the answer made no sense.
    Network(String),
}

impl ApiError {
    /// A domain failure the user can act on, as opposed to a bug or an
    /// outage.
    pub fn is_failed(&self) -> bool {
        matches!(self, ApiError::Rpc { code: FAILED, .. })
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Unauthorized => f.write_str("you are signed out"),
            ApiError::Rpc { message, .. } => f.write_str(message),
            ApiError::Network(why) => f.write_str(why),
        }
    }
}

/// Call a procedure, in `workspace` (`None`: the caller's first).
pub async fn call<M: Method>(workspace: Option<&str>, input: &M) -> Result<M::Output, ApiError> {
    let network = |e: &dyn fmt::Display| ApiError::Network(e.to_string());
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": M::NAME, "params": input });

    let mut request = Request::post("/rpc").header("content-type", "application/json");
    if let Some(workspace) = workspace.filter(|w| !w.is_empty()) {
        request = request.header(WORKSPACE_HEADER, workspace);
    }
    let response = request
        .body(body.to_string())
        .map_err(|e| network(&e))?
        .send()
        .await
        .map_err(|e| network(&e))?;

    match response.status() {
        401 => return Err(ApiError::Unauthorized),
        200 => {}
        status => {
            let text = response.text().await.unwrap_or_default();
            return Err(ApiError::Network(if text.is_empty() {
                format!("the server answered HTTP {status}")
            } else {
                text
            }));
        }
    }
    let text = response.text().await.map_err(|e| network(&e))?;
    let envelope: Value = serde_json::from_str(&text).map_err(|e| network(&e))?;
    if let Some(error) = envelope.get("error").filter(|e| !e.is_null()) {
        return Err(ApiError::Rpc {
            code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_string(),
        });
    }
    let result = envelope.get("result").cloned().unwrap_or(Value::Null);
    serde_json::from_value(result).map_err(|e| network(&e))
}
