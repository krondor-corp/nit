//! `nit mcp config` — the entry that connects an agent to this server's
//! MCP endpoint, as the JSON most agents' config files take
//! (`.mcp.json` for Claude Code).

use std::fmt;

use clap::Args;
use serde_json::{json, Value};

use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::Op;

#[derive(Args)]
pub struct McpConfig {
    /// What to call the server in the agent's config
    #[arg(long, default_value = "nit")]
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum McpConfigError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error("not logged in: run `nit login` first, so there is a key to give the agent")]
    NoKey,
}

pub struct McpConfigOutput(Value);

impl fmt::Display for McpConfigOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match serde_json::to_string_pretty(&self.0) {
            Ok(s) => f.write_str(&s),
            Err(e) => write!(f, "<serialize error: {e}>"),
        }
    }
}

impl Op for McpConfig {
    type Output = McpConfigOutput;
    type Error = McpConfigError;

    fn run(&self, ctx: &Ctx) -> Result<McpConfigOutput, McpConfigError> {
        // An agent's MCP client speaks HTTP to an address, so this is for
        // a daemon that listens on one.
        let server = ctx.server()?;
        let key = ctx.api_key().ok_or(McpConfigError::NoKey)?;
        Ok(McpConfigOutput(entry(&self.name, server, key)))
    }
}

fn entry(name: &str, server: &str, key: &str) -> Value {
    json!({
        "mcpServers": {
            name: {
                "type": "http",
                "url": format!("{server}/mcp"),
                "headers": { "Authorization": format!("Bearer {key}") },
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_points_at_the_mcp_endpoint_with_the_key() {
        let config = entry("nit", "https://nit.example.com", "nit_abc");
        let server = &config["mcpServers"]["nit"];
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], "https://nit.example.com/mcp");
        assert_eq!(server["headers"]["Authorization"], "Bearer nit_abc");
    }
}
