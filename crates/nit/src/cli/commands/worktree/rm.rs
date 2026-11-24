//! `nit worktree rm <branch>`.

use std::fmt;

use clap::Args;
use nit_api::worktrees::{WorktreeRm, WorktreeRmOutput};

use super::{Where, WorktreeError};
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Rm {
    /// The worktree's branch
    pub branch: String,

    /// Remove it even with uncommitted or untracked changes in it
    #[arg(short, long)]
    pub force: bool,

    #[command(flatten)]
    pub place: Where,
}

impl Render for WorktreeRmOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "removed the worktree for {} in {} (the branch is kept)",
            self.branch, self.repo
        )
    }
}

impl Op for Rm {
    type Context = Ctx;
    type Error = WorktreeError;
    type Output = Output<WorktreeRmOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, WorktreeError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, WorktreeError> {
        let (repo, path) = self.place.named()?;
        Ok(Output(ctx.client.call(&WorktreeRm {
            repo,
            path,
            branch: self.branch.clone(),
            force: self.force,
        })?))
    }
}
