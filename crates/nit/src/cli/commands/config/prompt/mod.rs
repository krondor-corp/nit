//! `nit config prompt …` — what nit adds to the system prompt of every
//! worker's agent: where it is working, what it can call, how to
//! proceed. Yours to read and change.

pub mod edit;
pub mod reset;
pub mod show;

use std::fmt;

use clap::Args;
use nit_api::prompt::PromptInfo;

use crate::cli::op::{LogSink, Op, Render};
use crate::context::AppCtx;

/// What every worker's agent is told first: show, edit, reset
#[derive(Args, Debug, Clone)]
pub struct Prompt {
    #[command(subcommand)]
    pub command: Command,
}

crate::command_enum! {
    /// Print the system prompt every worker's agent is given
    (Show, show::Show),
    /// Edit it in $EDITOR
    (Edit, edit::Edit),
    /// Go back to the one nit ships
    (Reset, reset::Reset),
}

impl Op for Prompt {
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

impl Render for PromptInfo {
    /// The text alone, so it can be piped or compared.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text.trim_end())
    }
}
