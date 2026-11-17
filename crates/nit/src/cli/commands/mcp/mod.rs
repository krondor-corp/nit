//! `nit mcp …` — connect an agent to the server over MCP.

pub mod config;
pub mod tools;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum McpCommand {
        /// Print the MCP server entry for an agent's config (contains your key)
        Config(config::McpConfig),
        /// List the tools an agent connected to the server gets
        Tools(tools::Tools),
    }
}
