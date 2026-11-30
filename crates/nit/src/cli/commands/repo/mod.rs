//! `nit repo …` — the checkouts on the server's machine that work is
//! spawned in. Server commands: each is one procedure.

pub mod add;
pub mod ls;
pub mod prune;
pub mod rm;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// The repos work is spawned in
#[derive(Args, Debug, Clone)]
pub struct Repo {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Register a checkout on the server's machine, by name
    (Add, add::Add),
    /// List the registered repos
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Forget a repo (nothing on disk is touched)
    (Rm, rm::Rm),
    /// Let go of the snapshots of its removed workers (their threads' diffs)
    (Prune, prune::Prune),
}

impl Op for Repo {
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
