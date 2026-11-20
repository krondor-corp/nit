//! `nit worker rm REPO BRANCH`.

use std::fmt;

use clap::Args;
use nit_api::workers::{WorkerRm, WorkerRmOutput};

use crate::cli::commands::ServerError;
use crate::cli::ctx::Ctx;
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Rm {
    pub repo: String,

    pub branch: String,

    /// Remove the worktree even with uncommitted or untracked changes in it
    #[arg(short, long)]
    pub force: bool,
}

impl Render for WorkerRmOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "removed the worker on {} (the branch is kept)",
            self.branch
        )
    }
}

impl Op for Rm {
    type Output = Output<WorkerRmOutput>;
    type Error = ServerError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client()?.call(&WorkerRm {
            repo: self.repo.clone(),
            branch: self.branch.clone(),
            force: self.force,
        })?))
    }
}
