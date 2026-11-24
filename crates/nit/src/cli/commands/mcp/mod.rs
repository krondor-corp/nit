//! `nit mcp …` — the daemon's MCP side: as an agent sees it, and the
//! bridge an agent's session runs to reach it.

pub mod serve;
pub mod tools;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// nit's tools for agents, over MCP
#[derive(Args, Debug, Clone)]
pub struct Mcp {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// List the tools an agent connected to the daemon gets
    (Tools, tools::Tools),
    /// Serve them on stdin and stdout (an agent's MCP config runs this)
    (Serve, serve::Serve),
}

impl Op for Mcp {
    type Context = AppCtx;
    type Error = OpError;
    type Output = OpOutput;

    fn build_context(&self, app: AppCtx) -> Result<AppCtx, OpError> {
        Ok(app)
    }

    fn run(&self, app: AppCtx) -> Result<OpOutput, OpError> {
        self.command.run(app)
    }

    fn log_sink(&self) -> LogSink {
        self.command.log_sink()
    }
}
