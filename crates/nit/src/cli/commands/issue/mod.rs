//! `nit issue …` — Linear issues, and the documents they link to. Also
//! what an agent in a worker's session runs to read its issue again.

pub mod get;
pub mod ls;
pub mod new;
pub mod pickup;
pub mod set;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// Linear issues, and the documents they link to
#[derive(Args, Debug, Clone)]
pub struct Issue {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// List a Linear team's issues
    #[command(visible_alias = "list")]
    (Ls, ls::Ls),
    /// Print an issue and the documents it links to
    (Get, get::Get),
    /// File an issue, for one of the repo's pickup rules or none
    (New, new::New),
    /// Change an issue: its state, title, description, assignee, labels or priority
    (Set, set::Set),
    /// Show what the pickup rules would do with each unstarted issue across all repos (see `nit repo issues` for one repo's open issues)
    (Pickup, pickup::Pickup),
}

impl Op for Issue {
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
