//! `nit mcp …` — the daemon's MCP side, as an agent sees it.

pub mod tools;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum McpCommand {
        /// List the tools an agent connected to the daemon gets
        Tools(tools::Tools),
    }
}
