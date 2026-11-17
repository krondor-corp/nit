//! `server_info` — what this server is and what it can be asked.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::server::info::ServerInfoOutput;

use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};
use crate::state::MCP_CATALOGUE;

pub use nit_api::server::ServerInfo;

#[async_trait]
impl Procedure for ServerInfo {
    fn description() -> &'static str {
        "Returns the server's name and version, every procedure it serves over /rpc, and \
         which of those are exposed to agents as MCP tools."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ServerInfoOutput, ProcedureError> {
        let mut mcp_tools: Vec<String> = MCP_CATALOGUE.iter().map(|n| n.to_string()).collect();
        mcp_tools.sort_unstable();
        Ok(ServerInfoOutput {
            name: "nit".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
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
