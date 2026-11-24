//! `nit config agent setup` — put nit's hooks and MCP server into each harness's config.

use clap::Args;
use nit_api::agents::{AgentHooksOutput, HooksAction};

use super::hooks;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Setup {
    /// Report what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
}

impl Op for Setup {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<AgentHooksOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        hooks(&ctx, HooksAction::Setup, self.dry_run)
    }
}
