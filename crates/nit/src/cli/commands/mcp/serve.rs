//! `nit mcp serve` — nit's MCP server for one agent session, on stdin
//! and stdout.
//!
//! A harness runs it as a stdio MCP server; it is a bridge to the
//! daemon's `/mcp`, which is reached over the user's socket and which
//! no harness can reach itself. Each message is one line of JSON; each
//! is handed to the daemon as it comes, and its answer written back as
//! one line. A message the daemon could not take is answered with a
//! JSON-RPC error, so the agent sees why rather than waiting.
//!
//! Each message says which worker's session it is from (`NIT_WORKER`,
//! which the session has and so the bridge inherits), so an agent can
//! answer only its own worker's threads.
//!
//! stdout carries the protocol and nothing else. The daemon is started
//! if it is not running: a session started by hand gets nit's tools too.

use std::env;
use std::io::{self, BufRead, Write};

use clap::Args;
use nit_core::config::WORKER_ENV;
use serde_json::{json, Value};

use crate::cli::op::{NoOutput, Op};
use crate::context::{AppCtx, ContextError, Ctx};

/// JSON-RPC's code for a message that is not JSON.
const PARSE_ERROR: i64 = -32700;
/// JSON-RPC's code for an error inside the server: here, not reaching it.
const INTERNAL_ERROR: i64 = -32603;

#[derive(Args, Debug, Clone)]
pub struct Serve {}

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error("could not talk to the agent on stdin and stdout: {0}")]
    Stdio(#[from] io::Error),
}

impl Op for Serve {
    type Context = Ctx;
    type Error = ServeError;
    type Output = NoOutput;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServeError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<NoOutput, ServeError> {
        let worker = env::var(WORKER_ENV).ok().filter(|w| !w.is_empty());
        let stdin = io::stdin();
        let mut stdout = io::stdout().lock();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(answer) = answer(&ctx, &line, worker.as_deref()) {
                writeln!(stdout, "{answer}")?;
                stdout.flush()?;
            }
        }
        Ok(NoOutput)
    }
}

/// The daemon's answer to one message, or an error in its place. `None`
/// for a notification.
fn answer(ctx: &Ctx, line: &str, worker: Option<&str>) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(message) => message,
        Err(e) => return Some(error(Value::Null, PARSE_ERROR, &e.to_string())),
    };
    let id = message.get("id").cloned();
    match ctx.client.mcp_message(&message, worker) {
        Ok(answer) => answer,
        // A notification that failed has nobody to be told.
        Err(e) => id.map(|id| error(id, INTERNAL_ERROR, &e.to_string())),
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}
