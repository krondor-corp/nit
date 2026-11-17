//! `server_info` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "server_info";

/// What server this is — no input.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ServerInfo {}

impl Method for ServerInfo {
    const NAME: &'static str = NAME;
    type Output = ServerInfoOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServerInfoOutput {
    pub name: String,
    pub version: String,
    /// The procedures this server serves over `/rpc`, by name.
    pub procedures: Vec<String>,
    /// The subset of those exposed to agents as MCP tools over `/mcp`.
    pub mcp_tools: Vec<String>,
}
