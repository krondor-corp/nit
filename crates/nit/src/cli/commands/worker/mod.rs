//! `nit worker …` — the worktrees that have an agent in them. Starting
//! one is `nit spawn`, or `nit worker attach` for one made outside nit.

pub mod attach;
pub mod ls;
pub mod rm;
pub mod send;
pub mod watch;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// The workers: worktrees with an agent running in them
#[derive(Args, Debug, Clone)]
pub struct Worker {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// List workers and how each is doing
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Print what a worker's agent does, as it does it (until stopped)
    (Watch, watch::Watch),
    /// Type a message into a worker's session
    (Send, send::Send),
    /// Make a worktree made outside nit a worker, resuming the agent's
    /// session there
    (Attach, attach::Attach),
    /// End a worker's session and remove its worktree (the branch is kept)
    (Rm, rm::Rm),
}

impl Op for Worker {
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
