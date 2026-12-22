//! The client for the nit daemon: typed procedure calls over `/rpc`, plus
//! `/mcp` itself, for checking what an agent would see, and its stream of
//! changes (`/events`). It is HTTP over the daemon's unix socket.
//!
//! NOTE(canonical): calls to the daemon go through [`Client::call`] with
//! a `nit_api::Method`. The method name and the output type both come
//! from the input type, so a call can't name one method and send
//! another's params.

use std::io::{BufRead, BufReader, Lines};
use std::path::{Path, PathBuf};
use std::time::Duration;

use nit_api::events::{Change, PATH as EVENTS};
use nit_api::workers::WORKER_HEADER;
use nit_api::Method;
use reqwest::blocking::{Client as Http, Response};
use reqwest::StatusCode;
use serde_json::{json, Value};

/// How long one request may take. Nothing waits long.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The base every request is addressed to. The host is never resolved:
/// the socket is where it goes.
const BASE: &str = "http://nit";

pub struct Client {
    socket: PathBuf,
    http: Http,
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("could not reach the nit daemon ({}): {error}", socket.display())]
    Transport {
        socket: PathBuf,
        error: reqwest::Error,
    },
    #[error("the nit daemon answered HTTP {0}")]
    Status(u16),
    #[error("{message} (rpc error {code})")]
    Rpc { code: i64, message: String },
    #[error("could not encode the request: {0}")]
    Encode(serde_json::Error),
    #[error("the daemon's answer was not what this nit expects: {0}")]
    Decode(serde_json::Error),
    #[error("the daemon's answer was not what this nit expects: {0}")]
    Shape(&'static str),
}

impl Client {
    /// A client for the daemon listening on `socket`.
    pub fn new(socket: &Path) -> Self {
        Self {
            socket: socket.to_path_buf(),
            http: Http::builder()
                .timeout(TIMEOUT)
                .unix_socket(socket.to_path_buf())
                .build()
                .expect("http client builds"),
        }
    }

    /// Call a procedure: `client.call(&ServerInfo {})`.
    pub fn call<M: Method>(&self, input: &M) -> Result<M::Output, ClientError> {
        self.call_within(input, TIMEOUT)
    }

    /// Call a procedure, giving up after `timeout`: for a caller that must
    /// not be held up by a slow daemon (a hook a tool waits for).
    pub fn call_within<M: Method>(
        &self,
        input: &M,
        timeout: Duration,
    ) -> Result<M::Output, ClientError> {
        let params = serde_json::to_value(input).map_err(ClientError::Encode)?;
        let result = self.jsonrpc("/rpc", M::NAME, params, timeout)?;
        serde_json::from_value(result).map_err(ClientError::Decode)
    }

    /// One JSON-RPC request to the MCP endpoint (`tools/list`, say): what
    /// an agent connected there would get.
    pub fn mcp(&self, method: &str, params: Value) -> Result<Value, ClientError> {
        self.jsonrpc("/mcp", method, params, TIMEOUT)
    }

    /// Hand one MCP message, as an agent sent it, to the daemon's `/mcp`,
    /// saying which worker's session it is from (if any): its answer, or
    /// `None` for a notification, which has none.
    pub fn mcp_message(
        &self,
        message: &Value,
        worker: Option<&str>,
    ) -> Result<Option<Value>, ClientError> {
        let mut request = self.http.post(format!("{BASE}/mcp")).json(message);
        if let Some(worker) = worker {
            request = request.header(WORKER_HEADER, worker);
        }
        let response = request.send().map_err(|error| self.transport(error))?;
        let response = self.checked(response)?;
        if response.status() == StatusCode::ACCEPTED {
            return Ok(None);
        }
        let answer = response.json().map_err(|error| self.transport(error))?;
        Ok(Some(answer))
    }

    /// Listen to what changes in the daemon (`GET /events`): each change
    /// as it is said, until the connection ends.
    pub fn listen(&self) -> Result<Changes, ClientError> {
        // A stream is open for as long as it is listened to.
        let http = Http::builder()
            .timeout(None)
            .unix_socket(self.socket.clone())
            .build()
            .expect("http client builds");
        let response = http
            .get(format!("{BASE}{EVENTS}"))
            .send()
            .map_err(|error| self.transport(error))?;
        let response = self.checked(response)?;
        Ok(Changes {
            lines: BufReader::new(response).lines(),
        })
    }

    fn jsonrpc(
        &self,
        path: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, ClientError> {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let response = self
            .http
            .post(format!("{BASE}{path}"))
            .timeout(timeout)
            .json(&body)
            .send()
            .map_err(|error| self.transport(error))?;
        let envelope: Value = self
            .checked(response)?
            .json()
            .map_err(|error| self.transport(error))?;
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

    fn transport(&self, error: reqwest::Error) -> ClientError {
        ClientError::Transport {
            socket: self.socket.clone(),
            error,
        }
    }

    fn checked(&self, response: Response) -> Result<Response, ClientError> {
        let status = response.status();
        if status.is_success() {
            Ok(response)
        } else {
            Err(ClientError::Status(status.as_u16()))
        }
    }
}

/// The daemon's changes, as they are said: what [`Client::listen`] gives.
/// It ends when the connection does. An event this nit does not know is
/// passed over.
pub struct Changes {
    lines: Lines<BufReader<Response>>,
}

impl Iterator for Changes {
    type Item = Change;

    fn next(&mut self) -> Option<Change> {
        let (mut name, mut data) = (String::new(), String::new());
        loop {
            let line = self.lines.next()?.ok()?;
            if line.is_empty() {
                if let Some(change) = Change::from_sse(&name, &data) {
                    return Some(change);
                }
                (name, data) = (String::new(), String::new());
            } else if let Some(value) = line.strip_prefix("event:") {
                name = value.trim().to_string();
            } else if let Some(value) = line.strip_prefix("data:") {
                data.push_str(value.trim());
            }
        }
    }
}
