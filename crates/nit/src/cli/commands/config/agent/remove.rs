//! `nit config agent remove` — take nit's hooks out of each harness's settings.

use clap::Args;
use nit_api::agents::{AgentHooksOutput, HooksAction};

use super::hooks;
use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output};

#[derive(Args)]
pub struct Remove {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Remove {
    type Output = Output<AgentHooksOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        hooks(ctx, HooksAction::Remove, self.dry_run)
    }
}
