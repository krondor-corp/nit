//! `server_info` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "server_info";

/// What daemon this is — no input.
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
    /// The procedures' version (`nit_api::API_VERSION`): a client of
    /// another refuses to go on. 0 from a daemon older than this field.
    #[serde(default)]
    pub api_version: u32,
    /// The daemon's process id.
    pub pid: u32,
    /// When it started, RFC 3339.
    pub started_at: String,
    /// The unix socket commands call.
    pub socket: String,
    /// Where it keeps the database and workers' files.
    pub data_dir: String,
    /// The multiplexer workers' sessions go in.
    pub mux: String,
    /// The procedures it serves over `/rpc`, by name.
    pub procedures: Vec<String>,
    /// The subset of those exposed to agents as MCP tools over `/mcp`.
    pub mcp_tools: Vec<String>,
}
