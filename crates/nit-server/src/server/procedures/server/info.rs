//! `server_info` — what this server is and what it can be asked.

use std::process;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::server::info::ServerInfoOutput;
use nit_api::API_VERSION;
use nit_core::VERSION;

use crate::server::procedures::{no_input, timestamp, Ctx, Procedure, ProcedureError};
use crate::state::MCP_CATALOGUE;

pub use nit_api::server::ServerInfo;

#[async_trait]
impl Procedure for ServerInfo {
    fn description() -> &'static str {
        "Returns what this nit daemon is: its version, process, where it listens and keeps its \
         data, every procedure it serves over /rpc, and which of those are MCP tools."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ServerInfoOutput, ProcedureError> {
        let mut mcp_tools: Vec<String> = MCP_CATALOGUE.iter().map(|n| n.to_string()).collect();
        mcp_tools.sort_unstable();
        Ok(ServerInfoOutput {
            name: "nit".to_string(),
            version: VERSION.to_string(),
            api_version: API_VERSION,
            pid: process::id(),
            started_at: timestamp(&ctx.state.started_at),
            socket: ctx.state.paths.socket().display().to_string(),
            data_dir: ctx.state.paths.data_dir().display().to_string(),
            mux: ctx.state.mux.name().to_string(),
            detached: ctx.state.environment.detached,
            procedures: ctx
                .state
                .procedures
                .names()
                .into_iter()
                .map(str::to_string)
                .collect(),
            mcp_tools,
        })
    }
}
