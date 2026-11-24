//! `nit worker rm REPO BRANCH`.

use clap::Args;
use nit_api::worktrees::{WorktreeRm, WorktreeRmOutput};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Rm {
    pub repo: String,

    pub branch: String,

    /// Remove the worktree even with uncommitted or untracked changes in it
    #[arg(short, long)]
    pub force: bool,
}

impl Op for Rm {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<WorktreeRmOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&WorktreeRm {
            repo: Some(self.repo.clone()),
            path: None,
            branch: self.branch.clone(),
            force: self.force,
        })?))
    }
}
