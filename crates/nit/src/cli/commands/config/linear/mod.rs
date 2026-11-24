//! `nit config linear …` — the Linear API keys nit reads issues through.

pub mod connect;
pub mod disconnect;
pub mod ls;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// The Linear API keys nit reads issues through
#[derive(Args, Debug, Clone)]
pub struct Linear {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Give nit a Linear API key, under a name
    (Connect, connect::Connect),
    /// List the Linear connections
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Forget a Linear connection and its key
    (Disconnect, disconnect::Disconnect),
}

impl Op for Linear {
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
