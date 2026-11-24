//! The client for a nit daemon: typed procedure calls over `/rpc`, plus
//! `/mcp` itself, for checking what an agent would see. It is HTTP
//! either way: over the account's unix socket, or to an address.
//!
//! NOTE(canonical): server calls go through [`Client::call`] with a
//! `nit_api::Method`. The method name and the output type both come from
//! the input type, so a call can't name one method and send another's
//! params.

use std::path::Path;
use std::time::Duration;

use nit_api::Method;
use reqwest::blocking::{Client as Http, RequestBuilder, Response};
use reqwest::StatusCode;
use serde_json::{json, Value};

/// How long one request may take. Nothing waits long.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The base every request to the socket is addressed to. The host is
/// never resolved: the socket is where it goes.
const LOCAL_BASE: &str = "http://nit";

pub struct Client {
    /// What the daemon is called in messages: an address, or the socket.
    server: String,
    base: String,
    api_key: Option<String>,
    http: Http,
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("could not reach {server}: {source}")]
    Transport {
        server: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("not logged in to {0}: run `nit login`")]
    Unauthorized(String),
    #[error("{server} refused the request: {message}")]
    Forbidden { server: String, message: String },
    #[error("{server} answered HTTP {status}")]
    Status { server: String, status: u16 },
    #[error("{message} (rpc error {code})")]
    Rpc { code: i64, message: String },
    #[error("could not encode the request: {0}")]
    Encode(#[source] serde_json::Error),
    #[error("the server's answer was not what this nit expects: {0}")]
    Decode(#[source] serde_json::Error),
    #[error("the server's answer was not what this nit expects: {0}")]
    Shape(&'static str),
}

impl Client {
    /// A client for the daemon at an address, which will want a key.
    pub fn remote(server: &str, api_key: Option<String>) -> Self {
        let server = server.trim_end_matches('/').to_string();
        Self {
            base: server.clone(),
            server,
            api_key,
            http: Http::builder()
                .timeout(TIMEOUT)
                .build()
                .expect("http client builds"),
        }
    }

    /// A client for this account's own daemon, on its socket. A key is
    /// only sent when the caller is something other than the account: a
    /// worker's session.
    pub fn local(socket: &Path, api_key: Option<String>) -> Self {
        Self {
            server: format!("the nit daemon ({})", socket.display()),
            base: LOCAL_BASE.to_string(),
            api_key,
            http: Http::builder()
                .timeout(TIMEOUT)
                .unix_socket(socket.to_path_buf())
                .build()
                .expect("http client builds"),
        }
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    /// Call a procedure: `client.call(&WhoAmI {})`.
    pub fn call<M: Method>(&self, input: &M) -> Result<M::Output, ClientError> {
        let params = serde_json::to_value(input).map_err(ClientError::Encode)?;
        let result = self.jsonrpc("/rpc", M::NAME, params)?;
        serde_json::from_value(result).map_err(ClientError::Decode)
    }

    /// One JSON-RPC request to the MCP endpoint (`tools/list`, say): what
    /// an agent connected there would get.
    pub fn mcp(&self, method: &str, params: Value) -> Result<Value, ClientError> {
        self.jsonrpc("/mcp", method, params)
    }

    fn jsonrpc(&self, path: &str, method: &str, params: Value) -> Result<Value, ClientError> {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let mut request = self.http.post(self.url(path)).json(&body);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        let response = self.checked(self.send(request)?)?;
        let envelope: Value = response.json().map_err(|source| self.transport(source))?;
        if let Some(error) = envelope.get("error").filter(|e| !e.is_null()) {
            return Err(ClientError::Rpc {
                code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                message: error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
                    .to_string(),
            });
        }
        Ok(envelope.get("result").cloned().unwrap_or(Value::Null))
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn send(&self, request: RequestBuilder) -> Result<Response, ClientError> {
        request.send().map_err(|source| self.transport(source))
    }

    fn transport(&self, source: reqwest::Error) -> ClientError {
        ClientError::Transport {
            server: self.server.clone(),
            source,
        }
    }

    /// Turn the statuses that mean something into errors that say so.
    fn checked(&self, response: Response) -> Result<Response, ClientError> {
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(ClientError::Unauthorized(self.server.clone()));
        }
        if status == StatusCode::FORBIDDEN {
            return Err(ClientError::Forbidden {
                server: self.server.clone(),
                message: response.text().unwrap_or_default(),
            });
        }
        if !status.is_success() {
            return Err(ClientError::Status {
                server: self.server.clone(),
                status: status.as_u16(),
            });
        }
        Ok(response)
    }
}
