//! `nit worker ls [REPO]`.

use clap::Args;
use nit_api::worktrees::{WorktreeLs, WorktreeLsOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {
    /// Only this repo's workers
    pub repo: Option<String>,
}

impl Op for Ls {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<WorktreeLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&WorktreeLs {
            repo: self.repo.clone(),
            path: None,
            agents: true,
        })?))
    }
}
