//! `nit worker rm REPO BRANCH`.

use clap::Args;
use nit_api::worktrees::{WorktreeRm, WorktreeRmOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output};

#[derive(Args)]
pub struct Rm {
    pub repo: String,

    pub branch: String,

    /// Remove the worktree even with uncommitted or untracked changes in it
    #[arg(short, long)]
    pub force: bool,
}

impl Op for Rm {
    type Output = Output<WorktreeRmOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&WorktreeRm {
            repo: Some(self.repo.clone()),
            path: None,
            branch: self.branch.clone(),
            force: self.force,
        })?))
    }
}
