//! Typed calls to the daemon: JSON-RPC over `POST /rpc`, as the CLI makes
//! them, through `nit web`'s relay (whose cookie the browser sends).
//!
//! NOTE(canonical): the app calls the daemon only through [`call`] with a
//! `nit_api::Method`: the name and output type come from the input type.

use std::fmt;

use gloo_net::http::Request;
use nit_api::Method;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum ApiError {
    /// The relay or the daemon could not be reached.
    Transport(String),
    /// An HTTP status other than 200: the relay's 401 when its token is
    /// gone (`nit web` stopped, or another run's page).
    Status(u16, String),
    /// The procedure refused, saying why.
    Rpc(String),
    /// An answer this app does not read: another version's daemon.
    Decode(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(e) => write!(f, "could not reach nit: {e}"),
            Self::Status(401, _) => write!(
                f,
                "this page's `nit web` has stopped: run it again and open its link"
            ),
            Self::Status(code, body) => write!(f, "nit answered HTTP {code}: {}", body.trim()),
            Self::Rpc(message) => f.write_str(message),
            Self::Decode(e) => write!(f, "nit's answer was not what this page expects: {e}"),
        }
    }
}

#[derive(Deserialize)]
struct Reply {
    result: Option<Value>,
    error: Option<RpcError>,
}

#[derive(Deserialize)]
struct RpcError {
    message: String,
}

/// Call a procedure: `call(&RepoLs {}).await`.
pub async fn call<M: Method>(input: &M) -> Result<M::Output, ApiError> {
    let params = serde_json::to_value(input).map_err(|e| ApiError::Decode(e.to_string()))?;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": M::NAME, "params": params });
    let response = Request::post("/rpc")
        .json(&body)
        .map_err(|e| ApiError::Transport(e.to_string()))?
        .send()
        .await
        .map_err(|e| ApiError::Transport(e.to_string()))?;
    if response.status() != 200 {
        let text = response.text().await.unwrap_or_default();
        return Err(ApiError::Status(response.status(), text));
    }
    let reply: Reply = response
        .json()
        .await
        .map_err(|e| ApiError::Decode(e.to_string()))?;
    if let Some(error) = reply.error {
        return Err(ApiError::Rpc(error.message));
    }
    let result = reply
        .result
        .ok_or_else(|| ApiError::Decode("no result".into()))?;
    serde_json::from_value(result).map_err(|e| ApiError::Decode(e.to_string()))
}
