//! `nit config …` — everything the account sets, in one place: the
//! config file (harnesses, agents, each repo's pickup rules), the system
//! prompt workers are given, the Linear connections, and nit's hooks in
//! each harness. All of it is the daemon's to read and write; these
//! commands ask it to.

pub mod agent;
pub mod edit;
pub mod linear;
pub mod prompt;
pub mod show;

use clap::Args;

use crate::cli::op::{LogSink, Op};
use crate::context::AppCtx;

/// Everything you set: harnesses, agents, pickup rules, the system prompt, Linear
#[derive(Args, Debug, Clone)]
pub struct Config {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Print the config file: harnesses, agents, repos' pickup rules
    (Show, show::Show),
    /// Edit it in $EDITOR; a mistake is refused, not saved
    (Edit, edit::Edit),
    /// The harnesses and agents as the daemon finds them, and nit's hooks in each harness
    (Agent, agent::Agent),
    /// What every worker's agent is told first: show, edit, reset
    (Prompt, prompt::Prompt),
    /// The Linear API keys nit reads issues through
    (Linear, linear::Linear),
}

impl Op for Config {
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
