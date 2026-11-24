//! `nit mcp …` — the daemon's MCP side, as an agent sees it.

pub mod tools;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// What an agent connected to the daemon over MCP is offered
#[derive(Args, Debug, Clone)]
pub struct Mcp {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// List the tools an agent connected to the daemon gets
    (Tools, tools::Tools),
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
