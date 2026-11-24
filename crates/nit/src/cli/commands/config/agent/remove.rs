//! `nit config agent remove` — take nit's hooks and MCP server out of each harness's config.

use clap::Args;
use nit_api::agents::{AgentHooksOutput, HooksAction};

use super::hooks;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Remove {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Remove {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<AgentHooksOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        hooks(&ctx, HooksAction::Remove, self.dry_run)
    }
}
