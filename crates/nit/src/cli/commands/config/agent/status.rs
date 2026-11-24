//! `nit config agent status` — whether nit's hooks and MCP server are in each harness's config.

use clap::Args;
use nit_api::agents::{AgentHooksOutput, HooksAction};

use super::hooks;
use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Status {}

impl Op for Status {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<AgentHooksOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        hooks(&ctx, HooksAction::Status, false)
    }
}
